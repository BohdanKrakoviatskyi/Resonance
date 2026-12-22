//! When the overlay is on screen and where (the rules of `electron/overlay.ts`).

use gpui::{Bounds, Pixels, Point, Size, point, px, size};

use crate::state::overlay_settings_store::{OverlayPosition, OverlayValues};

/// The window: the 48px card with 4px around it.
pub const WIDTH: f32 = 320.;
pub const HEIGHT: f32 = 56.;
/// How far the lyrics tray shows below the card.
pub const LYRICS_TRAY_HEIGHT: f32 = 30.;
const MARGIN: f32 = 20.;

/// Why the overlay is out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presence {
    /// Asked for with the toggle shortcut.
    manual: bool,
    /// Brought up by minimizing or leaving the main window; goes when that window is back.
    auto: bool,
}

impl Presence {
    pub fn toggle(&mut self, values: &OverlayValues, has_track: bool) {
        if self.shows(values) {
            *self = Self::default();
        } else if values.enabled && has_track {
            *self = Self {
                manual: true,
                auto: false,
            };
        }
    }

    pub fn minimized(&mut self, values: &OverlayValues, has_track: bool) {
        if values.enabled && values.auto_show_on_minimize && has_track && !self.manual {
            self.auto = true;
        }
    }

    pub fn left_main_window(&mut self, values: &OverlayValues, has_track: bool) {
        if values.enabled && values.auto_show_on_blur && has_track && !self.manual {
            self.auto = true;
        }
    }

    pub fn main_window_focused(&mut self) {
        self.auto = false;
    }

    /// Whether the window should exist; a disabled overlay forgets why it was out.
    pub fn shows(&mut self, values: &OverlayValues) -> bool {
        if !values.enabled {
            *self = Self::default();
        }
        self.manual || self.auto
    }
}

/// The window's size; fixed while it is open, so the card never moves when lyrics come.
pub fn window_size(show_lyrics: bool) -> Size<Pixels> {
    let tray = if show_lyrics { LYRICS_TRAY_HEIGHT } else { 0. };
    size(px(WIDTH), px(HEIGHT + tray))
}

/// The top left corner inside `area`, the display without its bars.
pub fn origin(
    position: OverlayPosition,
    remembered: Option<Point<Pixels>>,
    area: Bounds<Pixels>,
    window: Size<Pixels>,
) -> Point<Pixels> {
    if let Some(at) = remembered {
        let x = at.x.min(area.origin.x + area.size.width - window.width);
        let y = at.y.min(area.origin.y + area.size.height - window.height);
        return point(x.max(area.origin.x), y.max(area.origin.y));
    }
    let x = match position {
        OverlayPosition::TopLeft => area.origin.x + px(MARGIN),
        OverlayPosition::TopCenter => area.origin.x + (area.size.width - window.width) / 2.,
        OverlayPosition::TopRight => area.origin.x + area.size.width - window.width - px(MARGIN),
    };
    point(x, area.origin.y + px(MARGIN))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> OverlayValues {
        OverlayValues {
            enabled: true,
            position: OverlayPosition::TopCenter,
            shortcut: "Alt+Shift+O".into(),
            auto_show_on_minimize: true,
            always_on_top: true,
            auto_show_on_blur: false,
            remember_position: false,
            show_lyrics: true,
            open_main_on_double_click: true,
            mascot: false,
            mascot_unlocked: false,
        }
    }

    #[test]
    fn never_shows_while_disabled() {
        let mut off = values();
        off.enabled = false;
        let mut presence = Presence::default();
        presence.toggle(&off, true);
        presence.minimized(&off, true);
        assert!(!presence.shows(&off));

        presence.toggle(&values(), true);
        assert!(presence.shows(&values()));
        assert!(!presence.shows(&off));
        assert!(
            !presence.shows(&values()),
            "switching it on again does not bring it back"
        );
    }

    #[test]
    fn auto_shown_leaves_with_focus_and_toggled_stays() {
        let mut presence = Presence::default();
        presence.minimized(&values(), false);
        assert!(!presence.shows(&values()));
        presence.minimized(&values(), true);
        assert!(presence.shows(&values()));
        presence.main_window_focused();
        assert!(!presence.shows(&values()));

        presence.toggle(&values(), true);
        presence.main_window_focused();
        assert!(presence.shows(&values()));
        presence.toggle(&values(), true);
        assert!(!presence.shows(&values()));
    }

    #[test]
    fn blur_counts_only_when_asked_for() {
        let mut presence = Presence::default();
        presence.left_main_window(&values(), true);
        assert!(!presence.shows(&values()));
    }

    #[test]
    fn sits_at_the_chosen_corner() {
        let area = Bounds::new(point(px(0.), px(25.)), size(px(1440.), px(875.)));
        let window = window_size(false);
        let at = |position| origin(position, None, area, window);
        assert_eq!(at(OverlayPosition::TopLeft), point(px(20.), px(45.)));
        assert_eq!(at(OverlayPosition::TopCenter), point(px(560.), px(45.)));
        assert_eq!(at(OverlayPosition::TopRight), point(px(1100.), px(45.)));
        let dragged = Some(point(px(5000.), px(-10.)));
        assert_eq!(
            origin(OverlayPosition::TopLeft, dragged, area, window),
            point(px(1120.), px(25.))
        );
    }
}
