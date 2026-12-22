use std::time::Duration;

use gpui::App;

use super::*;
use crate::{
    innertube::catalog,
    models::Track,
    snapshot::Snapshot,
    state::{
        SavedItem, SavedKind,
        import_store::{ImportJob, ImportResult, ImportStatus},
    },
    theme::ThemeMode,
};

fn tracks() -> Vec<Track> {
    futures::executor::block_on(runtime::io(catalog::radio("fJ9rUzIMcZQ")))
        .expect("the runtime runs")
        .expect("the radio loads")
}

fn fill(tracks: &[Track], cx: &mut App) {
    Library::global(cx).update(cx, |library, cx| {
        for (index, title) in ["Late night drive", "Focus", "Running", "Empty one"]
            .into_iter()
            .enumerate()
        {
            let id = library.create_playlist(title, None, cx);
            let take = [12, 1, 3, 0][index];
            let added = tracks.iter().skip(index * 9).take(take).cloned().collect();
            library.add_tracks(&id, added, cx);
        }
        for track in tracks.iter().take(7) {
            library.set_liked(track.clone(), true, cx);
        }
        for (index, kind) in [SavedKind::Album, SavedKind::Artist, SavedKind::Playlist]
            .into_iter()
            .enumerate()
        {
            let track = &tracks[20 + index];
            library.toggle_saved(
                SavedItem {
                    id: format!("saved-{index}"),
                    kind,
                    title: track.title.clone(),
                    subtitle: Some(track.artists_line()),
                    cover_url: track.cover_url().to_owned(),
                    track_count: Some(11),
                    ..Default::default()
                },
                cx,
            );
        }
    });
}

fn job(status: ImportStatus) -> ImportJob {
    ImportJob {
        id: "job".into(),
        source_url: String::new(),
        title: Some("Road trip from elsewhere".into()),
        description: None,
        status,
        requires_decision: status == ImportStatus::AwaitingDecision,
        playlist_id: None,
        result: ImportResult {
            total: 120,
            imported: 60,
            skipped: 12,
            ..Default::default()
        },
        error: None,
        created_at: String::new(),
        finished_at: None,
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_library() {
    let tracks = tracks();
    for (mode, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        let mut page = None;
        let mut shot = Snapshot::open(980., 760., mode, |window, cx| {
            let view = cx.new(|cx| LibraryPage::new(window, cx));
            page = Some(view.clone());
            view
        });
        let page = page.expect("the page is built");
        if mode == ThemeMode::Dark {
            shot.update(|_, cx| fill(&tracks, cx));
        }
        shot.settle(Duration::from_secs(4));
        shot.save(&format!("library-{name}"));
        for (status, shown) in [
            (ImportStatus::Running, "running"),
            (ImportStatus::AwaitingDecision, "review"),
        ] {
            shot.update(|window, cx| {
                Import::global(cx).update(cx, |import, cx| {
                    import.job = Some(job(status));
                    cx.notify();
                });
                page.update(cx, |page, cx| {
                    let at = gpui::point(gpui::px(500.), gpui::px(300.));
                    page.menu = (status == ImportStatus::Running).then(|| {
                        let item = MenuItem::new("remove", t("common.remove_from_library"))
                            .icon("icons/lu/lu-trash2.svg")
                            .danger(true);
                        (at, vec![item])
                    });
                    cx.notify();
                });
                window.refresh();
            });
            shot.settle(Duration::from_secs(1));
            shot.save(&format!("library-{shown}-{name}"));
        }
        shot.update(|_, cx| {
            Import::global(cx).update(cx, |import, cx| {
                import.job = None;
                cx.notify();
            });
            page.update(cx, |page, _| page.menu = None);
        });
        shot.update(|_, cx| page.update(cx, |page, cx| page.set_view(ViewMode::List, cx)));
        shot.settle(Duration::from_secs(2));
        shot.save(&format!("library-list-{name}"));
        shot.update(|_, cx| {
            page.update(cx, |page, cx| {
                page.set_view(ViewMode::Grid, cx);
                page.set_tab(Tab::Albums, cx);
                page.search
                    .update(cx, |input, cx| input.set_text("zzz", cx));
                page.set_query("zzz".into(), cx);
            });
        });
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("library-nothing-{name}"));
    }
}
