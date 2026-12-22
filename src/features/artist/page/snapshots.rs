use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Window,
    div, point, px,
};

use super::ArtistPage;
use crate::{
    innertube::catalog,
    models::{SearchResult, SearchType},
    runtime,
    snapshot::Snapshot,
    theme::{ActiveTheme as _, ThemeMode},
};

/// The page on the shell's page color.
struct Frame(Entity<ArtistPage>);

impl Render for Frame {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.colors().bg_primary)
            .child(self.0.clone())
    }
}

fn artist_id(name: &'static str) -> String {
    let results =
        futures::executor::block_on(runtime::io(catalog::search(name, SearchType::Artist)));
    results
        .expect("the search runs")
        .expect("the search answers")
        .into_iter()
        .find_map(|result| match result {
            SearchResult::Artist { id, .. } => Some(id),
            _ => None,
        })
        .expect("an artist is found")
}

fn open(id: &str, width: f32, height: f32, mode: ThemeMode) -> (Snapshot, Entity<ArtistPage>) {
    let mut page = None;
    let shot = Snapshot::open(width, height, mode, |window, cx| {
        let view = cx.new(|cx| ArtistPage::new(id.to_owned().into(), window, cx));
        page = Some(view.clone());
        cx.new(|_| Frame(view))
    });
    (shot, page.expect("built"))
}

fn scroll(shot: &mut Snapshot, page: &Entity<ArtistPage>, to: f32) {
    shot.update(|_, cx| {
        page.update(cx, |page, cx| {
            page.scroll.set_offset(point(px(0.), px(-to)));
            cx.notify();
        })
    });
    shot.settle(Duration::from_secs(3));
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_artist_page() {
    let id = artist_id("Daft Punk");
    let (mut shot, page) = open(&id, 1100., 800., ThemeMode::Dark);
    shot.save("artist-loading-dark");
    shot.settle(Duration::from_secs(9));
    shot.save("artist-dark");
    scroll(&mut shot, &page, 420.);
    shot.save("artist-scrolled-dark");
    scroll(&mut shot, &page, 3000.);
    shot.save("artist-bottom-dark");
    scroll(&mut shot, &page, 0.);
    shot.update(|_, cx| page.update(cx, |page, cx| page.open_profile(cx)));
    shot.settle(Duration::from_secs(3));
    shot.save("artist-profile-dark");
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_artist_page_light_and_missing() {
    let id = artist_id("Billie Eilish");
    let (mut shot, _page) = open(&id, 1100., 800., ThemeMode::Light);
    shot.settle(Duration::from_secs(9));
    shot.save("artist-light");
    let (mut shot, _page) = open("UCnothing_here_at_all_000", 900., 600., ThemeMode::Dark);
    shot.settle(Duration::from_secs(5));
    shot.save("artist-missing-dark");
}
