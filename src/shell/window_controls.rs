//! `WindowControls.tsx`, `WindowControlsNotch.tsx`, `WindowControlIcons.tsx`.

use gpui::{
    AnyElement, App, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder,
    Pixels, Point, StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
    prelude::FluentBuilder as _, px, rgb,
};

use crate::{
    features::overlay,
    theme::{self, ActiveTheme as _, radius},
    ui::{Notch, NotchAlign, NotchTone, stroke_glyph},
};

/// Which of the three glyphs.
#[derive(Clone, Copy)]
enum Glyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

type Map<'a> = &'a dyn Fn(f32, f32) -> Point<Pixels>;

/// A rounded rectangle in the 14px viewbox (drawn unscaled).
fn rounded_rect(path: &mut PathBuilder, at: Map, x: f32, y: f32, side: f32, r: f32) {
    let radii = gpui::point(px(r), px(r));
    let zero = px(0.);
    path.move_to(at(x + r, y));
    path.line_to(at(x + side - r, y));
    path.arc_to(radii, zero, false, true, at(x + side, y + r));
    path.line_to(at(x + side, y + side - r));
    path.arc_to(radii, zero, false, true, at(x + side - r, y + side));
    path.line_to(at(x + r, y + side));
    path.arc_to(radii, zero, false, true, at(x, y + side - r));
    path.line_to(at(x, y + r));
    path.arc_to(radii, zero, false, true, at(x + r, y));
}

fn glyph(kind: Glyph, color: Hsla) -> impl IntoElement + use<> {
    stroke_glyph(px(14.), 14., 1.5, color, move |path, at| match kind {
        Glyph::Minimize => {
            path.move_to(at(2., 7.));
            path.line_to(at(12., 7.));
        }
        Glyph::Maximize => rounded_rect(path, at, 2., 2., 10., 2.),
        Glyph::Restore => {
            rounded_rect(path, at, 2., 4.25, 7.75, 1.75);
            path.move_to(at(4.5, 2.));
            path.line_to(at(10.25, 2.));
            let radii = gpui::point(px(1.75), px(1.75));
            path.arc_to(radii, px(0.), false, true, at(12., 3.75));
            path.line_to(at(12., 9.5));
        }
        Glyph::Close => {
            path.move_to(at(2.5, 2.5));
            path.line_to(at(11.5, 11.5));
            path.move_to(at(11.5, 2.5));
            path.line_to(at(2.5, 11.5));
        }
    })
}

/// In macOS fullscreen the system draws its own controls.
pub fn uses_native_controls(window: &Window) -> bool {
    cfg!(target_os = "macos") && window.is_fullscreen()
}

/// On Windows the system itself moves, sizes and closes the window from the areas marked for it:
/// GPUI's `zoom_window` cannot restore a window there, and only a marked button gets the snap
/// layouts. Nothing is marked in fullscreen.
pub(super) fn system_handles_controls(window: &Window) -> bool {
    cfg!(target_os = "windows") && !window.is_fullscreen()
}

/// Leaves fullscreen, else maximizes or restores.
pub(super) fn toggle_maximize(window: &mut Window) {
    if window.is_fullscreen() {
        window.toggle_fullscreen();
    } else {
        window.zoom_window();
    }
}

fn button(
    id: &'static str,
    area: WindowControlArea,
    window: &Window,
) -> gpui::Stateful<gpui::Div> {
    let system = system_handles_controls(window);
    div()
        .id(id)
        .group(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(radius::CONTROL)
        .occlude()
        .map(|button| {
            if system {
                // the system must see the press
                return button.window_control_area(area);
            }
            // a press on a button never starts a window drag
            button.on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
        })
}

/// The bare minimize, maximize and close buttons. `glass` is the dark-scope look.
pub fn window_control_buttons(glass: bool, window: &Window, cx: &App) -> Vec<AnyElement> {
    let colors = cx.colors();
    let (ink, hover_bg) = if glass {
        (theme::white(1.), theme::white(0.12))
    } else {
        (colors.text_primary, colors.fill_hover)
    };
    let fullscreen = window.is_fullscreen();
    let maximized = window.is_maximized() || fullscreen;
    // macOS fullscreen spaces and Hyprland do not minimize
    let can_minimize = !fullscreen && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none();

    let minimize = button("window-minimize", WindowControlArea::Min, window)
        .child(glyph(Glyph::Minimize, ink))
        .map(|b| {
            if can_minimize {
                b.opacity(0.7)
                    .cursor_pointer()
                    .hover(move |s| s.opacity(1.).bg(hover_bg))
                    .on_click(|_, window, cx| {
                        overlay::main_window_minimized(cx);
                        if !system_handles_controls(window) {
                            window.minimize_window();
                        }
                    })
            } else {
                b.opacity(0.25)
            }
        });
    let maximize = button("window-maximize", WindowControlArea::Max, window)
        .opacity(0.7)
        .cursor_pointer()
        .hover(move |s| s.opacity(1.).bg(hover_bg))
        .on_click(|_, window, _| {
            if !system_handles_controls(window) {
                toggle_maximize(window);
            }
        })
        .child(glyph(
            if maximized {
                Glyph::Restore
            } else {
                Glyph::Maximize
            },
            ink,
        ));
    let red: Hsla = rgb(0xe81123).into();
    let close = button("window-close", WindowControlArea::Close, window)
        .opacity(0.7)
        .cursor_pointer()
        .hover(move |s| s.opacity(1.).bg(red))
        .on_click(|_, window, _| {
            if !system_handles_controls(window) {
                window.remove_window();
            }
        })
        .child(
            div()
                .flex()
                .group_hover("window-close", |s| s.invisible())
                .child(glyph(Glyph::Close, ink)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .invisible()
                .group_hover("window-close", |s| s.visible())
                .child(glyph(Glyph::Close, theme::white(1.))),
        );
    vec![
        minimize.into_any_element(),
        maximize.into_any_element(),
        close.into_any_element(),
    ]
}

/// The 32px translucent pill (`variant="glass"`), used over the login screen.
pub fn window_controls_capsule(window: &Window, cx: &App) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .h(px(32.))
        .px(px(3.))
        .rounded(crate::theme::radius::CONTROL)
        .bg(theme::black(0.5))
        .when(!uses_native_controls(window), |capsule| {
            capsule.children(window_control_buttons(true, window, cx))
        })
}

/// The notch in the top right corner of the fullscreen player.
pub fn window_controls_notch(window: &Window, cx: &App) -> impl IntoElement + use<> {
    Notch::new(NotchAlign::End)
        .tone(NotchTone::Glass)
        .children(window_control_buttons(true, window, cx))
}
