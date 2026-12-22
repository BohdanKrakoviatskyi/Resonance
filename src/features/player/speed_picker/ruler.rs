//! `speed/TickRuler.tsx`: a ruler dragged under a fixed marker.

use std::rc::Rc;

use gpui::{
    AnimationExt as _, App, Bounds, ElementId, IntoElement, PathBuilder, Pixels, RenderOnce,
    ScrollDelta, SpringAnimation, SpringConfig, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, size,
};

use super::super::drag::{DragPhase, DragSurface};
use crate::theme::ActiveTheme;

const TICK_GAP: f32 = 8.;
const TICK_WIDTH: f32 = 3.;
const GHOST_TICKS: i32 = 24;

type Change = Rc<dyn Fn(f32, &mut Window, &mut App)>;

fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let stepped = ((value - min) / step).round() * step + min;
    ((stepped * 1000.).round() / 1000.).clamp(min, max)
}

/// A value picked by dragging or scrolling a row of ticks.
#[derive(IntoElement)]
pub(super) struct TickRuler {
    id: ElementId,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    on_change: Option<Change>,
}

impl TickRuler {
    pub(super) fn new(id: impl Into<ElementId>, value: f32, min: f32, max: f32, step: f32) -> Self {
        Self {
            id: id.into(),
            value,
            min,
            max,
            step,
            on_change: None,
        }
    }

    pub(super) fn on_change(
        mut self,
        handler: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// The pointer and value at the press that started a drag.
#[derive(Default)]
struct Origin(Option<(Pixels, f32)>);

impl RenderOnce for TickRuler {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let origin = window.use_keyed_state(self.id.clone(), cx, |_, _| Origin::default());
        let colors = cx.colors().clone();
        let (value, min, max, step) = (self.value, self.min, self.max, self.step);
        let count = ((max - min) / step).round() as i32 + 1;
        let active = ((value - min) / step).round() as i32;
        let change = self.on_change.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let commit = move |next: f32, window: &mut Window, cx: &mut App| {
            let next = snap(next, min, max, step);
            if next != value {
                change(next, window, cx);
            }
        };
        let dragging = origin.read(cx).0.is_some();
        let (bright, dim) = (colors.text_primary, colors.text_primary.opacity(0.35));

        let ticks = move |position: f32| {
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, (), window, _| {
                    let width = f32::from(bounds.size.width);
                    let middle = width / 2.;
                    for index in -GHOST_TICKS..count + GHOST_TICKS {
                        let x = middle + (index as f32 - position) * TICK_GAP - TICK_WIDTH / 2.;
                        if x < 0. || x + TICK_WIDTH > width {
                            continue;
                        }
                        let tick = Bounds::new(
                            bounds.origin + point(px(x), px(0.)),
                            size(px(TICK_WIDTH), bounds.size.height),
                        );
                        let color = if index == active { bright } else { dim };
                        window.paint_quad(fill(tick, color).corner_radii(px(TICK_WIDTH / 2.)));
                    }
                },
            )
            .size_full()
        };
        let strip = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(17.))
            .bottom(px(4.));
        let strip = if dragging {
            strip.child(ticks(active as f32)).into_any_element()
        } else {
            strip
                .with_spring(
                    "ruler-ticks",
                    SpringAnimation::new(SpringConfig::new(600., 49., 1.)).to(active as f32),
                    move |strip, position| strip.child(ticks(position)),
                )
                .into_any_element()
        };

        // the edges fade into the popup's panel
        let fade = |angle: f32| {
            let color = colors.bg_panel;
            div()
                .absolute()
                .top(px(17.))
                .bottom(px(4.))
                .w(gpui::relative(0.22))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(color, 0.),
                    linear_color_stop(color.opacity(0.), 1.),
                ))
        };
        let marker_color = colors.text_primary.opacity(0.45);
        let marker = canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window, _| {
                let left = bounds.center().x - px(8.);
                let at = |x: f32, y: f32| point(left + px(x), bounds.top() + px(y));
                let mut path = PathBuilder::fill();
                path.move_to(at(2., 0.5));
                path.line_to(at(14., 0.5));
                path.curve_to(at(14.8, 2.2), at(15.6, 0.8));
                path.line_to(at(9., 10.6));
                path.curve_to(at(7., 10.6), at(8., 11.8));
                path.line_to(at(1.2, 2.2));
                path.curve_to(at(2., 0.5), at(0.4, 0.8));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, marker_color);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(12.));

        let drag = {
            let commit = commit.clone();
            DragSurface::new("ruler-drag", move |phase, at, _, window, cx| match phase {
                DragPhase::Start => origin.update(cx, |origin, cx| {
                    origin.0 = Some((at.x, value));
                    cx.notify();
                }),
                DragPhase::Move => {
                    if let Some((x, start)) = origin.read(cx).0 {
                        let ticks = f32::from(x - at.x) / TICK_GAP;
                        commit(start + ticks * step, window, cx);
                    }
                }
                DragPhase::End => origin.update(cx, |origin, cx| {
                    origin.0 = None;
                    cx.notify();
                }),
            })
        };

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(40.))
            .map(|ruler| {
                if dragging {
                    ruler.cursor_grabbing()
                } else {
                    ruler.cursor_grab()
                }
            })
            .on_scroll(move |event, window, cx| {
                cx.stop_propagation();
                let y = match event.delta {
                    ScrollDelta::Lines(delta) => delta.y,
                    ScrollDelta::Pixels(delta) => f32::from(delta.y),
                };
                if y != 0. {
                    commit(value + if y > 0. { step } else { -step }, window, cx);
                }
            })
            .child(marker)
            .child(strip)
            .child(fade(90.).left_0())
            .child(fade(270.).right_0())
            .child(drag)
    }
}
