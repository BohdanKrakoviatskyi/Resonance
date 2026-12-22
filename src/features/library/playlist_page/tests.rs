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

/// The liked songs offer the accounts that are signed in, and show the chosen one's.
#[test]
#[ignore = "draws pictures"]
fn walk_likes_of_accounts() {
    use crate::{
        innertube::account::AccountInfo,
        state::{SoundCloudStatus, YoutubeStatus},
    };
    let (mut shot, page) = open(ThemeMode::Dark, |cx| {
        crate::i18n::set_locale("ru");
        Library::global(cx).update(cx, |library, cx| {
            for track in library.liked().to_vec() {
                library.set_liked(track, false, cx);
            }
        });
        LIKES.to_owned()
    });
    let track = |id: &str, title: &str| Track {
        id: id.into(),
        title: title.into(),
        duration_ms: 200_000,
        ..Default::default()
    };
    let shown = |shot: &mut Snapshot| {
        shot.update(|_, cx| {
            page.update(cx, |page, cx| {
                let titles: Vec<_> = page.sorted.iter().map(|t| t.title.to_string()).collect();
                (titles, page.likes_tabs(cx).is_some())
            })
        })
    };
    assert_eq!(shown(&mut shot), (vec![], false));

    let songs = vec![track("sc:1", "Cloud one"), track("sc:2", "Cloud two")];
    shot.update(|_, cx| {
        SoundCloudAuth::global(cx).update(cx, |auth, cx| {
            auth.status = SoundCloudStatus::SignedIn(Default::default());
            cx.notify();
        });
        AccountLikes::global(cx).update(cx, |likes, cx| {
            likes.show(LikesSource::SoundCloud, songs, cx);
        });
    });
    shot.settle(Duration::from_millis(300));
    let cloud = vec!["Cloud one".to_owned(), "Cloud two".to_owned()];
    assert_eq!(shown(&mut shot), (cloud.clone(), false), "one account: no choice");
    shot.save("likes-one-account");

    shot.update(|_, cx| {
        YoutubeAuth::global(cx).update(cx, |auth, cx| {
            auth.status = YoutubeStatus::SignedIn(std::sync::Arc::new(AccountInfo {
                name: "Listener".into(),
                ..Default::default()
            }));
            cx.notify();
        });
    });
    shot.update(|_, cx| {
        AccountLikes::global(cx).update(cx, |likes, cx| {
            likes.show(LikesSource::Youtube, vec![track("AAAAAAAAAAA", "Tube one")], cx);
        });
        Library::global(cx).update(cx, |library, cx| {
            library.set_liked(track("BBBBBBBBBBB", "Own one"), true, cx);
        });
    });
    shot.settle(Duration::from_millis(500));
    assert_eq!(shown(&mut shot), (cloud, true));
    shot.save("likes-accounts");

    shot.update(|_, cx| {
        page.update(cx, |page, cx| page.choose_likes(LikesTab::Youtube, cx));
    });
    assert_eq!(shown(&mut shot).0, ["Tube one"]);
    shot.settle(Duration::from_millis(300));
    shot.save("likes-youtube");

    shot.update(|_, cx| {
        YoutubeAuth::global(cx).update(cx, |auth, cx| {
            auth.status = YoutubeStatus::SignedOut;
            cx.notify();
        });
    });
    shot.settle(Duration::from_millis(300));
    assert_eq!(shown(&mut shot).0, ["Cloud one", "Cloud two"], "signed out: gone");
    crate::i18n::set_locale("en");
}
