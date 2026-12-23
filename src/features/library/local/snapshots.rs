use std::{path::PathBuf, time::Duration};

use gpui::{AppContext as _, ExternalPaths, FileDropEvent, PlatformInput, point, px};

use super::LocalTracksPage;
use crate::{
    features::library::{cached::CachedTracksPage, saved::SavedLikesPage},
    models::{Cover, Track, TrackArtist},
    snapshot::Snapshot,
    state::{CachedTracks, LocalTracks},
    theme::ThemeMode,
};

/// Short silent wav files.
fn wavs() -> Vec<PathBuf> {
    let dir = std::env::temp_dir().join(format!("resonance-wavs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    [
        "01. Kino - Zvezda.wav",
        "02. Boards of Canada - Dayvan.wav",
        "Silence.wav",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| {
        let data = 8000u32 * (i as u32 + 1);
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(8000u32.to_le_bytes());
        wav.extend(8000u32.to_le_bytes());
        wav.extend([1, 0, 8, 0]);
        wav.extend(b"data");
        wav.extend(data.to_le_bytes());
        wav.resize(wav.len() + data as usize, 128);
        let path = dir.join(name);
        std::fs::write(&path, wav).unwrap();
        path
    })
    .collect()
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_local() {
    for (mode, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        let mut shot = Snapshot::open(900., 620., mode, |window, cx| {
            cx.new(|cx| LocalTracksPage::new(window, cx))
        });
        shot.update(|_, cx| {
            LocalTracks::global(cx).update(cx, |s, cx| {
                s.remove_all(cx);
            })
        });
        shot.settle(Duration::from_millis(500));
        shot.save(&format!("local-empty-{name}"));

        let files = wavs();
        let paths = ExternalPaths(files.into_iter().collect());
        let at = point(px(450.), px(300.));
        shot.update(|window, cx| {
            window.refresh();
            let _ = window.draw(cx);
            window.dispatch_event(
                PlatformInput::FileDrop(FileDropEvent::Entered {
                    position: at,
                    paths,
                }),
                cx,
            );
            let _ = window.draw(cx);
            window.dispatch_event(
                PlatformInput::FileDrop(FileDropEvent::Pending { position: at }),
                cx,
            );
        });
        shot.settle(Duration::from_millis(500));
        shot.save(&format!("local-drag-{name}"));
        shot.update(|window, cx| {
            window.dispatch_event(
                PlatformInput::FileDrop(FileDropEvent::Submit { position: at }),
                cx,
            );
        });
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("local-list-{name}"));
        let count = shot.update(|_, cx| LocalTracks::global(cx).read(cx).tracks().len());
        assert_eq!(count, 3, "the dropped files were imported");
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_cached_and_saved() {
    let mut shot = Snapshot::open(900., 560., ThemeMode::Dark, |window, cx| {
        cx.new(|cx| CachedTracksPage::new(window, cx))
    });
    shot.update(|_, cx| {
        CachedTracks::global(cx).update(cx, |store, cx| {
            for (i, title) in ["Dreams", "Nightcall"].into_iter().enumerate() {
                let track = Track {
                    id: format!("vid{i:08}"),
                    title: title.into(),
                    artists: vec![TrackArtist {
                        id: None,
                        name: "Band".into(),
                    }],
                    duration_ms: 200_000,
                    cover: Some(Cover {
                        url: "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let mut audio = b"ID3".to_vec();
                audio.resize(1_500_000, 0);
                store.store(track, audio, cx);
            }
        });
    });
    shot.settle(Duration::from_secs(1));
    shot.save("cached-dark");

    let mut shot = Snapshot::open(900., 560., ThemeMode::Dark, |window, cx| {
        cx.new(|cx| SavedLikesPage::new(window, cx))
    });
    shot.settle(Duration::from_millis(500));
    shot.save("saved-empty-dark");
}
