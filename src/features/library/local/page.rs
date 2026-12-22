//! `LocalTracksPage.tsx`, `LocalTracksHero.tsx`, `LocalTrackList.tsx`, `LocalTracksEmpty.tsx`
//! and `RemoveAllLocalDialog.tsx`.

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Context, IntoElement,
    Subscription, Window, div, prelude::*, px, svg,
};

use super::{
    drop_zone::{AppWideDropZone, LocalDropZone},
    text::{counted, storage_bytes},
    track_page::{PageKind, TrackPage, empty_state, square_button},
};
use crate::{
    features::player::SongCard,
    i18n::{t, t_with},
    models::Track,
    state::LocalTracks,
    theme::ActiveTheme as _,
    ui::{
        Button, Dialog, DialogActions, DialogButton, DialogHeader, LibraryCoverKind, ToastOptions,
        ToastVariant, hero_button, hero_glass_colors, show_toast,
    },
    util::format,
};

/// The audio files of this device.
pub type LocalTracksPage = TrackPage<Local>;

/// State of the local files page.
pub struct Local {
    remove_all_open: bool,
    drop_zone: Option<gpui::Entity<LocalDropZone>>,
}

impl PageKind for Local {
    const TITLE: &'static str = "library.local.title";
    const SUBTITLE: &'static str = "library.local.subtitle";
    const COVER: LibraryCoverKind = LibraryCoverKind::LocalFiles;

    fn create(_: &mut Window, cx: &mut Context<TrackPage<Self>>) -> (Self, Vec<Subscription>) {
        let store = LocalTracks::global(cx);
        let observed = cx.observe(&store, |this, _, cx| this.recompute(false, cx));
        store.update(cx, |store, cx| store.refresh_missing(cx));
        let drop_zone =
            (!cx.has_global::<AppWideDropZone>()).then(|| cx.new(|_| LocalDropZone::default()));
        let state = Self {
            remove_all_open: false,
            drop_zone,
        };
        (state, vec![observed])
    }

    fn tracks(cx: &App) -> Vec<Track> {
        LocalTracks::global(cx).read(cx).tracks().to_vec()
    }

    fn extra_meta(tracks: &[Track], _: &App) -> Option<String> {
        Some(format::total_duration(
            tracks.iter().map(|track| track.duration_ms).sum(),
        ))
    }

    fn trailing(page: &TrackPage<Self>, cx: &mut Context<TrackPage<Self>>) -> Vec<AnyElement> {
        let store = LocalTracks::global(cx).read(cx);
        let (importing, empty) = (store.importing(), store.tracks().is_empty());
        let _ = page;
        let mut buttons = Vec::new();
        if !empty {
            buttons.push(
                square_button("remove-all", "icons/lu/lu-trash2.svg", 17., cx)
                    .tooltip(t("library.local.remove_all"))
                    .disabled(importing)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.kind.remove_all_open = true;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let (rest, hover) = hero_glass_colors(cx);
        let plus = svg()
            .path("icons/mingcute/add-line.svg")
            .size(px(16.))
            .flex_none()
            .text_color(cx.colors().text_primary);
        buttons.push(
            hero_button(Button::new("add-files").secondary())
                .px(px(22.))
                .bg(rest)
                .hover_bg(hover)
                .disabled(importing)
                .child(if importing {
                    plus.with_animation(
                        "importing",
                        Animation::new(std::time::Duration::from_secs(2)).repeat(),
                        |plus, t| plus.opacity(0.5 + 0.5 * (t * std::f32::consts::TAU).cos().abs()),
                    )
                    .into_any_element()
                } else {
                    plus.into_any_element()
                })
                .child(add_label(importing))
                .on_click(|_, _, cx| pick(cx))
                .into_any_element(),
        );
        buttons
    }

    fn empty(window: &mut Window, cx: &mut Context<TrackPage<Self>>) -> AnyElement {
        let importing = LocalTracks::global(cx).read(cx).importing();
        let button = hero_button(Button::new("empty-add"))
            .px(px(22.))
            .disabled(importing)
            .label(add_label(importing))
            .on_click(|_, _, cx| pick(cx))
            .into_any_element();
        empty_state(
            "icons/mingcute/file-music-line.svg",
            "library.local.empty_title",
            "library.local.empty_subtitle",
            Some(button),
            window,
            cx,
        )
    }

    fn row(card: SongCard, track_id: &str) -> SongCard {
        let id = track_id.to_owned();
        card.on_remove_from_device(move |_, cx| {
            LocalTracks::global(cx).update(cx, |store, cx| {
                store.remove(std::slice::from_ref(&id), cx);
            });
        })
    }

    fn overlays(page: &TrackPage<Self>, cx: &mut Context<TrackPage<Self>>) -> Vec<AnyElement> {
        let mut overlays = vec![remove_all_dialog(page.kind.remove_all_open, cx)];
        if let Some(zone) = &page.kind.drop_zone {
            overlays.push(zone.clone().into_any_element());
        }
        overlays
    }
}

fn add_label(importing: bool) -> gpui::SharedString {
    t(if importing {
        "library.local.importing"
    } else {
        "library.local.add_files"
    })
}

/// The system dialog for files and folders.
fn pick(cx: &mut App) {
    LocalTracks::global(cx).update(cx, |store, cx| store.pick_files(cx));
}

fn remove_all_dialog(open: bool, cx: &mut Context<TrackPage<Local>>) -> AnyElement {
    let (count, bytes) = LocalTracks::global(cx).read(cx).usage();
    let page = cx.weak_entity();
    let close = move |cx: &mut App| {
        let _ = page.update(cx, |this, cx| {
            this.kind.remove_all_open = false;
            cx.notify();
        });
    };
    let (dismiss, cancel, confirm) = (close.clone(), close.clone(), close);
    Dialog::new("remove-all-local")
        .open(open)
        .max_width(px(400.))
        .on_close(move |_, cx| dismiss(cx))
        .child(
            div()
                .flex()
                .flex_col()
                .px(px(20.))
                .pb(px(20.))
                .child(
                    DialogHeader::new(t("library.local.remove_all_title"))
                        .description(t_with(
                            "library.local.remove_all_desc",
                            &[
                                ("tracks", &counted("common.tracks", count)),
                                ("size", &storage_bytes(bytes)),
                            ],
                        ))
                        .mb(px(20.)),
                )
                .child(
                    DialogActions::new()
                        .child(
                            DialogButton::new("cancel")
                                .label(t("common.cancel"))
                                .on_click(move |_, _, cx| cancel(cx)),
                        )
                        .child(
                            DialogButton::new("confirm")
                                .danger()
                                .label(t("library.local.remove_all"))
                                .disabled(count == 0)
                                .on_click(move |_, _, cx| {
                                    LocalTracks::global(cx).update(cx, |store, cx| {
                                        store.remove_all(cx);
                                    });
                                    show_toast(
                                        cx,
                                        t("library.local.removed_all"),
                                        ToastVariant::Info,
                                        ToastOptions::default(),
                                    );
                                    confirm(cx);
                                }),
                        ),
                ),
        )
        .into_any_element()
}
