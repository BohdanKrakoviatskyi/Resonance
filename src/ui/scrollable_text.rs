//! `ScrollableText.tsx`: a line that scrolls to its end while hovered, if it does not fit.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, App, Context, ElementId, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Task, Window, canvas, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};

use crate::theme::ActiveTheme as _;

const FADE: Pixels = px(14.);
const BACK: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Marquee {
    overflow: f32,
    hovered: bool,
    at_end: bool,
    generation: usize,
    from: f32,
    to: f32,
    started: Option<Instant>,
    duration: Duration,
    task: Option<Task<()>>,
}

impl Marquee {
    fn position(&self) -> f32 {
        let Some(started) = self.started else {
            return self.to;
        };
        let t = started.elapsed().as_secs_f32() / self.duration.as_secs_f32().max(0.001);
        self.from + (self.to - self.from) * t.min(1.)
    }

    fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.hovered == hovered {
            return;
        }
        self.from = self.position();
        self.hovered = hovered;
        self.at_end = false;
        self.task = None;
        self.generation += 1;
        self.started = Some(Instant::now());
        if hovered && self.overflow > 0. {
            self.to = -(self.overflow + 4.);
            self.duration = Duration::from_millis((self.overflow * 18.).max(1000.) as u64);
            let duration = self.duration;
            self.task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(duration).await;
                this.update(cx, |state, cx| {
                    state.at_end = true;
                    cx.notify();
                })
                .ok();
            }));
        } else {
            self.to = 0.;
            self.duration = BACK;
        }
        cx.notify();
    }
}

/// One line of text. Text styles given to it apply to the line.
#[derive(IntoElement)]
pub struct ScrollableText {
    id: ElementId,
    text: SharedString,
    style: StyleRefinement,
    parent_hovered: bool,
    fade: Option<Hsla>,
    no_fade: bool,
}

impl ScrollableText {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            style: StyleRefinement::default(),
            parent_hovered: false,
            fade: None,
            no_fade: false,
        }
    }

    /// Scrolls while the surrounding row is hovered too.
    pub fn parent_hovered(mut self, hovered: bool) -> Self {
        self.parent_hovered = hovered;
        self
    }

    /// The background the edges fade into; `bg_primary` when unset.
    pub fn fade_color(mut self, color: Hsla) -> Self {
        self.fade = Some(color);
        self
    }

    /// For text over a gradient or picture: an ellipsis at rest instead of the edge fade.
    pub fn no_fade(mut self) -> Self {
        self.no_fade = true;
        self
    }
}

impl Styled for ScrollableText {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct SelfHover(bool);

impl RenderOnce for ScrollableText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Marquee::default());
        let own = window.use_keyed_state(
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "hover".into()),
            cx,
            |_, _| SelfHover(false),
        );
        let hovered = self.parent_hovered || own.read(cx).0;
        if state.read(cx).hovered != hovered {
            state.update(cx, |state, cx| state.hover(hovered, cx));
        }
        let marquee = state.read(cx);
        let (overflow, at_end, generation) = (marquee.overflow, marquee.at_end, marquee.generation);
        let (from, to, duration) = (marquee.from, marquee.to, marquee.duration);
        let overflowing = overflow > 0.;
        let ellipsis = overflowing && !hovered && generation == 0;
        let color = self.fade.unwrap_or(cx.colors().bg_primary);

        let line = div().whitespace_nowrap().child(self.text.clone());
        let line = if ellipsis {
            line.flex_1().min_w_0().truncate().into_any_element()
        } else if generation == 0 {
            line.flex_none().into_any_element()
        } else {
            line.flex_none()
                .relative()
                .with_animation(
                    ("marquee", generation),
                    Animation::new(duration.max(Duration::from_millis(1))),
                    move |line, delta| {
                        // forward is linear, the way back eases out
                        let t = if to == 0. {
                            1. - (1. - delta).powi(2)
                        } else {
                            delta
                        };
                        line.left(px(from + (to - from) * t))
                    },
                )
                .into_any_element()
        };

        // an unshrunk invisible copy gives the natural width
        let probe = div()
            .absolute()
            .top_0()
            .left_0()
            .invisible()
            .whitespace_nowrap()
            .child(self.text);
        let measure = {
            let state = state.clone();
            move |bounds: Vec<gpui::Bounds<Pixels>>, window: &mut Window, cx: &mut App| {
                let (Some(outer), Some(natural)) = (bounds.first(), bounds.get(1)) else {
                    return;
                };
                let now = f32::from(natural.size.width - outer.size.width).max(0.);
                if (now - state.read(cx).overflow).abs() > 0.5 {
                    let state = state.clone();
                    window.on_next_frame(move |_, cx| {
                        state.update(cx, |state, cx| {
                            state.overflow = now;
                            cx.notify();
                        });
                    });
                }
            }
        };

        let edge = move |angle: f32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(FADE)
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(color, 0.),
                    linear_color_stop(color.opacity(0.), 1.),
                ))
        };
        let moved = overflowing && (hovered || generation > 0 && to != from);

        let mut outer = div().id(self.id);
        *outer.style() = self.style;
        outer
            .relative()
            .flex()
            .min_w_0()
            .overflow_hidden()
            .child(
                div()
                    .on_children_prepainted(measure)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .child(
                        canvas(|_, _, _| (), |_, (), _, _| {})
                            .size_full()
                            .flex_none(),
                    )
                    .child(probe),
            )
            .child(line)
            .when(!self.no_fade && moved && hovered, |d| {
                d.child(edge(90.).left_0())
            })
            .when(
                !self.no_fade && overflowing && !ellipsis && !(hovered && at_end),
                |d| d.child(edge(270.).right_0()),
            )
            .on_hover(move |hovered, _, cx| {
                own.update(cx, |own, cx| {
                    own.0 = *hovered;
                    cx.notify();
                });
            })
    }
}
