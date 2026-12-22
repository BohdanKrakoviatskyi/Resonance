//! `AddToLibraryModal.tsx`, `RemoveFromLibraryModal.tsx` and `RemoveFromPlaylistModal.tsx`.

use gpui::{AnyElement, App, IntoElement, Pixels, SharedString, div, prelude::*, px};

use super::{close, item_card, toast};
use crate::{
    i18n::t,
    router::{CollectionKind, Route, Router, navigate},
    state::{
        Library, SavedItem, SavedKind,
        modal_store::{LibraryItemDetail, RemoveLibraryDetail, RemovePlaylistDetail},
    },
    theme::radius,
    ui::{Dialog, DialogActions, DialogButton, DialogHeader, ToastVariant},
};

fn kind_label(kind: SavedKind) -> SharedString {
    t(match kind {
        SavedKind::Album => "share.kind_album",
        SavedKind::Artist => "share.kind_artist",
        SavedKind::Playlist => "share.kind_playlist",
    })
}

fn cover_radius(kind: SavedKind) -> Pixels {
    if kind == SavedKind::Artist {
        px(26.)
    } else {
        radius::CONTROL
    }
}

fn dialog(
    id: &'static str,
    header: DialogHeader,
    card: impl IntoElement,
    buttons: [DialogButton; 2],
) -> AnyElement {
    let [cancel, confirm] = buttons;
    Dialog::new(id)
        .open(true)
        .max_width(px(380.))
        .on_close(|_, cx| close(cx))
        .child(
            div()
                .flex()
                .flex_col()
                .px(px(20.))
                .pb(px(20.))
                .child(header.mb(px(16.)))
                .child(div().mb(px(20.)).child(card))
                .child(DialogActions::new().child(cancel).child(confirm)),
        )
        .into_any_element()
}

fn cancel_button() -> DialogButton {
    DialogButton::new("cancel")
        .label(t("common.cancel"))
        .on_click(|_, _, cx| close(cx))
}

/// Saves `item`; an item that is already saved stays.
fn save(item: &LibraryItemDetail, cx: &mut App) -> bool {
    let saved = SavedItem {
        id: item.id.clone(),
        kind: item.kind,
        title: match item.title.trim() {
            "" => item.id.clone(),
            title => title.to_owned(),
        },
        subtitle: item
            .subtitle
            .clone()
            .filter(|_| item.kind != SavedKind::Artist),
        cover_url: item.cover_url.clone(),
        track_count: item.total_tracks.filter(|count| *count > 0),
        added_at: String::new(),
    };
    Library::global(cx).update(cx, |library, cx| {
        library.is_saved(saved.kind, &saved.id) || library.toggle_saved(saved, cx)
    })
}

pub(super) fn add_to_library(item: &LibraryItemDetail, cx: &App) -> AnyElement {
    let card = item_card(
        item.cover_url.clone(),
        cover_radius(item.kind),
        item.title.clone().into(),
        kind_label(item.kind).into_any_element(),
        cx,
    );
    let added = item.clone();
    dialog(
        "add-to-library",
        DialogHeader::new(t("common.add_to_library")).description(t("common.add_to_library_desc")),
        card,
        [
            cancel_button(),
            DialogButton::new("confirm")
                .primary()
                .label(t("common.confirm"))
                .on_click(move |_, _, cx| {
                    if save(&added, cx) {
                        toast(
                            cx,
                            t("common.added_to_library_success"),
                            ToastVariant::Checkmark,
                            Some(added.title.clone()),
                        );
                        close(cx);
                    } else {
                        toast(
                            cx,
                            t("common.failed_to_add_library"),
                            ToastVariant::Error,
                            None,
                        );
                    }
                }),
        ],
    )
}

/// Whether the page on screen shows the removed item.
fn shows(route: &Route, detail: &RemoveLibraryDetail) -> bool {
    match (route, detail.kind) {
        (Route::Artist { id }, SavedKind::Artist) => id.as_ref() == detail.id,
        (
            Route::Collection {
                kind: CollectionKind::Album,
                id,
                ..
            },
            SavedKind::Album,
        )
        | (
            Route::Collection {
                kind: CollectionKind::Playlist,
                id,
                ..
            },
            SavedKind::Playlist,
        )
        | (Route::Playlist { id }, SavedKind::Playlist) => id.as_ref() == detail.id,
        _ => false,
    }
}

/// Deletes an own playlist or forgets a saved item.
fn remove(detail: &RemoveLibraryDetail, cx: &mut App) {
    if shows(Router::global(cx).read(cx).current(), detail) {
        navigate(Route::Library, cx);
    }
    let removed = Library::global(cx).update(cx, |library, cx| {
        if detail.kind == SavedKind::Playlist && library.playlist(&detail.id).is_some() {
            library.delete_playlist(&detail.id, cx);
            true
        } else if library.is_saved(detail.kind, &detail.id) {
            let item = SavedItem {
                id: detail.id.clone(),
                kind: detail.kind,
                ..Default::default()
            };
            !library.toggle_saved(item, cx)
        } else {
            false
        }
    });
    if removed {
        toast(
            cx,
            t("common.removed_from_library_success"),
            ToastVariant::Info,
            Some(detail.title.clone()),
        );
    } else {
        toast(
            cx,
            t("common.failed_to_remove_library"),
            ToastVariant::Error,
            None,
        );
    }
}

pub(super) fn remove_from_library(detail: &RemoveLibraryDetail, cx: &App) -> AnyElement {
    let subtitle = detail
        .subtitle
        .clone()
        .filter(|text| !text.is_empty())
        .map_or_else(|| kind_label(detail.kind), SharedString::from);
    let card = item_card(
        detail.cover_url.clone(),
        cover_radius(detail.kind),
        detail.title.clone().into(),
        subtitle.into_any_element(),
        cx,
    );
    let own = detail.is_owned == Some(true) && detail.kind == SavedKind::Playlist;
    let removed = detail.clone();
    dialog(
        "remove-from-library",
        DialogHeader::new(t("common.are_you_sure")).description(t(if own {
            "common.delete_playlist_desc"
        } else {
            "common.remove_from_library_desc"
        })),
        card,
        [
            cancel_button(),
            DialogButton::new("confirm")
                .danger()
                .label(t("common.confirm"))
                .on_click(move |_, _, cx| {
                    close(cx);
                    remove(&removed, cx);
                }),
        ],
    )
}

pub(super) fn remove_from_playlist(detail: &RemovePlaylistDetail, cx: &App) -> AnyElement {
    let card = item_card(
        detail.track_cover_url.clone(),
        radius::CONTROL,
        detail.track_title.clone().into(),
        SharedString::from(detail.track_artists.clone()).into_any_element(),
        cx,
    );
    let target = detail
        .playlist_id
        .clone()
        .zip(detail.playlist_item_id.clone());
    let title = detail.track_title.clone();
    dialog(
        "remove-from-playlist",
        DialogHeader::new(t("common.are_you_sure"))
            .description(t("common.remove_track_from_playlist_desc")),
        card,
        [
            cancel_button(),
            DialogButton::new("confirm")
                .danger()
                .label(t("common.confirm"))
                .disabled(target.is_none())
                .on_click(move |_, _, cx| {
                    if let Some((playlist, item)) = &target {
                        Library::global(cx).update(cx, |library, cx| {
                            library.remove_from_playlist(playlist, item, cx);
                        });
                        toast(
                            cx,
                            t("common.removed_from_playlist"),
                            ToastVariant::Info,
                            Some(title.clone()),
                        );
                    }
                    close(cx);
                }),
        ],
    )
}
