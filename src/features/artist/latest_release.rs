//! `LatestReleaseCard.tsx`: the newest release as a tile in the hero.

use gpui::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    features::collection::{
        ReleaseHint, fetch_collection, open_release, play_release, prefetch_collection,
        release_menu_items,
    },
    i18n::t,
    models::{Release, ReleaseType},
    router::{CollectionKind, Preview},
    runtime,
    theme::{ActiveTheme as _, black, radius, text, white},
    ui::{CoverImage, DropdownMenu, ExplicitBadge, PlayIcon, tooltip},
};

#[derive(IntoElement)]
pub struct LatestReleaseCard {
    release: Release,
    artist: SharedString,
}

impl LatestReleaseCard {
    pub fn new(release: Release, artist: impl Into<SharedString>) -> Self {
        Self {
            release,
            artist: artist.into(),
        }
    }
}

#[derive(Default)]
struct CardState {
    menu_at: Option<Point<Pixels>>,
    playing: Option<Task<()>>,
}

impl RenderOnce for LatestReleaseCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let release = self.release;
        let id = SharedString::from(release.id.clone());
        let title = SharedString::from(release.title.clone());
        let cover = release
            .cover
            .as_ref()
            .map(|cover| SharedString::from(cover.url.clone()))
            .unwrap_or_default();
        let state = window.use_keyed_state(
            ElementId::Name(format!("latest-{id}").into()),
            cx,
            |_, _| CardState::default(),
        );
        let menu_at = state.read(cx).menu_at;
        let colors = cx.colors().clone();

        let mut details = vec![
            t(match release.release_type {
                ReleaseType::Album => "collection.album",
                ReleaseType::Single => "collection.single",
                ReleaseType::Ep => "collection.ep",
            })
            .to_string(),
        ];
        details.extend(release.year.map(|year| year.to_string()));
        if let Some(count) = release.track_count.filter(|count| *count > 1) {
            details.push(format!("{count} {}", t("collection.tracks_count")));
        }

        let play = {
            let (state, id) = (state.clone(), id.clone());
            move |cx: &mut App| {
                let request = runtime::io(fetch_collection(CollectionKind::Album, id.to_string()));
                let id = id.clone();
                let task = cx.spawn(async move |cx| {
                    let Ok(Ok(data)) = request.await else {
                        return;
                    };
                    cx.update(|cx| play_release(&id, &data, cx));
                });
                state.update(cx, |state, _| state.playing = Some(task));
            }
        };
        let cover_button = div()
            .id("latest-play")
            .group("latest-play")
            .relative()
            .flex_none()
            .size(px(64.))
            .rounded(radius::CONTROL)
            .bg(colors.border_alpha_14)
            .cursor_pointer()
            .tab_index(0)
            .tooltip(tooltip(t("artist.play")))
            .when(!cover.is_empty(), |button| {
                button.child(
                    CoverImage::new(cover.clone())
                        .display_size(px(64.))
                        .radius(radius::CONTROL),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::CONTROL)
                    .bg(black(0.45))
                    .opacity(0.)
                    .group_hover("latest-play", |overlay| overlay.opacity(1.))
                    // the triangle's visual centre sits left of its box
                    .child(
                        div()
                            .pl(px(2.))
                            .child(PlayIcon::new().size(px(16.)).color(white(1.))),
                    ),
            )
            .on_click(move |_, _, cx| play(cx));

        let preview = Preview {
            title: Some(title.clone()),
            subtitle: None,
            cover_url: (!cover.is_empty()).then(|| cover.clone()),
        };
        let hint = ReleaseHint {
            release_type: (release.release_type != ReleaseType::Album)
                .then_some(release.release_type),
            track_count: release.track_count,
        };
        let (press_id, open_id) = (id.clone(), id.clone());
        let about = div()
            .id("latest-open")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .child(
                div()
                    .truncate()
                    .text_size(text::CAPTION)
                    .line_height(px(18.))
                    .text_color(colors.text_tertiary)
                    .child(t("artist.latest_release")),
            )
            .child(
                div()
                    .truncate()
                    .text_size(text::LABEL)
                    .line_height(px(21.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_primary)
                    .child(title.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .min_w_0()
                    .text_size(text::BODY)
                    .line_height(px(19.5))
                    .text_color(colors.text_secondary)
                    .when(release.explicit, |line| line.child(ExplicitBadge::new()))
                    .child(div().min_w_0().truncate().child(details.join(" · "))),
            )
            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                prefetch_collection(CollectionKind::Album, &press_id)
            })
            .on_click(move |_, _, cx| open_release(open_id.clone(), preview.clone(), hint, cx));

        let menu_items = release_menu_items(
            CollectionKind::Album,
            &id,
            &title,
            &self.artist,
            &cover,
            release.track_count,
        );
        let opened = state.clone();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(8.))
            .pr(px(14.))
            .rounded(radius::ITEM)
            .bg(colors.bg_panel)
            .border_1()
            .border_color(colors.border_primary.opacity(0.5))
            .on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    let at = event.position;
                    opened.update(cx, |state, cx| {
                        state.menu_at = Some(at);
                        cx.notify();
                    });
                },
            )
            .child(cover_button)
            .child(about)
            .child(
                div().absolute().child(
                    DropdownMenu::new("latest-menu")
                        .items(menu_items)
                        .open(menu_at.is_some())
                        .position(menu_at)
                        .on_open_change(move |open, _, cx| {
                            if !open {
                                state.update(cx, |state, cx| {
                                    state.menu_at = None;
                                    cx.notify();
                                });
                            }
                        }),
                ),
            )
    }
}
