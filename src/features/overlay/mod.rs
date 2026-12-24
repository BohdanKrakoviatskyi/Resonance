//! The now-playing overlay window: port of `electron/overlay.ts` and `useOverlaySync.ts`.

mod backdrop;
mod glyphs;
mod lyrics_tray;
mod overlay_lyrics;
mod overlay_player;
mod pixel_mascot;
mod presence;

use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Global, Pixels, Point,
    Subscription, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowHandle, WindowKind, WindowOptions, point, px,
};
use serde::{Deserialize, Serialize};

use self::{overlay_player::OverlayPlayer, presence::Presence};
use crate::{
    player::Player,
    shell::AppFrame,
    state::{
        OverlaySettings, Shortcuts, overlay_settings_store::OverlayPosition,
        shortcut_matching::matches_shortcut,
    },
    storage,
};

const POSITION_KEY: &str = "resonance_overlay_position_v1";
const BLUR_DELAY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Remembered {
    x: f32,
    y: f32,
}

/// What a window was opened with; a change opens a new one.
#[derive(Clone, Copy, PartialEq)]
struct Shape {
    position: OverlayPosition,
    remember: bool,
    show_lyrics: bool,
    always_on_top: bool,
}

#[derive(Default)]
struct Overlay {
    presence: Presence,
    main: Option<AnyWindowHandle>,
    main_active: bool,
    window: Option<(WindowHandle<OverlayPlayer>, Shape)>,
    opening: Option<Task<()>>,
    blur: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

struct GlobalOverlay(Entity<Overlay>);
impl Global for GlobalOverlay {}

fn overlay(cx: &App) -> Option<Entity<Overlay>> {
    cx.try_global::<GlobalOverlay>()
        .map(|global| global.0.clone())
}

fn has_track(cx: &App) -> bool {
    Player::global(cx).read(cx).current_track().is_some()
}

/// Changes why the overlay is out, then opens or closes the window to match.
fn change(cx: &mut App, apply: impl FnOnce(&mut Presence, &App)) {
    let Some(overlay) = overlay(cx) else { return };
    let mut presence = overlay.read(cx).presence;
    apply(&mut presence, cx);
    overlay.update(cx, |this, _| this.presence = presence);
    // windows cannot be opened from inside another window's update
    cx.defer(sync);
}

/// The toggle shortcut: shows the overlay, or puts it away.
pub fn toggle(cx: &mut App) {
    change(cx, |presence, cx| {
        let values = OverlaySettings::global(cx).read(cx).values();
        presence.toggle(values, has_track(cx));
    });
}

/// For the window controls: call when the main window is minimized.
pub fn main_window_minimized(cx: &mut App) {
    change(cx, |presence, cx| {
        let values = OverlaySettings::global(cx).read(cx).values();
        presence.minimized(values, has_track(cx));
    });
}

/// Brings the main window up (`F`, or a double click on the card).
fn focus_main_window(cx: &mut App) {
    let Some(main) = overlay(cx).and_then(|overlay| overlay.read(cx).main) else {
        return;
    };
    cx.defer(move |cx| {
        if main
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            cx.activate(true);
        }
    });
}

fn close(cx: &mut App) {
    let Some(overlay) = overlay(cx) else { return };
    let Some((window, _)) = overlay.update(cx, |this, _| this.window.take()) else {
        return;
    };
    if let Err(error) = window.update(cx, |_, window, _| window.remove_window()) {
        log::debug!("overlay: {error}");
    }
}

/// Makes the window agree with the settings and the reasons to show it.
fn sync(cx: &mut App) {
    let Some(overlay) = overlay(cx) else { return };
    let values = OverlaySettings::global(cx).read(cx).values().clone();
    let wanted = overlay.update(cx, |this, _| {
        let shows = this.presence.shows(&values);
        // without a main window the overlay must not keep the app alive
        shows && this.main.is_some()
    });
    let shape = Shape {
        position: values.position,
        remember: values.remember_position,
        show_lyrics: values.show_lyrics,
        always_on_top: values.always_on_top,
    };
    // a window on its way is looked at again when it has arrived
    if overlay.read(cx).opening.is_some() {
        return;
    }
    let open = overlay.read(cx).window.map(|(_, shape)| shape);
    match open {
        Some(current) if wanted && current == shape => {}
        Some(_) => {
            close(cx);
            if wanted {
                open_window(shape, &overlay, cx);
            }
        }
        // nothing to show without a track
        None if wanted && has_track(cx) => open_window(shape, &overlay, cx),
        None => {}
    }
}

fn open_window(shape: Shape, overlay: &Entity<Overlay>, cx: &mut App) {
    let main = overlay.read(cx).main;
    // on the display of the main window
    let display = main
        .and_then(|main| {
            main.update(cx, |_, window, cx| window.display(cx))
                .ok()
                .flatten()
        })
        .or_else(|| cx.primary_display());
    let Some(display) = display else { return };
    let size = presence::window_size(shape.show_lyrics);
    let remembered = shape
        .remember
        .then(|| storage::load::<Remembered>(POSITION_KEY))
        .flatten()
        .map(|at| point(px(at.x), px(at.y)));
    let origin = presence::origin(shape.position, remembered, display.visible_bounds(), size);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size))),
        titlebar: None,
        focus: false,
        show: true,
        kind: if shape.always_on_top {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("resonance-overlay".into()),
        ..Default::default()
    };
    let remember = shape.remember;
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| OverlayPlayer::new(window, cx));
        if remember {
            view.update(cx, |_, cx| follow_position(origin, window, cx));
        }
        view
    });
    let store = overlay.clone();
    let opening = cx.spawn(async move |cx| {
        let window = opened.await;
        cx.update(|cx| {
            let failed = window.is_err();
            if let Ok(window) = &window {
                crate::features::shortcuts::ignore_window(window.window_id(), cx);
            }
            store.update(cx, |this, _| {
                this.opening = None;
                match window {
                    Ok(window) => this.window = Some((window, shape)),
                    Err(error) => log::warn!("overlay window: {error}"),
                }
            });
            if !failed {
                cx.defer(sync);
            }
        });
    });
    overlay.update(cx, |this, _| this.opening = Some(opening));
}

/// Keeps where the overlay was dragged to.
fn follow_position(opened_at: Point<Pixels>, window: &mut Window, cx: &mut Context<OverlayPlayer>) {
    let mut last = opened_at;
    cx.observe_window_bounds(window, move |_, window, _| {
        let at = window.bounds().origin;
        if at != last {
            last = at;
            let at = Remembered {
                x: f32::from(at.x),
                y: f32::from(at.y),
            };
            storage::save(POSITION_KEY, &at);
        }
    })
    .detach();
}

impl Overlay {
    fn main_activation(&mut self, active: bool, cx: &mut Context<Self>) {
        self.main_active = active;
        if active {
            self.blur = None;
            cx.defer(|cx| change(cx, |presence, _| presence.main_window_focused()));
            return;
        }
        self.blur = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BLUR_DELAY).await;
            let Ok(false) = this.read_with(cx, |this, _| this.main_active) else {
                return;
            };
            cx.update(|cx| {
                change(cx, |presence, cx| {
                    let values = OverlaySettings::global(cx).read(cx).values();
                    presence.left_main_window(values, has_track(cx));
                });
            });
        }));
    }
}

pub fn init(cx: &mut App) {
    let entity = cx.new(|_| Overlay::default());
    cx.set_global(GlobalOverlay(entity.clone()));
    let settings = OverlaySettings::global(cx);
    let player = Player::global(cx);

    let subscriptions = vec![
        cx.observe(&settings, |_, cx| cx.defer(sync)),
        // a track that arrives while the overlay is wanted opens it
        cx.observe(&player, |player, cx| {
            let track = player.read(cx).current_track().is_some();
            let waiting = overlay(cx).is_some_and(|overlay| overlay.read(cx).window.is_none());
            if track && waiting {
                cx.defer(sync);
            }
        }),
        // the main window is the one that holds the app's frame
        cx.observe_new::<AppFrame>(|_, window, cx| {
            let Some(window) = window else { return };
            let Some(state) = overlay(cx) else { return };
            let handle = window.window_handle();
            state.update(cx, |this, _| {
                this.main = Some(handle);
                this.main_active = true;
            });
            cx.observe_window_activation(window, |_, window, cx| {
                let active = window.is_window_active();
                if let Some(overlay) = overlay(cx) {
                    overlay.update(cx, |this, cx| this.main_activation(active, cx));
                }
            })
            .detach();
        }),
        cx.on_window_closed(|cx, closed| {
            let Some(overlay) = overlay(cx) else { return };
            let (main, own) = {
                let this = overlay.read(cx);
                let own = this.window.map(|(window, _)| window.window_id());
                (this.main.map(|main| main.window_id()), own)
            };
            if own == Some(closed) {
                // closed from outside (Cmd+W): stays away until asked for again
                overlay.update(cx, |this, _| {
                    this.window = None;
                    this.presence = Presence::default();
                });
            } else if main == Some(closed) {
                overlay.update(cx, |this, _| this.main = None);
                close(cx);
            }
        }),
        // GPUI has no system-wide shortcuts: the toggle works while a Resonance window has the keys
        cx.observe_keystrokes(|event, _, cx| {
            if Shortcuts::global(cx).read(cx).is_recording() {
                return;
            }
            let shortcut = &OverlaySettings::global(cx).read(cx).values().shortcut;
            if matches_shortcut(&event.keystroke, shortcut) {
                toggle(cx);
            }
        }),
    ];
    entity.update(cx, |this, _| this._subscriptions = subscriptions);
}
