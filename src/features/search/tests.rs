//! The history mapping, and pictures of the panel with its keys.

use std::time::Duration;

use gpui::{App, AppContext as _, Entity, Keystroke};

use super::{
    SearchPanel,
    model::{Filter, Hit, HitKind, query_item},
};
use crate::{
    models::{SearchResult, Track, TrackArtist},
    shell::AppFrame,
    snapshot::Snapshot,
    state::{Modals, SearchHistory},
    theme::ThemeMode,
};

const SETTLED: Duration = Duration::from_millis(600);

fn song() -> Hit {
    Hit::new(SearchResult::Track(Track {
        id: "song".into(),
        title: "Intro".into(),
        artists: vec![TrackArtist {
            id: None,
            name: "The xx".into(),
        }],
        duration_ms: 128_000,
        ..Track::default()
    }))
}

#[test]
fn history_keeps_what_reopens_a_result() {
    assert!(query_item("  ").is_none());
    let query = query_item(" The XX ").expect("a query");
    assert_eq!(
        (query.id.as_str(), query.title.as_str()),
        ("query:the xx", "The XX")
    );
    assert!(Hit::remembered(&query).is_none());

    let item = song().history_item();
    assert_eq!(item.duration.as_deref(), Some("2:08"));
    let hit = Hit::remembered(&item).expect("a song");
    assert_eq!(hit.kind, HitKind::Track);
    assert_eq!(hit.track, song().track);
}

struct Stage {
    shot: Snapshot,
    frame: Entity<AppFrame>,
}

impl Stage {
    fn open(width: f32, height: f32, mode: ThemeMode) -> Self {
        let mut frame = None;
        let mut shot = Snapshot::open(width, height, mode, |window, cx| {
            crate::features::shortcuts::init(cx);
            SearchHistory::global(cx).update(cx, |history, cx| history.clear(cx));
            let view = cx.new(|cx| AppFrame::new(window, cx));
            frame = Some(view.clone());
            view
        });
        shot.settle(SETTLED);
        Self {
            shot,
            frame: frame.expect("the frame"),
        }
    }

    fn press(&mut self, key: &'static str) {
        let key = Keystroke::parse(key).expect("a key");
        self.shot.update(|window, cx| {
            window.dispatch_keystroke(key, cx);
        });
        self.shot.settle(SETTLED);
    }

    fn panel(&mut self) -> Entity<SearchPanel> {
        let frame = self.frame.clone();
        self.shot.update(|_, cx| {
            frame
                .read(cx)
                .search_panel()
                .downcast::<SearchPanel>()
                .expect("the search panel")
        })
    }

    fn change(&mut self, change: impl FnOnce(&mut SearchPanel, &mut gpui::Context<SearchPanel>)) {
        let panel = self.panel();
        self.shot
            .update(|_, cx| panel.update(cx, |panel, cx| change(panel, cx)));
        self.shot.settle(SETTLED);
    }

    fn search_open(&mut self) -> bool {
        self.shot
            .update(|_, cx: &mut App| Modals::global(cx).read(cx).search_open)
    }

    fn remember(&mut self) {
        self.shot.update(|_, cx| {
            SearchHistory::global(cx).update(cx, |history, cx| {
                for item in [
                    song().history_item(),
                    query_item("Massive Attack").expect("a query"),
                    query_item("Кино").expect("a query"),
                ] {
                    history.add_item(item, cx);
                }
            });
        });
        self.shot.settle(SETTLED);
    }

    fn save(&mut self, name: &str) {
        println!("{}", self.shot.save(name).display());
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_search_dark() {
    let mut stage = Stage::open(1200., 780., ThemeMode::Dark);
    stage.press("/");
    assert!(stage.search_open());
    let panel = stage.panel();
    let typed = stage.shot.update(|_, cx| panel.read(cx).query.clone());
    assert_eq!(typed, "", "the shortcut is not typed");
    stage.save("search-blank-dark");

    stage.remember();
    stage.save("search-history-dark");
    stage.press("down");
    stage.press("down");
    stage.save("search-history-selected-dark");

    stage.change(|panel, cx| panel.show("zzzz", Vec::new(), cx));
    stage.save("search-empty-dark");
    stage.change(|panel, cx| panel.show_failure("offline.issue_offline_title", cx));
    stage.save("search-error-dark");

    stage.press("escape");
    assert!(!stage.search_open());
    stage.save("search-closed-dark");
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_search_light() {
    let mut stage = Stage::open(1100., 705., ThemeMode::Light);
    stage.remember();
    stage.press("/");
    stage.save("search-history-light");
    stage.change(|panel, cx| {
        panel.set_filter(Filter::Artists, cx);
        panel.show("xx", vec![song()], cx);
    });
    stage.save("search-results-light");

    crate::i18n::set_locale("ru");
    stage.change(|panel, cx| panel.set_filter(Filter::SoundCloud, cx));
    stage.save("search-filters-ru");
    crate::i18n::set_locale("en");
}
