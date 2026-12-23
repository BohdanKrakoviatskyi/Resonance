//! Port of `Slider.tsx`, and the drag tracking shared with the color field.

use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, Entity, FontWeight, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Refineable, RenderOnce,
    SharedString, StyleRefinement, Window, canvas, div, prelude::*, px, relative,
};

use super::{control_focus, focus_ring};
use crate::theme::{self, ActiveTheme, radius};

/// A pointer drag over one surface that goes on outside of it.
#[derive(Default)]
pub(crate) struct Drag {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) dragging: bool,
}

/// The drag state kept for the control with this id.
pub(crate) fn use_drag(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Drag> {
    let key = ElementId::NamedChild(std::sync::Arc::new(id.clone()), "drag".into());
    window.use_keyed_state(key, cx, |_, _| Drag::default())
}

type MoveHandler = Rc<dyn Fn(Point<Pixels>, Bounds<Pixels>, &mut Window, &mut App)>;
type EndHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Child that fills the surface: a press on it reports positions until the button is released,
/// wherever the pointer goes.
pub(crate) fn drag_surface(
    drag: &Entity<Drag>,
    on_move: MoveHandler,
    on_end: EndHandler,
) -> impl IntoElement {
    let drag = drag.clone();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            drag.update(cx, |drag, _| drag.bounds = bounds);
            {
                let (drag, on_move) = (drag.clone(), on_move.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                        drag.update(cx, |drag, cx| {
                            drag.dragging = true;
                            cx.notify();
                        });
                        on_move(event.position, bounds, window, cx);
                    }
                });
            }
            {
                let (drag, on_move, on_end) = (drag.clone(), on_move.clone(), on_end.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() || !drag.read(cx).dragging {
                        return;
                    }
                    if event.pressed_button == Some(MouseButton::Left) {
                        on_move(event.position, bounds, window, cx);
                    } else {
                        end_drag(&drag, &on_end, window, cx);
                    }
                });
            }
            let (drag, on_end) = (drag.clone(), on_end.clone());
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase.bubble() && drag.read(cx).dragging {
                    end_drag(&drag, &on_end, window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn end_drag(drag: &Entity<Drag>, on_end: &EndHandler, window: &mut Window, cx: &mut App) {
    drag.update(cx, |drag, cx| {
        drag.dragging = false;
        cx.notify();
    });
    on_end(window, cx);
}

/// Where `x` falls along a span, from 0 to 1.
pub(crate) fn ratio(x: Pixels, start: Pixels, length: Pixels) -> f32 {
    if length <= px(0.) {
        return 0.;
    }
    ((x - start) / length).clamp(0., 1.)
}

/// `value` snapped to a step of the range, with the step's number of decimals.
pub(crate) fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let step = if step > 0. { step } else { 1. };
    let stepped = f64::from(((value - min) / step).round()) * f64::from(step) + f64::from(min);
    let decimals = step
        .to_string()
        .split_once('.')
        .map_or(0, |(_, rest)| rest.len() as i32);
    let scale = 10f64.powi(decimals);
    (((stepped * scale).round() / scale) as f32).clamp(min, max.max(min))
}

/// The value a key press moves to, if the key is one the slider handles.
pub(crate) fn key_step(key: &str, value: f32, min: f32, max: f32, step: f32) -> Option<f32> {
    let next = match key {
        "right" | "up" => value + step,
        "left" | "down" => value - step,
        "home" => min,
        "end" => max,
        _ => return None,
    };
    Some(snap(next, min, max, step))
}

type ValueHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

struct SliderState {
    value: Option<f32>,
}

/// A horizontal slider with an optional label and value text. `Styled` sets its width.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    unit: SharedString,
    format: Option<Rc<dyn Fn(f32) -> SharedString>>,
    label: Option<SharedString>,
    show_value: bool,
    disabled: bool,
    style: StyleRefinement,
    on_change: Option<ValueHandler>,
    on_release: Option<ValueHandler>,
}

impl Slider {
    /// A 0..100 slider in steps of 1.
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value,
            min: 0.,
            max: 100.,
            step: 1.,
            unit: "".into(),
            format: None,
            label: None,
            show_value: true,
            disabled: false,
            style: StyleRefinement::default(),
            on_change: None,
            on_release: None,
        }
    }

    /// Lowest value.
    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    /// Highest value.
    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    /// Granularity.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// Appended to the shown value.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    /// Replaces the shown value text.
    pub fn format_value(mut self, format: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// Text before the track.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Whether the value is printed after the track.
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    /// Dims the slider and ignores input.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs for every value picked while dragging, clicking or pressing keys.
    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Runs once with the final value when a drag ends or a key is pressed.
    pub fn on_release(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_release = Some(Rc::new(handler));
        self
    }
}

impl Styled for Slider {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drag = use_drag(&self.id, window, cx);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| SliderState { value: None });
        let focus = control_focus(&self.id, window, cx);
        let dragging = drag.read(cx).dragging;
        let value = state
            .read(cx)
            .value
            .filter(|_| dragging)
            .unwrap_or(self.value)
            .clamp(self.min, self.max.max(self.min));
        let range = if self.max - self.min == 0. {
            1.
        } else {
            self.max - self.min
        };
        let fraction = ((value - self.min) / range).clamp(0., 1.);
        let dark = cx.theme().is_dark;
        let colors = cx.colors();
        let (min, max, step, disabled) = (self.min, self.max, self.step, self.disabled);
        let group: SharedString = "slider".into();
        let active_track = if dark {
            theme::white(0.24)
        } else {
            theme::black(0.2)
        };

        let pick: MoveHandler = {
            let (state, on_change) = (state.clone(), self.on_change.clone());
            Rc::new(move |position, bounds, window, cx| {
                let at = ratio(position.x, bounds.left(), bounds.size.width);
                let next = snap(min + at * (max - min), min, max, step);
                state.update(cx, |state, cx| {
                    state.value = Some(next);
                    cx.notify();
                });
                if let Some(on_change) = &on_change {
                    on_change(next, window, cx);
                }
            })
        };
        let release: EndHandler = {
            let (state, on_release) = (state.clone(), self.on_release.clone());
            Rc::new(move |window, cx| {
                let last = state.update(cx, |state, _| state.value.take());
                if let (Some(on_release), Some(last)) = (&on_release, last) {
                    on_release(last, window, cx);
                }
            })
        };

        let slot = if dragging && !disabled {
            active_track
        } else {
            colors.fill_strong
        };
        // a fader: a thin slot, lit up to the cap that rides on it
        let bar = div()
            .relative()
            .w_full()
            .h(px(18.))
            .child(
                div()
                    .absolute()
                    .top(px(7.))
                    .left_0()
                    .right_0()
                    .h(px(4.))
                    .rounded(radius::XS)
                    .bg(slot)
                    .when(!disabled, |bar| {
                        bar.group_hover(group.clone(), move |s| s.bg(active_track))
                    }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(7.))
                    .left_0()
                    .h(px(4.))
                    .rounded(radius::XS)
                    .bg(colors.accent_brand_text)
                    .w(relative(fraction)),
            )
            .child(
                div().absolute().top_0().left(relative(fraction)).child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(-5. - 10. * (fraction - 0.5)))
                        .w(px(10.))
                        .h(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(radius::XS)
                        .bg(theme::key_face(dark))
                        .shadow(theme::key_shadow(dark))
                        .child(
                            div()
                                .w(px(2.))
                                .h(px(12.))
                                .bg(colors.text_primary.opacity(0.75)),
                        ),
                ),
            );

        let (on_change, on_release) = (self.on_change.clone(), self.on_release.clone());
        let track = div()
            .id("slider-track")
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .h_full()
            .child(bar)
            .when(!disabled, |track| {
                track
                    .track_focus(&focus)
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.modifiers.modified() {
                            return;
                        }
                        let key = event.keystroke.key.as_str();
                        let Some(next) = key_step(key, value, min, max, step) else {
                            return;
                        };
                        cx.stop_propagation();
                        for handler in [&on_change, &on_release].into_iter().flatten() {
                            handler(next, window, cx);
                        }
                    })
                    .child(drag_surface(&drag, pick, release))
            })
            .children(focus_ring(
                &focus,
                window,
                px(6.),
                colors.text_primary.opacity(0.5),
            ));

        let text: SharedString = match &self.format {
            Some(format) => format(value),
            None => format!("{value}{}", self.unit).into(),
        };

        let mut row = div()
            .id(self.id)
            .group(group)
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(28.))
            .map(|row| {
                if disabled {
                    row.opacity(0.4)
                } else {
                    row.cursor_pointer()
                }
            });
        row.style().refine(&self.style);
        row.children(self.label.map(|label| {
            div()
                .text_size(theme::text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_secondary)
                .child(label)
        }))
        .child(track)
        .when(self.show_value, |row| {
            row.child(
                div()
                    .w(px(42.))
                    .flex_shrink_0()
                    .text_right()
                    .text_size(theme::text::CAPTION)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_tertiary)
                    .child(text),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{key_step, ratio, snap};
    use gpui::px;

    #[test]
    fn pointer_maps_to_steps() {
        assert_eq!(ratio(px(150.), px(100.), px(200.)), 0.25);
        assert_eq!(ratio(px(0.), px(100.), px(200.)), 0.);
        assert_eq!(ratio(px(900.), px(100.), px(200.)), 1.);
        assert_eq!(snap(0.2749, 0., 1., 0.05), 0.25);
        assert_eq!(snap(0.3, 0., 1., 0.1), 0.3);
        assert_eq!(snap(-12.4, -12., 12., 1.), -12.);
    }

    #[test]
    fn keys_step_and_clamp() {
        assert_eq!(key_step("right", 99., 0., 100., 5.), Some(100.));
        assert_eq!(key_step("home", 40., 10., 100., 1.), Some(10.));
        assert_eq!(key_step("a", 40., 10., 100., 1.), None);
    }
}
