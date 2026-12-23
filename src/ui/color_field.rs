//! Port of `ColorField.tsx`: a hue by saturation field with a knob.

use std::rc::Rc;

use gpui::{
    App, BoxShadow, ElementId, Hsla, IntoElement, KeyDownEvent, RenderOnce, SharedString, Window,
    div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgb,
};

use super::{Drag, control_focus, drag_surface, focus_ring, ratio, use_drag};
use crate::theme::{self, ActiveTheme};

const KNOB: f32 = 18.;
const HEIGHT: f32 = 116.;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hsv {
    h: f32,
    s: f32,
    v: f32,
}

fn hsv_to_rgb(hsv: Hsv) -> u32 {
    let hue = hsv.h.rem_euclid(360.);
    let channel = |n: f32| {
        let k = (n + hue / 60.) % 6.;
        let value = hsv.v - hsv.v * hsv.s * k.min(4. - k).clamp(0., 1.);
        (value * 255.).round().clamp(0., 255.) as u32
    };
    channel(5.) << 16 | channel(3.) << 8 | channel(1.)
}

fn rgb_to_hsv(value: u32) -> Hsv {
    let part = |shift: u32| ((value >> shift) & 255) as f32 / 255.;
    let (r, g, b) = (part(16), part(8), part(0));
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let mut h = 0.;
    if delta > 0. {
        h = if max == r {
            ((g - b) / delta) % 6.
        } else if max == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        h = (h * 60. + 360.) % 360.;
    }
    Hsv {
        h,
        s: if max == 0. { 0. } else { delta / max },
        v: max,
    }
}

fn parse_hex(hex: &str) -> u32 {
    hex.strip_prefix('#')
        .filter(|digits| digits.len() == 6)
        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
        .unwrap_or(0)
}

type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
type CommitHandler = Rc<dyn Fn(Hsv, &mut Window, &mut App)>;

/// A color picker field; values are `#RRGGBB`.
#[derive(IntoElement)]
pub struct ColorField {
    id: ElementId,
    value: SharedString,
    on_change: Option<ChangeHandler>,
}

impl ColorField {
    /// A field showing `#rrggbb`.
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            on_change: None,
        }
    }

    /// Receives the picked color as `#RRGGBB`.
    pub fn on_change(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ColorField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drag: gpui::Entity<Drag> = use_drag(&self.id, window, cx);
        let focus = control_focus(&self.id, window, cx);
        let value = parse_hex(&self.value);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| rgb_to_hsv(value));
        // the hue survives greys and rounding: it only moves when the value really differs
        if hsv_to_rgb(*state.read(cx)) != value {
            state.update(cx, |hsv, _| *hsv = rgb_to_hsv(value));
        }
        let hsv = *state.read(cx);
        let ring = cx.colors().text_primary.opacity(0.5);

        let commit: CommitHandler = {
            let (state, on_change) = (state.clone(), self.on_change.clone());
            Rc::new(move |next, window, cx| {
                state.update(cx, |hsv, cx| {
                    *hsv = next;
                    cx.notify();
                });
                if let Some(on_change) = &on_change {
                    on_change(format!("#{:06X}", hsv_to_rgb(next)).into(), window, cx);
                }
            })
        };

        let hues = [
            0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
        ];
        let corner = px(10.);
        let segments = (0..6).map(|ix| {
            div()
                .flex_1()
                .h_full()
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(rgb(hues[ix]), 0.),
                    linear_color_stop(rgb(hues[ix + 1]), 1.),
                ))
                .when(ix == 0, |this| this.rounded_l(corner))
                .when(ix == 5, |this| this.rounded_r(corner))
        });

        let knob_color: Hsla = rgb(hsv_to_rgb(hsv)).into();
        let knob = div()
            .absolute()
            .left(relative(hsv.h / 360.))
            .top(relative(1. - hsv.s))
            .child(
                div()
                    .relative()
                    .ml(px(-KNOB / 2. - 3.))
                    .mt(px(-KNOB / 2. - 3.))
                    .size(px(KNOB + 6.))
                    .rounded_full()
                    .bg(theme::white(1.))
                    .shadow(vec![BoxShadow {
                        color: theme::black(0.45),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(6.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .child(
                        div()
                            .absolute()
                            .top(px(3.))
                            .left(px(3.))
                            .size(px(KNOB))
                            .rounded_full()
                            .bg(knob_color),
                    )
                    .children(focus_ring(&focus, window, px((KNOB + 6.) / 2.), ring)),
            );

        let pick = {
            let commit = commit.clone();
            Rc::new(
                move |position: gpui::Point<gpui::Pixels>,
                      bounds: gpui::Bounds<gpui::Pixels>,
                      window: &mut Window,
                      cx: &mut App| {
                    let next = Hsv {
                        h: ratio(position.x, bounds.left(), bounds.size.width) * 360.,
                        s: 1. - ratio(position.y, bounds.top(), bounds.size.height),
                        v: 1.,
                    };
                    commit(next, window, cx);
                },
            )
        };

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .cursor_crosshair()
            .track_focus(&focus)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let shift = event.keystroke.modifiers.shift;
                let h_step = if shift { 20. } else { 6. };
                let s_step = if shift { 0.1 } else { 0.02 };
                let Hsv { h, s, .. } = hsv;
                let (h, s) = match event.keystroke.key.as_str() {
                    "left" => ((h + 360. - h_step) % 360., s),
                    "right" => ((h + h_step) % 360., s),
                    "up" => (h, (s + s_step).min(1.)),
                    "down" => (h, (s - s_step).max(0.)),
                    _ => return,
                };
                cx.stop_propagation();
                commit(Hsv { h, s, v: 1. }, window, cx);
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .children(segments),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(corner)
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::white(0.), 0.),
                        linear_color_stop(theme::white(1.), 1.),
                    )),
            )
            .child(knob)
            .child(drag_surface(&drag, pick, Rc::new(|_, _| {})))
    }
}

#[cfg(test)]
mod tests {
    use super::{hsv_to_rgb, parse_hex, rgb_to_hsv};

    #[test]
    fn hex_round_trips() {
        for hex in ["#C4E8A8", "#FF0000", "#000000", "#FFFFFF", "#123456"] {
            let value = parse_hex(hex);
            assert_eq!(hsv_to_rgb(rgb_to_hsv(value)), value);
        }
        assert_eq!(parse_hex("red"), 0);
    }
}
