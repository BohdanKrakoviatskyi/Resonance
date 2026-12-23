//! Pictures of the home page and the wave settings.

use std::time::Duration;

use gpui::AppContext as _;

use super::{HomePage, WaveSettingsModal};
use crate::{
    models::{Cover, Track, TrackArtist},
    snapshot::Snapshot,
    state::{History, Library, Modal, Modals},
    theme::ThemeMode,
};

fn track(id: &str, title: &str, artist: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artists: vec![TrackArtist {
            id: None,
            name: artist.into(),
        }],
        cover: Some(Cover {
            url: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            width: None,
            height: None,
        }),
        ..Track::default()
    }
}

fn fill(cx: &mut gpui::App) {
    let liked = [
        track("dQw4w9WgXcQ", "Never Gonna Give You Up", "Rick Astley"),
        track("fJ9rUzIMcZQ", "Bohemian Rhapsody", "Queen"),
        track("kJQP7kiw5Fk", "Despacito", "Luis Fonsi"),
        track("JGwWNGJdvx8", "Shape of You", "Ed Sheeran"),
        track("OPf0YbXqDm0", "Uptown Funk", "Mark Ronson"),
        track("hTWKbfoikeg", "Smells Like Teen Spirit", "Nirvana"),
    ];
    for track in liked {
        History::global(cx).update(cx, |history, cx| history.record(track.clone(), cx));
        Library::global(cx).update(cx, |library, cx| library.set_liked(track, true, cx));
    }
}

fn page(mode: ThemeMode, width: f32, height: f32) -> Snapshot {
    Snapshot::open(width, height, mode, |window, cx| {
        fill(cx);
        cx.new(|cx| HomePage::new(window, cx))
    })
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_home() {
    // the first picture is the skeleton, before anything answered
    let mut shot = page(ThemeMode::Dark, 1130., 1100.);
    shot.save("home-loading");
    shot.settle(Duration::from_secs(12));
    shot.save("home-dark");
    let mut light = page(ThemeMode::Light, 1130., 760.);
    light.settle(Duration::from_secs(8));
    light.save("home-light");
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_wave_settings() {
    let mut shot = Snapshot::open(700., 600., ThemeMode::Dark, |window, cx| {
        fill(cx);
        cx.new(|cx| WaveSettingsModal::new(window, cx))
    });
    shot.update(|_, cx| {
        Modals::global(cx).update(cx, |modals, cx| modals.show(Modal::WaveSettings, cx));
    });
    shot.settle(Duration::from_secs(1));
    shot.save("wave-settings");
}

/// No likes or history: public playlists stand in for the mixes. Then nothing at all answered.
#[test]
#[ignore = "draws pictures"]
fn snapshot_home_empty() {
    let empty = |cx: &mut gpui::App| {
        History::global(cx).update(cx, |history, cx| history.clear(cx));
        let liked = Library::global(cx).read(cx).liked().to_vec();
        for track in liked {
            Library::global(cx).update(cx, |library, cx| library.set_liked(track, false, cx));
        }
        crate::storage::remove("liner_daily_mixes_v1");
    };
    let mut shot = Snapshot::open(900., 1150., ThemeMode::Dark, |window, cx| {
        empty(cx);
        cx.new(|cx| HomePage::new(window, cx))
    });
    shot.settle(Duration::from_secs(10));
    shot.save("home-empty-library");

    let mut failed = Snapshot::open(900., 600., ThemeMode::Dark, |window, cx| {
        empty(cx);
        super::feed::keep(
            crate::state::MusicService::Youtube,
            Default::default(),
            true,
        );
        cx.new(|cx| HomePage::new(window, cx))
    });
    failed.settle(Duration::from_secs(1));
    failed.save("home-failed");
}
