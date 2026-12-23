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
    let data = std::env::temp_dir().join(format!("resonance-snapshot-{}", std::process::id()));
    // SAFETY: snapshots run with --test-threads=1.
    unsafe { std::env::set_var("RESONANCE_DATA_DIR", &data) };
    let track = serde_json::json!({
        "id": "dQw4w9WgXcQ",
        "title": "Never Gonna Give You Up",
        "artists": [{ "name": "Rick Astley" }],
        "durationMs": 213000,
    });
    crate::storage::save(
        "resonance_player_session_v2",
        &serde_json::json!({ "queue": [track], "currentIndex": 0, "durationMs": 213000 }),
    );
    crate::storage::save(
        "resonance_player_resume_v1",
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
