use std::time::Duration;

use gpui::{App, Entity};

use super::*;
use crate::{innertube::catalog, runtime, snapshot::Snapshot, theme::ThemeMode};

fn open(
    mode: ThemeMode,
    id: impl FnOnce(&mut App) -> String + 'static,
) -> (Snapshot, Entity<PlaylistPage>) {
    let mut page = None;
    let shot = Snapshot::open(980., 760., mode, |window, cx| {
        let id = id(cx);
        let view = cx.new(|cx| PlaylistPage::new(id.into(), window, cx));
        page = Some(view.clone());
        view
    });
    (shot, page.expect("the page is built"))
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_playlist() {
    let tracks = futures::executor::block_on(runtime::io(catalog::radio("fJ9rUzIMcZQ")))
        .expect("the runtime runs")
        .expect("the radio loads");
    for (mode, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        let added = tracks.clone();
        let (mut shot, page) = open(mode, move |cx| {
            Library::global(cx).update(cx, |library, cx| {
                for track in added.iter().take(5) {
                    library.set_liked(track.clone(), true, cx);
                }
                let id = library.create_playlist(
                    "Late night drive",
                    Some("Songs for the empty road"),
                    cx,
                );
                library.add_tracks(&id, added, cx);
                id
            })
        });
        shot.settle(Duration::from_secs(4));
        shot.save(&format!("playlist-{name}"));
        shot.update(|_, cx| {
            page.update(cx, |page, cx| {
                page.scroll
                    .set_offset(gpui::point(gpui::px(0.), gpui::px(-900.)));
                cx.notify();
            });
        });
        shot.settle(Duration::from_millis(500));
        shot.save(&format!("playlist-scrolled-{name}"));
        shot.update(|_, cx| {
            page.update(cx, |page, cx| {
                page.scroll.set_offset(gpui::Point::default());
                cx.notify();
            });
        });
        shot.update(|window, cx| {
            page.update(cx, |page, cx| {
                page.edit(edit::Field::Title, window, cx);
            });
        });
        shot.settle(Duration::from_millis(500));
        shot.save(&format!("playlist-editing-{name}"));
        shot.update(|_, cx| {
            page.update(cx, |page, cx| {
                page.editing = None;
                page.search
                    .update(cx, |input, cx| input.set_text("zzzz", cx));
                page.set_query("zzzz".into(), cx);
                page.scroll.set_offset(gpui::Point::default());
            });
        });
        shot.settle(Duration::from_millis(500));
        shot.save(&format!("playlist-nothing-{name}"));
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_playlist_empty() {
    for (id, name) in [("likes", "likes-empty"), ("gone", "playlist-missing")] {
        let (mut shot, _page) = open(ThemeMode::Dark, move |cx| {
            Library::global(cx).update(cx, |library, cx| {
                for track in library.liked().to_vec() {
                    library.set_liked(track, false, cx);
                }
            });
            id.to_owned()
        });
        shot.settle(Duration::from_secs(2));
        shot.save(name);
    }
}
