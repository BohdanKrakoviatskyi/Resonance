use std::{sync::Arc, time::Duration};

use gpui::{App, AppContext as _};

use super::{LibraryModals, MusicService, open_import_likes};
use crate::{
    innertube::account::AccountInfo,
    models::{Cover, Track, TrackArtist},
    snapshot::Snapshot,
    state::{
        Import, Library, Modal, Modals, SavedKind, YoutubeAuth, YoutubeStatus,
        import_store::{ImportJob, ImportResult, ImportReview, ImportStatus},
        modal_store::{LibraryItemDetail, RemovePlaylistDetail},
    },
    theme::ThemeMode,
};

const COVER: &str = "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg";

fn track(id: &str, title: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artists: vec![TrackArtist {
            id: None,
            name: "Rick Astley".into(),
        }],
        duration_ms: 213_000,
        cover: Some(Cover {
            url: COVER.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn open(mode: ThemeMode) -> Snapshot {
    Snapshot::open(760., 680., mode, |window, cx| {
        cx.new(|cx| LibraryModals::new(window, cx))
    })
}

fn draw(shot: &mut Snapshot, name: &str, modal: Modal) {
    shot.update(|_, cx: &mut App| Modals::global(cx).update(cx, |m, cx| m.show(modal, cx)));
    shot.settle(Duration::from_millis(1500));
    shot.save(name);
    shot.update(|_, cx| Modals::global(cx).update(cx, |m, cx| m.close(cx)));
    shot.settle(Duration::from_millis(50));
}

fn create(url: &str) -> Modal {
    Modal::CreatePlaylist {
        initial_url: url.into(),
        pending_track: None,
        pending_album: None,
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_playlist_dialogs() {
    for (mode, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        let mut shot = open(mode);
        let picker = Modal::AddToPlaylist {
            track: Some(track("dQw4w9WgXcQ", "Never Gonna Give You Up")),
            album: None,
        };
        draw(
            &mut shot,
            &format!("modal-picker-empty-{name}"),
            picker.clone(),
        );
        shot.update(|_, cx| {
            Library::global(cx).update(cx, |library, cx| {
                for i in 0..7 {
                    let id = library.create_playlist(&format!("Playlist {i}"), None, cx);
                    if i % 2 == 0 {
                        library.add_to_playlist(&id, vec![track("abcdefghijk", "x")], cx);
                    }
                }
            });
        });
        draw(&mut shot, &format!("modal-picker-{name}"), picker);
        draw(&mut shot, &format!("modal-create-{name}"), create(""));
        draw(
            &mut shot,
            &format!("modal-import-{name}"),
            create("https://music.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI"),
        );
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_confirm_dialogs() {
    let mut shot = open(ThemeMode::Dark);
    draw(
        &mut shot,
        "modal-add-library",
        Modal::AddToLibrary(LibraryItemDetail {
            id: "UC1".into(),
            title: "Rick Astley".into(),
            cover_url: COVER.into(),
            kind: SavedKind::Artist,
            subtitle: None,
            total_tracks: None,
        }),
    );
    draw(
        &mut shot,
        "modal-remove-track",
        Modal::RemoveFromPlaylist(RemovePlaylistDetail {
            track_id: "a".into(),
            playlist_item_id: Some("i".into()),
            track_title: "Never Gonna Give You Up".into(),
            track_artists: "Rick Astley".into(),
            track_cover_url: COVER.into(),
            playlist_id: Some("p".into()),
            playlist_title: None,
        }),
    );
    shot.update(|_, cx| {
        Import::global(cx).update(cx, |import, cx| {
            import.job = Some(ImportJob {
                id: "job".into(),
                source_url: String::new(),
                title: None,
                description: None,
                status: ImportStatus::AwaitingDecision,
                requires_decision: true,
                playlist_id: None,
                result: ImportResult::default(),
                error: None,
                created_at: String::new(),
                finished_at: None,
            });
            import.approved_tracks = vec![(3, track("a", "a")), (4, track("b", "b"))];
            import.review_items = (0..3)
                .map(|i| ImportReview {
                    id: i.to_string(),
                    source_title: format!("Source song {i}"),
                    source_artists: "Someone".into(),
                    proposed_track: (i != 1).then(|| track("dQw4w9WgXcQ", "Proposed match")),
                    likely: true,
                    position: i,
                })
                .collect();
            cx.notify();
        });
    });
    draw(
        &mut shot,
        "modal-review",
        Modal::ImportReview {
            job_id: "job".into(),
        },
    );

    shot.settle(Duration::from_secs(1));
    shot.update(|_, cx| {
        YoutubeAuth::global(cx).update(cx, |auth, cx| {
            auth.status = YoutubeStatus::SignedIn(Arc::new(AccountInfo {
                name: "Test Listener".into(),
                ..Default::default()
            }));
            cx.notify();
        });
        open_import_likes(MusicService::Youtube, cx);
    });
    shot.settle(Duration::from_millis(600));
    shot.save("modal-likes");
}
