use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
    div,
};

use super::CollectionPage;
use crate::{
    innertube::catalog,
    models::{SearchResult, SearchType},
    router::{CollectionKind, Preview},
    runtime,
    snapshot::Snapshot,
    theme::{ActiveTheme as _, ThemeMode},
};

struct Frame(Entity<CollectionPage>);

impl Render for Frame {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.colors().bg_primary)
            .child(self.0.clone())
    }
}

fn search(query: &'static str, kind: SearchType) -> (String, Preview) {
    let results = futures::executor::block_on(runtime::io(catalog::search(query, kind)));
    results
        .expect("the search runs")
        .expect("the search answers")
        .into_iter()
        .find_map(|result| match result {
            SearchResult::Album {
                id, title, cover, ..
            }
            | SearchResult::Playlist {
                id, title, cover, ..
            } => Some((
                id,
                Preview {
                    title: Some(title.into()),
                    subtitle: None,
                    cover_url: cover.map(|cover| cover.url.into()),
                },
            )),
            _ => None,
        })
        .expect("something is found")
}

fn open(
    kind: CollectionKind,
    id: &str,
    preview: Preview,
    mode: ThemeMode,
) -> (Snapshot, Entity<CollectionPage>) {
    let mut page = None;
    let shot = Snapshot::open(1000., 700., mode, |window, cx| {
        let view =
            cx.new(|cx| CollectionPage::new(kind, id.to_owned().into(), preview, window, cx));
        page = Some(view.clone());
        cx.new(|_| Frame(view))
    });
    (shot, page.expect("built"))
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_collection_album() {
    let (id, preview) = search("Daft Punk Discovery", SearchType::Album);
    let (mut shot, page) = open(CollectionKind::Album, &id, preview.clone(), ThemeMode::Dark);
    shot.save("album-loading-dark");
    shot.settle(Duration::from_secs(8));
    shot.save("album-dark");
    let input = shot.update(|_, cx| page.read(cx).input.clone());
    shot.update(|_, cx| {
        input.update(cx, |input, cx| {
            input.set_text("zzzz", cx);
            cx.emit(crate::ui::TextInputEvent::Change("zzzz".into()));
        })
    });
    shot.settle(Duration::from_secs(2));
    shot.save("album-search-empty-dark");
    let (mut shot, _page) = open(CollectionKind::Album, &id, preview, ThemeMode::Light);
    shot.settle(Duration::from_secs(8));
    shot.save("album-light");
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_collection_playlist_and_missing() {
    let (id, preview) = search("lofi beats", SearchType::Playlist);
    let (mut shot, page) = open(CollectionKind::Playlist, &id, preview, ThemeMode::Dark);
    shot.settle(Duration::from_secs(8));
    shot.save("playlist-dark");
    shot.update(|_, cx| {
        let page = page.read(cx);
        println!(
            "tracks {} of {:?}, more: {}",
            page.tracks.len(),
            page.data.as_ref().map(|data| data.track_count),
            page.continuation.is_some()
        );
    });
    let (mut shot, _page) = open(
        CollectionKind::Playlist,
        "daily-mix-9",
        Preview::default(),
        ThemeMode::Dark,
    );
    shot.settle(Duration::from_secs(1));
    shot.save("mix-missing-dark");
}
