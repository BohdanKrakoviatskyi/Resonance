//! Port of `electron/window-state.ts`: the window's size and place, kept when the setting is on.

use gpui::{App, Bounds, Pixels, Size, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

use crate::storage;

const KEY: &str = "resonance_window_state_v1";
/// Less than this much of the window on a screen does not count.
const MIN_VISIBLE: f32 = 64.;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Rect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl From<Bounds<Pixels>> for Rect {
    fn from(bounds: Bounds<Pixels>) -> Self {
        Self {
            x: f32::from(bounds.origin.x).round(),
            y: f32::from(bounds.origin.y).round(),
            width: f32::from(bounds.size.width).round(),
            height: f32::from(bounds.size.height).round(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    remember: bool,
    bounds: Option<Rect>,
    maximized: bool,
}

fn saved() -> Saved {
    storage::load(KEY).unwrap_or_default()
}

fn overlap(a: Rect, b: Rect) -> f32 {
    let width = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let height = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    if width < MIN_VISIBLE || height < MIN_VISIBLE {
        return 0.;
    }
    width * height
}

/// The saved place, moved and shrunk into the screen that shows most of it.
fn restorable(state: Saved, screens: &[Rect], minimum: (f32, f32)) -> Option<Rect> {
    let saved = state
        .bounds
        .filter(|b| state.remember && b.width > 0. && b.height > 0.)?;
    let screen = screens
        .iter()
        .copied()
        .filter(|screen| overlap(saved, *screen) > 0.)
        .max_by(|a, b| overlap(saved, *a).total_cmp(&overlap(saved, *b)))?;
    let width = saved.width.max(minimum.0).min(screen.width);
    let height = saved.height.max(minimum.1).min(screen.height);
    Some(Rect {
        x: saved.x.max(screen.x).min(screen.x + screen.width - width),
        y: saved.y.max(screen.y).min(screen.y + screen.height - height),
        width,
        height,
    })
}

pub fn remembers() -> bool {
    saved().remember
}

/// Turning it on keeps the present place, turning it off forgets it.
pub fn set_remember(remember: bool, window: &Window) {
    storage::save(
        KEY,
        &Saved {
            remember,
            ..Saved::default()
        },
    );
    track(window);
}

/// Called whenever the window moves or changes its size.
pub fn track(window: &Window) {
    if !remembers() {
        return;
    }
    let bounds = window.window_bounds();
    storage::save(
        KEY,
        &Saved {
            remember: true,
            bounds: Some(bounds.get_bounds().into()),
            maximized: matches!(bounds, WindowBounds::Maximized(_)),
        },
    );
}

/// Where the window opens.
pub fn initial(default: Size<Pixels>, minimum: (f32, f32), cx: &App) -> WindowBounds {
    let state = saved();
    let screens: Vec<Rect> = cx.displays().iter().map(|d| d.bounds().into()).collect();
    let Some(rect) = restorable(state, &screens, minimum) else {
        return WindowBounds::Windowed(Bounds::centered(None, default, cx));
    };
    let bounds = Bounds::new(
        point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    );
    if state.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn restores_into_the_nearest_screen() {
        let screens = [rect(0., 0., 1440., 900.), rect(1440., 0., 1920., 1080.)];
        let at = |bounds, remember| {
            let state = Saved { remember, bounds: Some(bounds), maximized: false };
            restorable(state, &screens, (1100., 705.))
        };
        let inside = rect(100., 50., 1200., 780.);
        assert_eq!(at(inside, true), Some(inside));
        assert_eq!(at(inside, false), None);
        // mostly on the second screen, over its right edge
        assert_eq!(at(rect(2500., 100., 1200., 800.), true), Some(rect(2160., 100., 1200., 800.)));
        // too small, and on a screen that is gone
        assert_eq!(at(rect(0., 0., 300., 300.), true), Some(rect(0., 0., 1100., 705.)));
        assert_eq!(at(rect(9000., 0., 1200., 800.), true), None);
    }
}
