use std::{cell::RefCell, rc::Rc};

use gpui::AppContext as _;

use super::*;
use crate::{
    models::{Cover, TrackArtist},
    theme::ThemeMode,
};

fn track(title: &str) -> Track {
    Track {
        id: "invented-id".into(),
        title: title.into(),
        artists: vec![TrackArtist {
            id: None,
            name: "Invented Artist".into(),
        }],
        duration_ms: 200_000,
        cover: Some(Cover {
            url: "images/my-wave-backdrop.png".into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The content alone: no overlay window is opened and nothing plays.
#[test]
#[ignore = "draws pictures"]
fn snapshot_overlay() {
    let cases = [
        ("overlay-card", false, "Paper Lanterns", None, false, 63_000),
        (
            "overlay-lyrics",
            true,
            "Paper Lanterns",
            Some("And the city hums along"),
            true,
            63_000,
        ),
        (
            "overlay-long",
            true,
            "A very long title that cannot fit beside the controls",
            Some("This line of the song is far too long to fit in the tray at once"),
            false,
            170_000,
        ),
    ];
    for (name, tray, title, line, liked, position_ms) in cases {
        let height = if tray { 86. } else { 56. };
        let made = Rc::new(RefCell::new(None));
        let keep = made.clone();
        let mut shot =
            crate::snapshot::Snapshot::open(320., height, ThemeMode::Dark, move |window, cx| {
                OverlaySettings::global(cx).update(cx, |settings, cx| {
                    settings.update_values(|values| values.mascot = tray, cx);
                });
                let view = cx.new(|cx| OverlayPlayer::new(window, cx));
                *keep.borrow_mut() = Some(view.clone());
                view
            });
        shot.update(|_, cx| {
            let Some(view) = made.borrow().clone() else {
                return;
            };
            view.update(cx, |this, cx| {
                let track = track(title);
                // already "fetched": nothing is asked of YouTube
                this.lyrics_track = Some(track.id.clone());
                this.lyrics = line.map(|text| {
                    let lines = vec![LyricLine {
                        start_ms: position_ms - 2_000,
                        text: text.into(),
                        ..Default::default()
                    }];
                    (track.id.clone(), Arc::new(lines))
                });
                this.preview = Some(Model {
                    track: Some(track),
                    playing: true,
                    position_ms,
                    duration_ms: 200_000,
                    liked,
                });
                this.load(cx);
                cx.notify();
            });
        });
        shot.settle(Duration::from_secs(2));
        shot.save(name);
    }
}
