//! Port of `electron/main.ts` (the window) and `src/app/App.tsx` (startup and the root view).

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, TaskExt as _, TitlebarOptions, Window, WindowBackgroundAppearance, WindowOptions,
    div, px, size,
};

use crate::{
    assets::{self, Assets, ImageHttpClient},
    features,
    router::Router,
    shell::AppFrame,
    state, storage,
    theme::{ActiveTheme as _, Theme, font, radius},
    window_state,
};

/// What this copy calls itself, so that it is not taken for the original player.
pub const NAME: &str = "Liner Notes";

const DEFAULT_WINDOW: (f32, f32) = (1200., 780.);
const MIN_WINDOW: (f32, f32) = (1100., 705.);

pub fn run() -> anyhow::Result<()> {
    let http = ImageHttpClient::new()?;
    gpui_platform::application()
        .with_assets(Assets)
        .with_http_client(http)
        .run(|cx: &mut App| {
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
            state::press::init(cx);
            crate::bridge::init(cx);
            features::shortcuts::init(cx);
            features::overlay::init(cx);
            features::discord::init(cx);
            cx.on_app_quit(|_| async { storage::flush() }).detach();
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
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
            title: Some(NAME.into()),
            appears_transparent: true,
            // the shell draws its own window controls; keep the native ones out of sight
            traffic_light_position: Some(gpui::point(px(-100.), px(-100.))),
        }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| cx.new(|cx| Root::new(window, cx)))
        .detach_and_log_err(cx);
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
            .child(if edge_to_edge {
                frame
            } else {
                frame.rounded(radius::ITEM)
            })
    }
}
