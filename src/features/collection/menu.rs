//! The menu of a release or playlist card: the non-track branch of `useSongMenuItems.tsx`.

use gpui::{App, SharedString, px};

use crate::{
    i18n::t,
    router::CollectionKind,
    state::{
        Modals, SavedKind,
        modal_store::LibraryItemDetail,
        share_store::{ShareKind, SharedItem, open_share},
    },
    ui::MenuItem,
};

/// "Add to library" and "Share".
pub fn release_menu_items(
    kind: CollectionKind,
    id: &SharedString,
    title: &SharedString,
    artists: &str,
    cover_url: &SharedString,
    total_tracks: Option<u32>,
) -> Vec<MenuItem> {
    let (saved_kind, share_kind) = match kind {
        CollectionKind::Album => (SavedKind::Album, ShareKind::Album),
        CollectionKind::Playlist => (SavedKind::Playlist, ShareKind::Playlist),
    };
    let subtitle = (!artists.is_empty()).then(|| artists.to_owned());
    let detail = LibraryItemDetail {
        id: id.to_string(),
        title: title.to_string(),
        cover_url: cover_url.to_string(),
        kind: saved_kind,
        subtitle: subtitle.clone(),
        total_tracks,
    };
    let shared = SharedItem {
        kind: share_kind,
        item_id: id.to_string(),
        title: title.to_string(),
        subtitle,
        artwork_url: (!cover_url.is_empty()).then(|| cover_url.to_string()),
    };
    vec![
        MenuItem::new("add-to-library", t("common.add_to_library"))
            .icon("icons/lu/lu-folder-plus.svg")
            .icon_size(px(15.))
            .on_click(move |_, cx: &mut App| {
                let detail = detail.clone();
                Modals::global(cx).update(cx, |modals, cx| modals.open_add_to_library(detail, cx));
            }),
        MenuItem::new("share", t("common.share"))
            .icon("icons/mingcute/share-forward-line.svg")
            .icon_size(px(15.))
            .on_click(move |_, cx| {
                open_share(shared.clone(), cx);
            }),
    ]
}
