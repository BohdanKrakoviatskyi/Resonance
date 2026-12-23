//! Drives the whole interface without a window: real clicks, real requests, silent playback.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, IntoElement, MouseButton, ParentElement as _, Render, Styled as _,
    Window, div, px,
};

use crate::{
    features::artist::ArtistLink,
    models::TrackArtist,
    player::{Player, PlayerStatus},
    router::{Route, Router},
    shell::AppFrame,
    snapshot::Snapshot,
    state::{History, Library},
    theme::ThemeMode,
};

fn seconds(value: f32) -> Duration {
    Duration::from_secs_f32(value)
}

fn open(mode: ThemeMode) -> Snapshot {
    let _ = env_logger::builder().is_test(true).try_init();
    let mut shot = Snapshot::open(1200., 780., mode, |window, cx| {
        crate::features::shortcuts::init(cx);
        Player::global(cx).update(cx, |player, cx| player.set_volume(0., cx));
        cx.new(|cx| AppFrame::new(window, cx))
    });
    shot.settle(seconds(4.));
    shot
}

fn status(shot: &mut Snapshot) -> (PlayerStatus, u64, String) {
    shot.update(|_, cx| {
        let player = Player::global(cx).read(cx);
        let title = player.current_track().map(|track| track.title.to_string());
        (player.state().status, player.position_now(), title.unwrap_or_default())
    })
}

fn route(shot: &mut Snapshot) -> Route {
    shot.update(|_, cx| Router::global(cx).read(cx).current().clone())
}

/// Search, play, pause.
#[test]
#[ignore = "network"]
fn walk_search_and_playback() {
    let mut shot = open(ThemeMode::Dark);
    shot.save("walk-1-home");
    shot.click(489., 31.);
    shot.settle(seconds(0.5));
    shot.type_text("daft punk");
    shot.settle(seconds(4.));
    shot.save("walk-2-search");
    // the second row is the first song
    shot.click(600., 260.);
    shot.settle(seconds(7.));
    shot.save("walk-3-playing");
    let playing = status(&mut shot);
    println!("after click: {playing:?}");
    shot.key("escape");
    shot.settle(seconds(0.6));
    shot.save("walk-4-player");
    shot.settle(seconds(1.5));
    let later = status(&mut shot);
    println!("later: {later:?}");
    assert_eq!(later.0, PlayerStatus::Playing);
    assert!(later.1 > playing.1);
    shot.key("space");
    shot.settle(seconds(0.6));
    println!("space: {:?}", status(&mut shot));
    assert_eq!(status(&mut shot).0, PlayerStatus::Paused);
    let heard = shot.update(|_, cx| History::global(cx).read(cx).items().len());
    println!("history: {heard}, likes: {}", shot.update(|_, cx| Library::global(cx).read(cx).liked().len()));
    assert_eq!(heard, 1);
}

/// Every page from the header and the rail and an album from the home page.
#[test]
#[ignore = "network"]
fn walk_pages() {
    let mut shot = open(ThemeMode::Dark);
    shot.settle(seconds(3.));
    shot.click(475., 373.);
    shot.settle(seconds(5.));
    shot.save("walk-mix");
    println!("mix route: {:?}", route(&mut shot));
    assert!(matches!(route(&mut shot), Route::Collection { .. }));
    shot.click(415., 31.);
    shot.settle(seconds(1.));
    shot.click(475., 660.);
    shot.settle(seconds(5.));
    shot.save("walk-album");
    shot.click_with(600., 420., MouseButton::Right, 1);
    shot.settle(seconds(0.5));
    shot.save("walk-album-menu");
    shot.key("escape");
    for (name, x) in [("library", 567.), ("settings", 653.)] {
        shot.click(x, 31.);
        shot.settle(seconds(1.5));
        shot.save(&format!("walk-{name}"));
    }
    shot.key("escape");
    shot.settle(seconds(0.5));
    for (name, y) in [("likes", 84.), ("cached", 132.), ("local", 180.), ("profile", 744.)] {
        shot.click(1168., y);
        shot.settle(seconds(1.5));
        shot.save(&format!("walk-{name}"));
    }
}

fn play_radio(shot: &mut Snapshot) {
    let tracks = futures::executor::block_on(crate::runtime::io(async {
        crate::innertube::catalog::radio("fJ9rUzIMcZQ").await
    }));
    let tracks = tracks.expect("the task runs").expect("a radio");
    shot.update(|_, cx| {
        Player::global(cx).update(cx, |player, cx| player.play_queue(tracks, 0, None, None, cx));
    });
    shot.settle(seconds(5.));
}

/// The sleeve: like, seek, next, popups, queue, fullscreen.
#[test]
#[ignore = "network"]
fn walk_player() {
    let mut shot = open(ThemeMode::Dark);
    play_radio(&mut shot);
    let first = status(&mut shot);
    println!("start: {first:?}");
    assert_eq!(first.0, PlayerStatus::Playing);
    shot.click(326., 692.);
    let liked = shot.update(|_, cx| Library::global(cx).read(cx).liked().len());
    println!("liked: {liked}");
    assert_eq!(liked, 1);
    // the middle of the timeline
    shot.click(180., 626.);
    shot.settle(seconds(3.));
    let seeked = status(&mut shot);
    println!("seek: {seeked:?}");
    assert!(seeked.1 > 120_000);
    // the next track
    shot.click(160., 692.);
    shot.settle(seconds(4.));
    let next = status(&mut shot);
    println!("next: {next:?}");
    assert_ne!(next.2, first.2);
    for (name, x) in [("equalizer", 219.), ("speed", 251.)] {
        shot.click(x, 748.);
        shot.settle(seconds(0.8));
        shot.save(&format!("walk-{name}"));
        shot.key("escape");
        shot.settle(seconds(0.4));
    }
    shot.click(283., 748.);
    shot.settle(seconds(1.2));
    shot.save("walk-queue");
    // the fourth row below the second one
    shot.drag(&[(950., 330.), (950., 300.), (950., 250.), (950., 200.), (950., 190.)]);
    shot.settle(seconds(1.));
    shot.save("walk-queue-moved");
    shot.click(315., 748.);
    shot.settle(seconds(4.));
    shot.save("walk-fullscreen");
    shot.key("escape");
    shot.settle(seconds(1.));
    let open = shot.update(|_, cx| Player::global(cx).read(cx).state().fullscreen);
    assert!(!open, "escape closes the fullscreen player");
}

/// Creating a playlist, adding to it, every settings tab, the light theme.
#[test]
#[ignore = "network"]
fn walk_library_and_settings() {
    let mut shot = open(ThemeMode::Light);
    shot.click(567., 31.);
    shot.settle(seconds(1.));
    shot.click(794., 164.);
    shot.settle(seconds(0.8));
    shot.type_text("road trip");
    shot.settle(seconds(0.4));
    shot.save("walk-create");
    shot.key("enter");
    shot.settle(seconds(1.5));
    let playlists = shot.update(|_, cx| Library::global(cx).read(cx).playlists().len());
    println!("playlists: {playlists}, route: {:?}", route(&mut shot));
    assert_eq!(playlists, 1);
    shot.save("walk-created");
    shot.key("escape");
    shot.click(653., 31.);
    shot.settle(seconds(1.));
    for (name, y) in [
        ("account", 143.), ("playback", 215.), ("shortcuts", 281.), ("appearance", 353.),
        ("overlay", 388.), ("youtube", 461.), ("discord", 494.), ("storage", 566.), ("about", 599.),
    ] {
        shot.click(210., y);
        shot.settle(seconds(0.9));
        shot.save(&format!("walk-settings-{name}"));
    }
}

/// What the listener sees when YouTube gives no audio.
#[test]
#[ignore = "network"]
fn walk_refused() {
    let mut shot = open(ThemeMode::Dark);
    let track = crate::models::Track {
        id: "AAAAAAAAAAA".into(),
        title: "Missing".into(),
        ..Default::default()
    };
    shot.update(|_, cx| {
        Player::global(cx).update(cx, |player, cx| player.play_queue(vec![track], 0, None, None, cx));
    });
    shot.settle(seconds(2.5));
    println!("refused: {:?}", status(&mut shot));
    shot.save("walk-refused");
}

struct ArtistNames;

impl Render for ArtistNames {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = |name: &str| TrackArtist {
            name: name.into(),
            ..Default::default()
        };
        div()
            .size_full()
            .child(div().h(px(40.)).child(ArtistLink::new("known", vec![name("Daft Punk")])))
            .child(div().h(px(40.)).child(ArtistLink::new(
                "missing",
                vec![name("zzqxv no such artist 81723645")],
            )))
    }
}

/// Clicks on artists that came without an id: they are searched for by name.
#[test]
#[ignore = "network"]
fn walk_artist_without_id() {
    let mut shot = Snapshot::open(600., 200., ThemeMode::Dark, |_, cx| cx.new(|_| ArtistNames));
    shot.settle(seconds(0.5));
    shot.click(20., 50.);
    shot.settle(seconds(4.));
    println!("missing: {:?}", route(&mut shot));
    shot.click(20., 10.);
    shot.settle(seconds(4.));
    println!("known: {:?}", route(&mut shot));
    assert!(matches!(route(&mut shot), Route::Artist { .. }));
}

/// Everything follows the service chosen in the settings.
#[test]
#[ignore = "network"]
fn walk_services() {
    use crate::{
        innertube::account::AccountInfo,
        state::{MusicService, Services, SoundCloudAuth, SoundCloudStatus, YoutubeAuth, YoutubeStatus},
    };
    let mut shot = open(ThemeMode::Dark);
    shot.update(|_, cx| {
        crate::i18n::set_locale("ru");
        SoundCloudAuth::global(cx).update(cx, |auth, cx| {
            auth.status = SoundCloudStatus::SignedIn(Default::default());
            cx.notify();
        });
        YoutubeAuth::global(cx).update(cx, |auth, cx| {
            auth.status = YoutubeStatus::SignedIn(std::sync::Arc::new(AccountInfo::default()));
            cx.notify();
        });
    });
    for (service, name) in [
        (MusicService::SoundCloud, "soundcloud"),
        (MusicService::Youtube, "youtube"),
    ] {
        shot.update(|_, cx| {
            Services::global(cx).update(cx, |services, cx| services.choose(service, cx));
        });
        shot.settle(seconds(5.));
        shot.save(&format!("walk-service-home-{name}"));
        shot.scroll(600., 500., -500.);
        shot.settle(seconds(1.));
        shot.save(&format!("walk-service-rows-{name}"));
        shot.scroll(600., 500., 500.);
        shot.key("/");
        shot.type_text("drake");
        shot.settle(seconds(3.));
        shot.save(&format!("walk-service-search-{name}"));
        shot.key("escape");
        shot.settle(seconds(0.5));
    }
    crate::i18n::set_locale("en");
}
