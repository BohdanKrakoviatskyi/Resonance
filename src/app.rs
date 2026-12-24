//! Port of `electron/main.ts` (the window) and `src/app/App.tsx` (startup and the root view).

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, KeyBinding, ParentElement as _, Render,
    Styled as _, Subscription, TaskExt as _, TitlebarOptions, Window, WindowBackgroundAppearance,
    WindowOptions, actions, div, px, size,
};

use crate::{
    features,
    assets::{self, Assets, ImageHttpClient},
    router::Router,
    shell::AppFrame,
    state, storage,
    theme::{ActiveTheme as _, Theme, font, radius},
    window_state,
};

const DEFAULT_WINDOW: (f32, f32) = (1200., 780.);
const MIN_WINDOW: (f32, f32) = (1100., 705.);

actions!(resonance_app, [Quit]);

/// macOS apps outlive their windows: closing the window leaves the app in the Dock with the audio
/// playing, and its icon opens the window again. Elsewhere closing the last window quits.
fn keeps_running_without_windows(os: &str) -> bool {
    os == "macos"
}

/// Cmd+Q quits the app through `on_app_quit`, as the Quit menu item of a Mac app would.
fn bind_quit(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

/// The Dock icon was clicked, or the app was opened again: the window comes back.
fn show_main_window(cx: &mut App) {
    let main = cx
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<Root>());
    cx.activate(true);
    match main {
        Some(main) => {
            let activated = main.update(cx, |_, window, _| {
                window.activate_window();
                window.refresh();
            });
            if let Err(error) = activated {
                log::debug!("window: {error}");
            }
        }
        None => open_main_window(cx),
    }
}

pub fn run() -> anyhow::Result<()> {
    let http = ImageHttpClient::new()?;
    let application = gpui_platform::application()
        .with_assets(Assets)
        .with_http_client(http);
    application.on_reopen(show_main_window);
    application.run(|cx: &mut App| {
        if let Err(error) = assets::load_fonts(cx) {
            log::error!("fonts: {error}");
        }
        let theme = Theme::resolve(state::stored_theme_mode(), cx.window_appearance());
        cx.set_global(theme);
        Router::init(cx);
        state::init(cx);
        crate::ui::init_text_input(cx);
        crate::ui::init_toasts(cx);
        crate::player::Player::init(cx);
        crate::bridge::init(cx);
        features::shortcuts::init(cx);
        features::overlay::init(cx);
        features::discord::init(cx);
        cx.on_app_quit(|_| async { storage::flush() }).detach();
        bind_quit(cx);
        cx.on_window_closed(|cx, _| {
            if !keeps_running_without_windows(std::env::consts::OS) && cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        open_main_window(cx);
        cx.activate(true);
    });
    Ok(())
}

fn open_main_window(cx: &mut App) {
    let default = size(px(DEFAULT_WINDOW.0), px(DEFAULT_WINDOW.1));
    let options = WindowOptions {
        window_bounds: Some(window_state::initial(default, MIN_WINDOW, cx)),
        window_min_size: Some(size(px(MIN_WINDOW.0), px(MIN_WINDOW.1))),
        window_background: WindowBackgroundAppearance::Transparent,
        titlebar: Some(TitlebarOptions {
            title: Some("Resonance".into()),
            appears_transparent: true,
            // the shell draws its own window controls; keep the native ones out of sight
            traffic_light_position: Some(gpui::point(px(-100.), px(-100.))),
        }),
        // Wayland groups a window with its .desktop entry by app id.
        #[cfg(target_os = "linux")]
        app_id: Some("resonance".into()),
        // X11 window managers read the icon from _NET_WM_ICON; Wayland uses the .desktop icon.
        #[cfg(target_os = "linux")]
        icon: window_icon(),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| cx.new(|cx| Root::new(window, cx)))
        .detach_and_log_err(cx);
}

/// 256px is the largest size X11 window managers request for a taskbar icon.
#[cfg(target_os = "linux")]
fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    let icon = image::load_from_memory(include_bytes!("../scripts/app-icon.png")).ok()?;
    let resized = image::imageops::resize(
        &icon.to_rgba8(),
        256,
        256,
        image::imageops::FilterType::Lanczos3,
    );
    Some(std::sync::Arc::new(resized))
}

struct Root {
    frame: Entity<AppFrame>,
    _appearance: Subscription,
    _bounds: Subscription,
}

impl Root {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            state::apply_theme(window.appearance(), cx);
        });
        Self {
            frame: cx.new(|cx| AppFrame::new(window, cx)),
            _appearance: appearance,
            _bounds: cx.observe_window_bounds(window, |_, window, _| window_state::track(window)),
        }
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let edge_to_edge = window.is_maximized() || window.is_fullscreen();
        let frame = div()
            .size_full()
            .overflow_hidden()
            .bg(cx.colors().bg_canvas)
            .child(self.frame.clone());
        div()
            .size_full()
            .font_family(font::SANS)
            .text_color(cx.colors().text_primary)
            .child(if edge_to_edge { frame } else { frame.rounded(radius::ITEM) })
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::{Quit, bind_quit, keeps_running_without_windows};
    use crate::state::shortcut_matching::matches_shortcut;

    #[test]
    fn only_macos_keeps_running_without_windows() {
        assert!(keeps_running_without_windows("macos"));
        assert!(!keeps_running_without_windows("linux"));
        assert!(!keeps_running_without_windows("windows"));
    }

    #[gpui::test]
    fn cmd_q_quits(cx: &mut TestAppContext) {
        cx.update(bind_quit);
        let keymap = cx.update(|cx| cx.key_bindings());
        let bound = keymap.borrow().bindings_for_action(&Quit).any(|binding| {
            binding
                .keystrokes()
                .iter()
                .any(|keystroke| matches_shortcut(keystroke.inner(), "Command+Q"))
        });
        assert!(bound, "Cmd+Q is not bound to Quit");
    }
}
