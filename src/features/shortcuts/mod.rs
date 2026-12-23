//! Keyboard shortcuts of the main window: port of `useGlobalShortcuts.ts` and
//! `shortcutGuards.ts`.
//!
//! System-wide shortcuts and media keys (`electron/mediaShortcuts.ts`, `mediaSession`) are not
//! ported: GPUI has no API for them.

mod key_repeat;

pub use key_repeat::note_key_down;

use gpui::{App, Global, KeystrokeEvent, Window, WindowId};

use crate::{
    player::{Player, PlayerStatus, volume},
    router::{Route, Router},
    state::{
        Connectivity, Modals, Shortcuts, Updater, YoutubeAuth,
        share_store::Share,
        shortcut_matching::{matches_shortcut, step_volume_level},
        shortcuts_store::ShortcutScope,
    },
};

const SEEK_STEP_MS: u64 = 5_000;
const TEXT_INPUT_CONTEXT: &str = "ResonanceTextInput";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    PlayPause,
    Next,
    Previous,
    Fullscreen,
    Queue,
    Mute,
    Search,
    SeekBackward,
    SeekForward,
    VolumeUp,
    VolumeDown,
}

/// In the order the original tries them: the first binding that matches wins.
const COMMANDS: [(Command, &str); 11] = [
    (Command::PlayPause, "playPause"),
    (Command::Next, "nextTrack"),
    (Command::Previous, "prevTrack"),
    (Command::Fullscreen, "toggleFullscreen"),
    (Command::Queue, "toggleQueue"),
    (Command::Mute, "toggleMute"),
    (Command::Search, "search"),
    (Command::SeekBackward, "seekBackward"),
    (Command::SeekForward, "seekForward"),
    (Command::VolumeUp, "volumeUp"),
    (Command::VolumeDown, "volumeDown"),
];

#[derive(Default)]
struct IgnoredWindows(Vec<WindowId>);

impl Global for IgnoredWindows {}

/// A window with its own keys (the mini player, the overlay): these shortcuts skip it.
#[allow(dead_code)]
pub fn ignore_window(window: WindowId, cx: &mut App) {
    cx.default_global::<IgnoredWindows>().0.push(window);
}

/// Starts listening for the shortcuts of `Shortcuts`' main app section, and Escape.
pub fn init(cx: &mut App) {
    cx.observe_keystrokes(on_keystroke).detach();
}

fn command_for<'a>(
    keystroke: &gpui::Keystroke,
    binding: impl Fn(&str) -> &'a str,
) -> Option<Command> {
    COMMANDS
        .iter()
        .find(|(_, action)| matches_shortcut(keystroke, binding(action)))
        .map(|(command, _)| *command)
}

/// A dialog is over the page: shortcuts wait.
fn overlay_open(cx: &App) -> bool {
    let modals = Modals::global(cx).read(cx);
    modals.open.is_some()
        || modals.settings_open
        || modals.profile_open
        || Connectivity::global(cx).read(cx).modal_open
        || Updater::global(cx).read(cx).is_dialog_open
        || YoutubeAuth::global(cx).read(cx).open
        || Share::global(cx).read(cx).item.is_some()
}

fn on_keystroke(event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if cx
        .try_global::<IgnoredWindows>()
        .is_some_and(|ignored| ignored.0.contains(&id))
        || Shortcuts::global(cx).read(cx).is_recording()
    {
        return;
    }
    let typing = event
        .context_stack
        .iter()
        .any(|context| context.contains(TEXT_INPUT_CONTEXT));
    let held = key_repeat::is_held();

    if event.keystroke.key == "escape" {
        if !held && !overlay_open(cx) {
            escape(typing, cx);
        }
        return;
    }
    // a key an action has already answered is not a shortcut
    if typing || event.action.is_some() || overlay_open(cx) {
        return;
    }

    let shortcuts = Shortcuts::global(cx).read(cx);
    let Some(command) = command_for(&event.keystroke, |action| {
        shortcuts.get(ShortcutScope::MainApp, action)
    }) else {
        return;
    };
    let (step, hold_repeats) = (shortcuts.volume_step(), shortcuts.volume_hold_repeats());
    // only the arrow keys act again while held
    let arrow = matches!(
        event.keystroke.key.as_str(),
        "up" | "down" | "left" | "right"
    );
    if held && !arrow {
        return;
    }
    let is_volume = matches!(command, Command::VolumeUp | Command::VolumeDown);
    if held && is_volume && !hold_repeats {
        return;
    }
    run(command, step, cx);
}

/// Closes what is on top, else goes back from a page that was drilled into.
fn escape(typing: bool, cx: &mut App) {
    let modals = Modals::global(cx);
    let (search, drawer) = {
        let modals = modals.read(cx);
        (modals.search_open, modals.right_drawer_open)
    };
    if search {
        modals.update(cx, |modals, cx| modals.close_search(cx));
        return;
    }
    // Escape in a text field belongs to the field
    if typing {
        return;
    }
    if drawer {
        modals.update(cx, |modals, cx| modals.set_right_drawer_open(false, cx));
        return;
    }
    let player = Player::global(cx);
    if player.read(cx).state().fullscreen {
        player.update(cx, |player, cx| player.set_fullscreen(false, cx));
        return;
    }
    let router = Router::global(cx);
    let current = router.read(cx);
    let drilled = matches!(
        current.current(),
        Route::Artist { .. }
            | Route::Playlist { .. }
            | Route::LocalTracks
            | Route::CachedTracks
            | Route::SavedLikes
            | Route::Collection { .. }
    );
    if drilled {
        let back = current.can_go_back();
        router.update(cx, |router, cx| {
            if back {
                router.back(cx);
            } else {
                router.push(Route::Library, cx);
            }
        });
    }
}

fn run(command: Command, volume_step: f32, cx: &mut App) {
    let player = Player::global(cx);
    let modals = Modals::global(cx);
    match command {
        Command::Queue => modals.update(cx, |modals, cx| modals.toggle_right_drawer(cx)),
        Command::Search => modals.update(cx, |modals, cx| modals.open_search(cx)),
        _ => player.update(cx, |player, cx| match command {
            Command::PlayPause => player.toggle_play_pause(cx),
            Command::Next => player.next(cx),
            Command::Previous => player.previous(cx),
            Command::Fullscreen => {
                let state = player.state();
                let open = !state.fullscreen;
                if !open || (player.current_track().is_some() && state.status != PlayerStatus::Idle)
                {
                    player.set_fullscreen(open, cx);
                }
            }
            Command::Mute => player.toggle_mute(cx),
            Command::SeekBackward => {
                let position = player.position_now().saturating_sub(SEEK_STEP_MS);
                player.seek(position, cx);
            }
            Command::SeekForward => {
                let position = player.position_now() + SEEK_STEP_MS;
                let duration = player.state().duration_ms;
                player.seek(
                    if duration > 0 {
                        position.min(duration)
                    } else {
                        position
                    },
                    cx,
                );
            }
            Command::VolumeUp | Command::VolumeDown => {
                let direction = if command == Command::VolumeUp { 1 } else { -1 };
                let level = volume::to_level(player.state().volume);
                let next = step_volume_level(level, direction, volume_step);
                player.set_volume(volume::to_gain(next), cx);
            }
            Command::Queue | Command::Search => {}
        }),
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::{Command, command_for};
    use crate::state::shortcuts_store::ShortcutScope;

    #[test]
    fn default_bindings_reach_their_commands() {
        let binding = |action: &str| ShortcutScope::MainApp.default_for(action).unwrap_or("");
        let press = |source: &'static str| command_for(&Keystroke::parse(source).unwrap(), binding);
        assert_eq!(press("space"), Some(Command::PlayPause));
        assert_eq!(press("ctrl-right"), Some(Command::Next));
        assert_eq!(press("right"), Some(Command::SeekForward));
        assert_eq!(press("q"), Some(Command::Queue));
        assert_eq!(press("/"), Some(Command::Search));
        assert_eq!(press("up"), Some(Command::VolumeUp));
        assert_eq!(press("cmd-q"), None);
    }
}
