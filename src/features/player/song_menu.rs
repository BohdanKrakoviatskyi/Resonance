//! The menu of a track (`useSongMenuItems.tsx`).
use std::{rc::Rc, slice};

use gpui::{App, AppContext as _, ClipboardItem, SharedString, Window, px};

use super::song_card::PlaylistRef;
use crate::{
    i18n::t,
    models::Track,
    player::Player,
    state::{
        CachedTracks, HiddenKind, Library, Modal, Modals, YoutubeLibrary,
        hidden_store::is_hidden_track,
        lyrics_library,
        modal_store::{LibraryItemDetail, RemovePlaylistDetail},
        share_store::{ShareKind, SharedItem, open_share},
    },
    ui::{MenuItem, ToastAction, ToastOptions, ToastVariant, show_toast},
};

/// Runs when the menu action of a row is picked.
type RemoveHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a row adds to the menu of its track.
#[derive(Default)]
pub struct MenuExtras {
    /// Play queue rows: adds "Remove from queue".
    pub remove_from_queue: Option<RemoveHandler>,
    /// Local files: adds "Remove from device".
    pub remove_from_device: Option<RemoveHandler>,
    /// Lyrics of the track are on disk (read off the UI thread by the caller).
    pub lyrics_stored: bool,
}

/// "Title — A, B", the second half of a toast about a track.
pub fn track_description(track: &Track) -> SharedString {
    let artists = track.artists_line();
    if artists.is_empty() {
        track.title.clone().into()
    } else {
        format!("{} — {artists}", track.title).into()
    }
}

/// A check toast naming what it happened to.
pub(super) fn checkmark(cx: &mut App, key: &str, description: SharedString) {
    show_toast(
        cx,
        t(key),
        ToastVariant::Checkmark,
        ToastOptions::default().description(description),
    );
}

fn item(id: &'static str, label: &str, icon: &'static str) -> MenuItem {
    MenuItem::new(id, t(label)).icon(icon).icon_size(px(15.))
}

fn hide(kind: HiddenKind, track: &Track, cx: &mut App) {
    let library = Library::global(cx);
    let hidden = library.update(cx, |library, cx| library.hide_track(kind, track, cx));
    Player::global(cx).update(cx, |player, cx| player.drop_hidden(cx));
    let message = match kind {
        HiddenKind::Artist => "common.hidden_artist",
        HiddenKind::Track => "common.hidden_song",
    };
    let id = hidden.id;
    show_toast(
        cx,
        t(message),
        ToastVariant::Checkmark,
        ToastOptions::default()
            .description(t("common.hidden_hint"))
            .action(ToastAction::new(t("common.undo"), move |_, cx| {
                Library::global(cx).update(cx, |library, cx| library.unhide(&id, cx));
            })),
    );
}

fn hide_items(track: &Track, cx: &App) -> Vec<MenuItem> {
    let has_artist = track.artists.first().is_some_and(|a| !a.name.is_empty());
    if !has_artist {
        return Vec::new();
    }
    let library = Library::global(cx);
    let hidden_as = |kind: HiddenKind| {
        library
            .read(cx)
            .hidden()
            .iter()
            .find(|i| i.kind == kind && is_hidden_track(track, slice::from_ref(*i)))
            .map(|i| i.id.clone())
    };
    let entry = |id: &'static str,
                 kind: HiddenKind,
                 hidden: Option<String>,
                 hide_label: &str,
                 again_label: &str,
                 icon: &'static str| {
        let track = track.clone();
        let label = if hidden.is_some() {
            again_label
        } else {
            hide_label
        };
        item(id, label, icon).on_click(move |_, cx| match &hidden {
            Some(hidden) => {
                Library::global(cx).update(cx, |library, cx| library.unhide(hidden, cx));
                checkmark(cx, "common.recommended_again", track_description(&track));
            }
            None => hide(kind, &track, cx),
        })
    };
    vec![
        entry(
            "hide-song",
            HiddenKind::Track,
            hidden_as(HiddenKind::Track),
            "common.dont_recommend_song",
            "common.recommend_song_again",
            "icons/lu/lu-eye-off.svg",
        ),
        entry(
            "hide-artist",
            HiddenKind::Artist,
            hidden_as(HiddenKind::Artist),
            "common.dont_recommend_artist",
            "common.recommend_artist_again",
            "icons/lu/lu-user-x.svg",
        ),
    ]
}

fn share_item(
    kind: ShareKind,
    id: String,
    title: String,
    subtitle: String,
    cover: String,
) -> MenuItem {
    item(
        "share",
        "common.share",
        "icons/mingcute/share-forward-line.svg",
    )
    .on_click(move |_, cx| {
        let shared = SharedItem {
            kind,
            item_id: id.clone(),
            title: title.clone(),
            subtitle: Some(subtitle.clone()).filter(|s| !s.is_empty()),
            artwork_url: Some(cover.clone()).filter(|s| !s.is_empty()),
        };
        if !open_share(shared, cx) {
            // nothing public to link to: at least keep the name
            cx.write_to_clipboard(ClipboardItem::new_string(title.clone()));
        }
    })
}

/// The menu of an album, artist or playlist shown as a row: add to library and share.
pub fn collection_menu_items(detail: &LibraryItemDetail) -> Vec<MenuItem> {
    let kind = match detail.kind {
        crate::state::SavedKind::Album => ShareKind::Album,
        crate::state::SavedKind::Artist => ShareKind::Artist,
        crate::state::SavedKind::Playlist => ShareKind::Playlist,
    };
    let share = share_item(
        kind,
        detail.id.clone(),
        detail.title.clone(),
        detail.subtitle.clone().unwrap_or_default(),
        detail.cover_url.clone(),
    );
    let detail = detail.clone();
    vec![
        item(
            "add-to-library",
            "common.add_to_library",
            "icons/lu/lu-folder-plus.svg",
        )
        .on_click(move |_, cx| {
            Modals::global(cx).update(cx, |modals, cx| {
                modals.open_add_to_library(detail.clone(), cx)
            });
        }),
        share,
    ]
}

/// Radio, play next, queue, like, playlist, cache, share and hide entries for `track`.
pub fn song_menu_items(
    track: &Track,
    playlist: Option<&PlaylistRef>,
    cx: &mut App,
) -> Vec<MenuItem> {
    song_menu_items_with(track, playlist, MenuExtras::default(), cx)
}

/// [`song_menu_items`] with the entries only some rows have.
pub fn song_menu_items_with(
    track: &Track,
    playlist: Option<&PlaylistRef>,
    extras: MenuExtras,
    cx: &mut App,
) -> Vec<MenuItem> {
    if track.id.is_empty() {
        return Vec::new();
    }
    let local = track.is_local();
    let mut items = Vec::new();
    let with_track = |menu_item: MenuItem, run: fn(&Track, &mut App)| {
        let track = track.clone();
        menu_item.on_click(move |_, cx| run(&track, cx))
    };

    if !local {
        items.push(with_track(
            item("start-radio", "common.start_radio", "icons/lu/lu-radio.svg"),
            |track, cx| {
                Player::global(cx).update(cx, |p, cx| p.start_radio_station(track.clone(), cx))
            },
        ));
    }
    items.push(with_track(
        item(
            "play-next",
            "common.play_next",
            "icons/lu/lu-step-forward.svg",
        ),
        |track, cx| Player::global(cx).update(cx, |p, cx| p.play_next(track.clone(), cx)),
    ));
    items.push(with_track(
        item(
            "add-to-queue",
            "common.add_to_queue",
            "icons/lu/lu-list-plus.svg",
        ),
        |track, cx| {
            Player::global(cx).update(cx, |p, cx| p.add_to_queue(track.clone(), cx));
            checkmark(cx, "common.added_to_queue", track_description(track));
        },
    ));

    if !local {
        let liked = crate::state::is_liked(&track.id, cx);
        let like = if liked {
            item(
                "unlike-track",
                "common.unlike",
                "icons/player/lu-heart-fill.svg",
            )
        } else {
            item("like-track", "common.like", "icons/lu/lu-heart.svg")
        };
        items.push(with_track(like, |track, cx| {
            crate::features::player::controls::press_like(track.clone(), cx);
        }));
        items.push(with_track(
            item(
                "add-to-playlist",
                "common.add_to_playlist",
                "icons/lu/lu-plus.svg",
            ),
            |track, cx| {
                Modals::global(cx).update(cx, |m, cx| m.open_add_to_playlist(track.clone(), cx));
            },
        ));
        items.push(match track.permalink.clone() {
            // the share dialog makes YouTube Music links only
            Some(link) => item(
                "share",
                "common.share",
                "icons/mingcute/share-forward-line.svg",
            )
            .on_click(move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                checkmark(cx, "common.link_copied", link.clone().into());
            }),
            None => share_item(
                ShareKind::Track,
                track.id.clone(),
                track.title.clone(),
                track.artists_line(),
                track.cover_url().to_owned(),
            ),
        });
        items.extend(hide_items(track, cx));
    }

    let cached =
        !local && (extras.lyrics_stored || CachedTracks::global(cx).read(cx).is_cached(&track.id));
    if cached {
        items.push(with_track(
            item(
                "remove-from-cache",
                "common.remove_from_cache",
                "icons/lu/lu-eraser.svg",
            ),
            |track, cx| {
                CachedTracks::global(cx).update(cx, |cache, cx| cache.remove(&track.id, cx));
                let id = track.id.clone();
                cx.background_spawn(async move { lyrics_library::remove(&id) })
                    .detach();
                checkmark(cx, "common.removed_from_cache", track_description(track));
            },
        ));
    }

    match playlist {
        Some(playlist) if !local => {
            if YoutubeLibrary::global(cx).read(cx).is_account_playlist(&playlist.id) {
                if YoutubeLibrary::can_mutate() {
                    let playlist_id = playlist.id.to_string();
                    let track = track.clone();
                    items.push(
                        item(
                            "remove-from-playlist",
                            "common.remove_from_playlist",
                            "icons/lu/lu-trash2.svg",
                        )
                        .danger(true)
                        .on_click(move |_, cx| {
                            YoutubeLibrary::global(cx).update(cx, |library, cx| {
                                library.edit_playlist_track(&playlist_id, track.clone(), false, cx);
                            });
                        }),
                    );
                }
            } else {
                let detail = RemovePlaylistDetail {
                    track_id: track.id.clone(),
                    playlist_item_id: playlist
                        .item_id
                        .as_ref()
                        .map(|id| id.to_string())
                        .or_else(|| track.playlist_item_id.clone()),
                    track_title: track.title.clone(),
                    track_artists: track.artists_line(),
                    track_cover_url: track.cover_url().to_owned(),
                    playlist_id: Some(playlist.id.to_string()),
                    playlist_title: Some(playlist.title.to_string()),
                };
                items.push(
                    item(
                        "remove-from-playlist",
                        "common.remove_from_playlist",
                        "icons/lu/lu-trash2.svg",
                    )
                    .danger(true)
                    .on_click(move |_, cx| {
                        Modals::global(cx).update(cx, |modals, cx| {
                            modals.show(Modal::RemoveFromPlaylist(detail.clone()), cx)
                        });
                    }),
                );
            }
        }
        _ => {
            if let Some(remove) = extras.remove_from_queue {
                items.push(
                    item(
                        "remove-from-queue",
                        "common.remove_from_queue",
                        "icons/lu/lu-trash2.svg",
                    )
                    .danger(true)
                    .on_click(move |window, cx| remove(window, cx)),
                );
            }
        }
    }

    if local && let Some(remove) = extras.remove_from_device {
        items.push(
            item(
                "remove-from-device",
                "library.local.remove",
                "icons/lu/lu-trash2.svg",
            )
            .danger(true)
            .on_click(move |window, cx| remove(window, cx)),
        );
    }
    items
}
