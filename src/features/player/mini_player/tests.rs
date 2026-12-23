use std::time::Duration;

use gpui::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
    point, px,
};

use super::{MiniPlayer, tools::Picker};
use crate::{
    features::player::song_card::{PlaylistRef, SongCard},
    models::{Cover, Track, TrackArtist},
    player::Player,
    snapshot::Snapshot,
    theme::{ActiveTheme as _, ThemeMode},
};

fn track(id: &str, title: &str, artist: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        artists: vec![TrackArtist {
            id: Some("UClYV6hHlupm_S_ObS1W-DYw".into()),
            name: artist.into(),
        }],
        duration_ms: 213_000,
        cover: Some(Cover {
            url: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            ..Cover::default()
        }),
        ..Track::default()
    }
}

/// Puts a paused session into storage, where the player finds it.
fn store_session() {
    let data = std::env::temp_dir().join(format!("liner-snapshot-{}", std::process::id()));
    // SAFETY: snapshots run with --test-threads=1.
    unsafe { std::env::set_var("LINER_DATA_DIR", &data) };
    let queue = vec![track(
        "dQw4w9WgXcQ",
        "Never Gonna Give You Up",
        "Rick Astley",
    )];
    crate::storage::save(
        "liner_player_session_v2",
        &serde_json::json!({
            "queue": queue, "currentIndex": 0, "durationMs": 213000, "volume": 0.36,
            "repeat": "all", "shuffle": true,
        }),
    );
    crate::storage::save(
        "liner_player_resume_v1",
        &serde_json::json!({ "trackId": "dQw4w9WgXcQ", "positionMs": 83000 }),
    );
    crate::storage::flush();
}

/// The sleeve at the left edge of a window, as the app frame places it.
struct Framed(gpui::Entity<MiniPlayer>);

impl Render for Framed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(cx.colors().bg_canvas).child(
            div()
                .w(crate::theme::layout::sleeve(window.viewport_size()))
                .h_full()
                .child(self.0.clone()),
        )
    }
}

fn player_shot(mode: ThemeMode, height: f32) -> (Snapshot, gpui::Entity<MiniPlayer>) {
    let mut mini = None;
    let shot = Snapshot::open(1100., height, mode, |window, cx| {
        let player = cx.new(|cx| MiniPlayer::new(window, cx));
        mini = Some(player.clone());
        cx.new(|_| Framed(player))
    });
    (shot, mini.expect("the view was built"))
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_mini_player() {
    store_session();
    let (mut shot, mini) = player_shot(ThemeMode::Dark, 760.);
    shot.settle(Duration::from_secs(5));
    shot.save("mini-dark");
    for (picker, name) in [
        (Picker::Equalizer, "mini-eq"),
        (Picker::Speed, "mini-speed"),
    ] {
        shot.update(|_, cx| mini.update(cx, |mini, cx| mini.toggle(picker, cx)));
        shot.settle(Duration::from_secs(2));
        shot.save(name);
    }
    let (mut shot, mini) = player_shot(ThemeMode::Light, 760.);
    shot.settle(Duration::from_secs(5));
    shot.save("mini-light");
    shot.update(|_, cx| {
        mini.update(cx, |mini, cx| {
            mini.info
                .update(cx, |info, cx| info.open_menu(point(px(120.), px(400.)), cx))
        })
    });
    shot.settle(Duration::from_secs(1));
    shot.save("mini-menu-light");
    shot.update(|_, cx| Player::global(cx).update(cx, |p, cx| p.stop_and_clear(cx)));
    shot.settle(Duration::from_secs(1));
    shot.save("mini-empty-light");
    shot.update(|_, cx| {
        Player::global(cx).update(cx, |p, cx| {
            p.set_eq_gains(vec![4., 3., 2., 0., -1., -2., 0., 1.5, 3., 5.], cx);
            p.set_eq_enabled(true, cx);
            p.save_eq_preset("My curve", cx);
            p.set_reverb_enabled(true, cx);
            p.set_reverb_level(0.4, cx);
        })
    });
    for (picker, name) in [
        (Picker::Equalizer, "mini-eq-light"),
        (Picker::Speed, "mini-speed-light"),
    ] {
        shot.update(|_, cx| mini.update(cx, |mini, cx| mini.toggle(picker, cx)));
        shot.settle(Duration::from_secs(2));
        shot.save(name);
    }
}

struct Rows;

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = |id: &'static str, title: &str| {
            let mut track = track("dQw4w9WgXcQ", title, "Rick Astley");
            track.explicit = id != "plain";
            SongCard::new(id, track).duration("3:33").on_play(|_, _| {})
        };
        let mut unavailable = track("9bZkp7q19f0", "Not Yet Released", "Somebody");
        unavailable.unavailable = true;
        div()
            .flex()
            .flex_col()
            .size_full()
            .p(px(16.))
            .bg(cx.colors().bg_primary)
            .child(row("plain", "Never Gonna Give You Up").release_date("1987"))
            .child(row("explicit", "A very long title that cannot possibly fit into the row and so has to be cut off with an ellipsis").highlight("title"))
            .child(row("compact", "Compact").compact())
            .child(row("numbered", "Numbered").hide_artists().track_number(7))
            .child(row("flat", "Cover without artists").hide_artists())
            .child(row("round", "Artist").circle().no_menu())
            .child(
                row("listed", "In a playlist").playlist(PlaylistRef {
                    id: "p".into(),
                    item_id: None,
                    title: "Mine".into(),
                }),
            )
            .child(SongCard::new("soon", unavailable).duration("3:00").on_play(|_, _| {}))
    }
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_song_cards() {
    for (mode, name) in [
        (ThemeMode::Dark, "cards-dark"),
        (ThemeMode::Light, "cards-light"),
    ] {
        let mut shot = Snapshot::open(720., 640., mode, |_, cx| cx.new(|_| Rows));
        shot.settle(Duration::from_secs(4));
        // the context menu of the first row
        let at = point(px(200.), px(40.));
        shot.save(name);
        shot.update(|window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                    button: gpui::MouseButton::Right,
                    position: at,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
        });
        shot.settle(Duration::from_secs(1));
        shot.save(&format!("{name}-menu"));
    }
}
