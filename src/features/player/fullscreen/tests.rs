use std::time::Duration;

use gpui::AppContext as _;

use super::FullscreenPlayer;
use crate::{
    models::{Cover, LyricLine, Lyrics, Track, TrackArtist},
    player::Player,
    snapshot::Snapshot,
    state::{Modal, Modals, lyrics_library},
    theme::ThemeMode,
};

fn cover() -> String {
    let path = std::env::temp_dir().join("resonance-fullscreen-cover.png");
    let image = image::RgbImage::from_fn(240, 240, |x, y| {
        if (x as i32 - 70).pow(2) + (y as i32 - 80).pow(2) < 3600 {
            image::Rgb([236, 150, 60])
        } else if x + y > 280 {
            image::Rgb([40, 90, 190])
        } else {
            image::Rgb([150, 40, 110])
        }
    });
    image.save(&path).expect("the cover is written");
    format!("file://{}", path.display())
}

fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: "Paper Lanterns".into(),
        artists: vec![TrackArtist {
            id: None,
            name: "The Invented Band".into(),
        }],
        duration_ms: 214_000,
        cover: Some(Cover {
            url: cover(),
            width: None,
            height: None,
        }),
        explicit: true,
        ..Track::default()
    }
}

/// Puts `track` in the stored session, so the player restores it paused.
fn restore(track: &Track, position_ms: u64) {
    let dir = std::env::temp_dir().join(format!("resonance-snapshot-{}", std::process::id()));
    // SAFETY: snapshots run with --test-threads=1, before anything reads the variable.
    unsafe { std::env::set_var("RESONANCE_DATA_DIR", &dir) };
    crate::storage::save(
        "resonance_player_session_v2",
        &serde_json::json!({
            "queue": [track], "currentIndex": 0, "durationMs": track.duration_ms, "volume": 0.5,
        }),
    );
    crate::storage::save(
        "resonance_player_resume_v1",
        &serde_json::json!({ "trackId": track.id, "positionMs": position_ms }),
    );
}

fn words(synced: bool) -> Lyrics {
    let texts = [
        "Morning folds the paper lanterns",
        "Seven kettles start to sing",
        "I keep a window for the weather and another one for you to look through",
        "Slow boats drifting",
        "Nobody counts the stairs",
        "Green ink on a ticket",
        "We walk until the streetlights blink",
        "Then we walk a little more",
    ];
    Lyrics {
        lines: texts
            .iter()
            .enumerate()
            .map(|(i, text)| LyricLine {
                start_ms: if synced { 4_000 + i as u64 * 9_000 } else { 0 },
                end_ms: if synced { 12_500 + i as u64 * 9_000 } else { 0 },
                text: (*text).into(),
                words: Vec::new(),
            })
            .collect(),
        synced,
        source: Some("Source: Musixmatch".into()),
    }
}

fn open(width: f32, height: f32, mode: ThemeMode) -> Snapshot {
    let mut shot = Snapshot::open(width, height, mode, |window, cx| {
        cx.new(|cx| FullscreenPlayer::new(window, cx))
    });
    shot.update(|_, cx| {
        Player::global(cx).update(cx, |player, cx| player.set_fullscreen(true, cx));
    });
    shot
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_fullscreen_lyrics() {
    let song = track("snapshot-timed");
    restore(&song, 23_000);
    lyrics_library::store(&song.id, words(true));
    let mut shot = open(1200., 780., ThemeMode::Dark);
    shot.settle(Duration::from_millis(2_500));
    println!("{}", shot.save("fullscreen-timed").display());

    let song = track("snapshot-plain");
    restore(&song, 0);
    lyrics_library::store(&song.id, words(false));
    let mut shot = open(1100., 705., ThemeMode::Light);
    shot.settle(Duration::from_millis(2_000));
    println!("{}", shot.save("fullscreen-plain-light").display());
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_fullscreen_missing() {
    let song = track("local:snapshot");
    restore(&song, 61_000);
    let mut shot = open(1200., 780., ThemeMode::Dark);
    shot.settle(Duration::from_millis(2_000));
    println!("{}", shot.save("fullscreen-missing").display());
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_stats_and_report() {
    use crate::{features::lyrics::ReportLyricsDialog, features::player::StatsModal};
    let song = track("snapshot-stats");
    restore(&song, 23_000);
    let mut shot = Snapshot::open(800., 700., ThemeMode::Dark, |window, cx| {
        cx.new(|cx| StatsModal::new(window, cx))
    });
    shot.update(|_, cx| {
        Modals::global(cx).update(cx, |modals, cx| modals.show(Modal::Stats, cx));
    });
    shot.settle(Duration::from_millis(800));
    println!("{}", shot.save("stats-dark").display());

    let mut shot = Snapshot::open(600., 500., ThemeMode::Light, |window, cx| {
        cx.new(|cx| ReportLyricsDialog::new(window, cx))
    });
    shot.update(|_, cx| {
        Modals::global(cx).update(cx, |modals, cx| {
            modals.show(Modal::LyricsReport(track("snapshot-report")), cx)
        });
    });
    shot.settle(Duration::from_millis(800));
    println!("{}", shot.save("report-light").display());
}
