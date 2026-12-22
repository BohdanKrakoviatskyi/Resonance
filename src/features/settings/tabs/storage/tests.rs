use std::time::Duration;

use gpui::AppContext as _;

use super::{ClearKind, StorageTab};
use crate::{
    models::Track,
    state::{CachedTracks, Library, lyrics_library},
    theme::ThemeMode,
};

#[test]
#[ignore = "draws pictures"]
fn snapshot_settings_storage() {
    for (mode, name) in [
        (ThemeMode::Dark, "storage-dark"),
        (ThemeMode::Light, "storage-light"),
    ] {
        let mut tab = None;
        let mut shot = crate::snapshot::Snapshot::open(660., 660., mode, |window, cx| {
            let view = cx.new(|cx| StorageTab::new(window, cx));
            tab = Some(view.clone());
            view
        });
        let tab = tab.expect("the tab is built");
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("{name}-empty"));
        shot.update(|_, cx| {
            let track = Track {
                id: "snapshot".into(),
                title: "Snapshot".into(),
                ..Track::default()
            };
            let mut audio = b"OggS".to_vec();
            audio.resize(7 * 1024 * 1024, 0);
            CachedTracks::global(cx).update(cx, |cache, cx| cache.store(track.clone(), audio, cx));
            Library::global(cx).update(cx, |library, cx| library.toggle_like(track, cx));
            lyrics_library::clear();
        });
        shot.settle(Duration::from_secs(2));
        shot.save(name);
        if mode == ThemeMode::Dark {
            shot.update(|_, cx| tab.update(cx, |tab, cx| tab.clear(ClearKind::Cache, 7 << 20, cx)));
            shot.settle(Duration::from_millis(400));
            shot.save("storage-clearing");
            shot.settle(Duration::from_secs(2));
            shot.save("storage-cleared");
        }
    }
}
