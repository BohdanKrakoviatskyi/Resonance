//! Pictures of the frame with its keys.

use std::time::Duration;

use gpui::{
    App, AppContext as _, ExternalPaths, FileDropEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, PlatformInput, point, px,
};

use super::AppFrame;
use crate::{
    router::{Route, Router, navigate},
    snapshot::Snapshot,
    state::{
        ConnectionIssue, Connectivity, Import, Library, LocalTracks, Modals, SidebarPrefs,
        import_store::{ImportJob, ImportStatus},
        local::LocalImportResult,
        local_library_store::LocalImported,
    },
    theme::ThemeMode,
};

const SETTLED: Duration = Duration::from_millis(900);

/// Puts a paused session into storage, so the mini player shows without a sound.
fn store_session() {
    let data = std::env::temp_dir().join(format!("liner-snapshot-{}", std::process::id()));
    // SAFETY: snapshots run with --test-threads=1.
    unsafe { std::env::set_var("LINER_DATA_DIR", &data) };
    let track = serde_json::json!({
        "id": "dQw4w9WgXcQ",
        "title": "Never Gonna Give You Up",
        "artists": [{ "name": "Rick Astley" }],
        "durationMs": 213000,
    });
    crate::storage::save(
        "liner_player_session_v2",
        &serde_json::json!({ "queue": [track], "currentIndex": 0, "durationMs": 213000 }),
    );
    crate::storage::save(
        "liner_player_resume_v1",
        &serde_json::json!({ "trackId": "dQw4w9WgXcQ", "positionMs": 83000 }),
    );
    crate::storage::flush();
}

fn open(width: f32, height: f32, mode: ThemeMode, route: Route) -> Snapshot {
    store_session();
    let mut shot = Snapshot::open(width, height, mode, |window, cx| {
        crate::features::shortcuts::init(cx);
        navigate(route, cx);
        cx.new(|cx| AppFrame::new(window, cx))
    });
    shot.settle(SETTLED);
    shot
}

/// Some playlists, the second one pinned.
fn fill_library(shot: &mut Snapshot) {
    shot.update(|_, cx| {
        let ids: Vec<String> = Library::global(cx).update(cx, |library, cx| {
            ["Night drive", "Focus", "Run"]
                .iter()
                .map(|title| library.create_playlist(title, None, cx))
                .collect()
        });
        SidebarPrefs::global(cx).update(cx, |prefs, cx| {
            if !prefs.is_pinned(&ids[1]) {
                prefs.toggle_pin(&ids[1], cx);
            }
        });
    });
    shot.settle(SETTLED);
}

fn send(shot: &mut Snapshot, event: PlatformInput) {
    shot.update(|window, cx| {
        window.dispatch_event(event, cx);
    });
    shot.settle(SETTLED);
}

fn press(shot: &mut Snapshot, key: &'static str) {
    let key = Keystroke::parse(key).expect("a key");
    shot.update(|window, cx| {
        window.dispatch_keystroke(key, cx);
    });
    shot.settle(SETTLED);
}

fn route(shot: &mut Snapshot) -> Route {
    shot.update(|_, cx: &mut App| Router::global(cx).read(cx).current().clone())
}

fn save(shot: &mut Snapshot, name: &str) {
    println!("{}", shot.save(name).display());
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_shell_dark() {
    let mut shot = open(1200., 780., ThemeMode::Dark, Route::Library);
    fill_library(&mut shot);
    shot.update(|_, cx| {
        Connectivity::global(cx).update(cx, |this, cx| {
            this.active_issue = Some(ConnectionIssue::Offline);
            cx.notify();
        });
        LocalTracks::global(cx).update(cx, |_, cx| {
            cx.emit(LocalImported(LocalImportResult {
                added: Vec::new(),
                duplicates: 0,
                failed: vec!["broken.mp3".into(), "notes.flac".into()],
            }));
        });
    });
    shot.settle(SETTLED);
    save(&mut shot, "shell-dark");

    // the context menu of the first playlist
    send(
        &mut shot,
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Right,
            position: point(px(33.), px(409.)),
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }),
    );
    save(&mut shot, "shell-menu-dark");
    press(&mut shot, "escape");

    // files dragged over the window
    let at = point(px(600.), px(390.));
    shot.update(|window, cx| {
        let paths = ExternalPaths(vec!["/tmp/a.mp3".into(), "/tmp/b.mp3".into()].into());
        let entered = FileDropEvent::Entered {
            position: at,
            paths,
        };
        let _ = window.draw(cx);
        window.dispatch_event(PlatformInput::FileDrop(entered), cx);
        let _ = window.draw(cx);
        let pending = FileDropEvent::Pending { position: at };
        window.dispatch_event(PlatformInput::FileDrop(pending), cx);
    });
    shot.settle(SETTLED);
    assert!(shot.update(|_, cx| cx.has_active_drag()), "a drag is on");
    save(&mut shot, "shell-drop-dark");
    send(&mut shot, PlatformInput::FileDrop(FileDropEvent::Exited));
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_shell_light() {
    let mut shot = open(1100., 705., ThemeMode::Light, Route::Library);
    fill_library(&mut shot);
    shot.update(|_, cx| {
        Import::global(cx).update(cx, |import, cx| {
            import.job = Some(ImportJob {
                id: "job".into(),
                source_url: String::new(),
                title: None,
                description: None,
                status: ImportStatus::Running,
                requires_decision: false,
                playlist_id: None,
                result: Default::default(),
                error: None,
                created_at: String::new(),
                finished_at: None,
            });
            cx.notify();
        });
    });
    shot.settle(SETTLED);
    save(&mut shot, "shell-light");

    shot.update(|_, cx| {
        Modals::global(cx).update(cx, |modals, cx| modals.set_right_drawer_open(true, cx));
    });
    shot.settle(SETTLED);
    save(&mut shot, "shell-drawer-light");
    press(&mut shot, "escape");
    let open = shot.update(|_, cx| Modals::global(cx).read(cx).right_drawer_open);
    assert!(!open, "escape closes the queue");
}

#[test]
#[ignore = "draws pictures"]
fn snapshot_shell_keys_and_login() {
    let mut shot = open(1100., 705., ThemeMode::Dark, Route::Library);
    shot.update(|_, cx| navigate(Route::LocalTracks, cx));
    shot.settle(SETTLED);
    save(&mut shot, "shell-detail-dark");
    press(&mut shot, "escape");
    assert_eq!(
        route(&mut shot),
        Route::Library,
        "escape leaves a detail page"
    );
    press(&mut shot, "q");
    assert!(shot.update(|_, cx| Modals::global(cx).read(cx).right_drawer_open));
    save(&mut shot, "shell-drawer-dark");
    press(&mut shot, "q");
    press(&mut shot, "f");
    save(&mut shot, "shell-fullscreen-dark");
    press(&mut shot, "escape");
    press(&mut shot, "/");
    save(&mut shot, "shell-search-player-dark");
    press(&mut shot, "escape");
    shot.update(|_, cx| navigate(Route::Login, cx));
    shot.settle(SETTLED);
    save(&mut shot, "shell-login-dark");
}

/// A flat picture for `track`, in its own colors.
fn drawn_cover(index: u32) -> String {
    let colors: [[[u8; 3]; 3]; 4] = [
        [[28, 92, 122], [240, 190, 84], [226, 92, 60]],
        [[126, 34, 58], [238, 150, 120], [250, 224, 190]],
        [[34, 84, 60], [168, 206, 120], [240, 236, 200]],
        [[62, 48, 120], [150, 130, 226], [246, 176, 90]],
    ];
    let [back, shape, spot] = colors[index as usize % colors.len()];
    let picture = image::RgbImage::from_fn(400, 400, |x, y| {
        let (x, y) = (x as i32, y as i32);
        let away = (x - 260).pow(2) + (y - 150).pow(2);
        let color = match index % 4 {
            _ if away < 4_900 => spot,
            0 if y > 230 + (x - 200).abs() / 3 => shape,
            1 if (x + y) / 40 % 3 == 0 => shape,
            2 if (x - 130).pow(2) + (y - 300).pow(2) < 22_500 => shape,
            3 if (x / 50 + 2) * 40 > 400 - y => shape,
            _ => back,
        };
        image::Rgb(color)
    });
    let path = std::env::temp_dir().join(format!(
        "liner-shell-{}-cover-{index}.png",
        std::process::id()
    ));
    picture.save(&path).expect("the cover is written");
    format!("file://{}", path.display())
}

/// The whole window in use, without a network: a page tinted by its cover, and the bottom player's
/// like, popups, queue and fullscreen button clicked where they are drawn.
#[test]
#[ignore = "draws pictures"]
fn snapshot_shell_player_in_use() {
    use crate::{models::Cover, models::Track, player::Player};
    let songs = [
        ("Тихая частота", "Северный Приём", 213),
        ("Станция без имени", "Мира Ковач", 187),
        ("Огни на шкале", "Северный Приём", 254),
        ("Paper Lanterns", "The Invented Band", 231),
        ("Средние волны", "Хор Диспетчеров", 176),
        ("Ночной эфир", "Мира Ковач", 302),
        ("Лампа на окне", "Хор Диспетчеров", 198),
        ("Slow Boats", "The Invented Band", 265),
    ];
    let tracks: Vec<Track> = (0u32..)
        .zip(songs)
        .map(|(ix, (title, artist, seconds))| Track {
            id: format!("local-look-{ix}"),
            title: title.into(),
            artists: vec![crate::models::TrackArtist {
                id: None,
                name: artist.into(),
            }],
            duration_ms: seconds * 1_000,
            cover: Some(Cover {
                url: drawn_cover(ix),
                width: None,
                height: None,
            }),
            ..Track::default()
        })
        .collect();
    let data = std::env::temp_dir().join(format!("liner-snapshot-{}", std::process::id()));
    // SAFETY: snapshots run with --test-threads=1.
    unsafe { std::env::set_var("LINER_DATA_DIR", &data) };
    crate::storage::save(
        "liner_player_session_v2",
        &serde_json::json!({ "queue": tracks, "currentIndex": 0, "durationMs": 213000, "volume": 0.4 }),
    );
    crate::storage::save(
        "liner_player_resume_v1",
        &serde_json::json!({ "trackId": tracks[0].id, "positionMs": 83000 }),
    );
    crate::storage::flush();

    for (mode, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        let mut shot = Snapshot::open(1200., 780., mode, |window, cx| {
            crate::features::shortcuts::init(cx);
            crate::i18n::set_locale("ru");
            navigate(Route::Library, cx);
            cx.new(|cx| AppFrame::new(window, cx))
        });
        let id = shot.update(|_, cx| {
            Library::global(cx).update(cx, |library, cx| {
                if let Some(first) = library.playlists().first() {
                    return first.id.to_string();
                }
                for (title, from) in [("Ночная смена", 0), ("Утро", 2), ("В дорогу", 4)]
                {
                    let id = library.create_playlist(title, None, cx);
                    library.add_tracks(&id, tracks[from..].to_vec(), cx);
                }
                let id = library.create_playlist("Дальний приём", None, cx);
                library.add_tracks(&id, tracks.clone(), cx);
                id
            })
        });
        shot.settle(Duration::from_secs(2));
        save(&mut shot, &format!("use-library-{name}"));
        shot.update(|_, cx| navigate(Route::Playlist { id: id.into() }, cx));
        shot.settle(Duration::from_secs(2));
        save(&mut shot, &format!("use-playlist-{name}"));

        let liked =
            |shot: &mut Snapshot| shot.update(|_, cx| Library::global(cx).read(cx).liked().len());
        let before = liked(&mut shot);
        shot.click(212., 741.);
        shot.settle(SETTLED);
        assert_ne!(liked(&mut shot), before, "the heart is under the pointer");

        shot.click(620., 688.);
        shot.settle(SETTLED);
        let at = shot.update(|_, cx| Player::global(cx).read(cx).position_now());
        assert!(
            (95_000..125_000).contains(&at),
            "the dial seeks to its middle: {at}"
        );

        for (popup, x) in [("equalizer", 949.), ("speed", 983.)] {
            shot.click(x, 741.);
            shot.settle(SETTLED);
            save(&mut shot, &format!("use-{popup}-{name}"));
            press(&mut shot, "escape");
        }
        shot.click(1017., 741.);
        shot.settle(SETTLED);
        save(&mut shot, &format!("use-queue-{name}"));
        shot.click(1017., 741.);
        shot.click(1167., 741.);
        shot.settle(Duration::from_secs(2));
        let open = shot.update(|_, cx| Player::global(cx).read(cx).state().fullscreen);
        assert!(open, "the last tool opens the fullscreen player");
        save(&mut shot, &format!("use-fullscreen-{name}"));
        shot.update(|_, cx| {
            Player::global(cx).update(cx, |player, cx| player.set_fullscreen(false, cx))
        });
    }
    crate::i18n::set_locale("en");
}

/// The smallest window: nothing in the sidebar, the library toolbar or the player is cut.
#[test]
#[ignore = "draws pictures"]
fn snapshot_shell_smallest() {
    let mut shot = open(1100., 705., ThemeMode::Dark, Route::Library);
    shot.update(|_, _| crate::i18n::set_locale("ru"));
    fill_library(&mut shot);
    save(&mut shot, "shell-smallest");
    crate::i18n::set_locale("en");
}
