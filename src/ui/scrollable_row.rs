//! `ScrollableRow.tsx` with `useHorizontalScroll`: a horizontal shelf that scrolls by trackpad or
//! drag (with momentum) and fades the edges that hide content.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Context, DispatchPhase, ElementId, Entity, HitboxBehavior, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, RenderOnce, ScrollHandle, StatefulInteractiveElement as _,
    StyleRefinement, Styled, Task, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _, px,
};

use crate::theme::ActiveTheme as _;

const FADE: Pixels = px(32.);
const DRAG_THRESHOLD: f32 = 5.;
const FRICTION: f32 = 0.94;
const MAX_VELOCITY: f32 = 3.;
const FRAME: Duration = Duration::from_millis(16);

struct Drag {
    start_x: f32,
    start_offset: f32,
    moved: bool,
    samples: VecDeque<(f32, Instant)>,
}

/// Scroll state of one row; keep it to drive the row from outside (arrow buttons).
#[derive(Default)]
pub struct ScrollRowState {
    handle: ScrollHandle,
    drag: Option<Drag>,
    left: bool,
    right: bool,
    /// The running momentum or paging animation.
    animation: Option<Task<()>>,
    /// The press that stopped the momentum must not click.
    swallow_click: bool,
}

impl ScrollRowState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn can_scroll_left(&self) -> bool {
        self.left
    }

    pub fn can_scroll_right(&self) -> bool {
        self.right
    }

    fn scrolled(&self) -> f32 {
        -f32::from(self.handle.offset().x)
    }

    fn max(&self) -> f32 {
        f32::from(self.handle.max_offset().x)
    }

    fn scroll_to(&self, scrolled: f32) {
        let x = -scrolled.clamp(0., self.max().max(0.));
        self.handle.set_offset(point(px(x), self.handle.offset().y));
    }

    fn page(&mut self, direction: f32, cx: &mut Context<Self>) {
        let step = (f32::from(self.handle.bounds().size.width) * 0.75).max(200.);
        let from = self.scrolled();
        let to = (from + direction * step).clamp(0., self.max().max(0.));
        self.animation = Some(cx.spawn(async move |this, cx| {
            let start = Instant::now();
            loop {
                cx.background_executor().timer(FRAME).await;
                let t = (start.elapsed().as_secs_f32() / 0.35).min(1.);
                let eased = 1. - (1. - t).powi(3);
                let alive = this.update(cx, |state, cx| {
                    state.scroll_to(from + (to - from) * eased);
                    if t >= 1. {
                        state.animation = None;
                    }
                    cx.notify();
                });
                if alive.is_err() || t >= 1. {
                    break;
                }
            }
        }));
    }

    /// Scrolls back by three quarters of the visible width.
    pub fn scroll_prev(&mut self, cx: &mut Context<Self>) {
        self.page(-1., cx);
    }

    /// Scrolls forward by three quarters of the visible width.
    pub fn scroll_next(&mut self, cx: &mut Context<Self>) {
        self.page(1., cx);
    }

    fn coast(&mut self, mut velocity: f32, cx: &mut Context<Self>) {
        self.animation = Some(cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(FRAME).await;
                let elapsed = (last.elapsed().as_secs_f32() * 1000.).min(32.);
                last = Instant::now();
                velocity *= FRICTION.powf(elapsed / 16.67);
                let done = velocity.abs() < 0.02;
                let moving = this.update(cx, |state, cx| {
                    if done {
                        state.animation = None;
                        return false;
                    }
                    state.scroll_to(state.scrolled() - velocity * elapsed);
                    cx.notify();
                    let scrolled = state.scrolled();
                    scrolled > 0. && scrolled < state.max()
                });
                if !moving.unwrap_or(false) {
                    this.update(cx, |state, _| state.animation = None).ok();
                    break;
                }
            }
        }));
    }

    fn press(&mut self, x: f32) {
        self.swallow_click = self.animation.take().is_some();
        self.drag = Some(Drag {
            start_x: x,
            start_offset: self.scrolled(),
            moved: false,
            samples: VecDeque::from([(x, Instant::now())]),
        });
    }

    fn drag_to(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let delta = x - drag.start_x;
        drag.moved |= delta.abs() > DRAG_THRESHOLD;
        if !drag.moved {
            return;
        }
        let now = Instant::now();
        drag.samples
            .retain(|(_, at)| now.duration_since(*at) <= Duration::from_millis(120));
        drag.samples.push_back((x, now));
        let target = drag.start_offset - delta;
        self.scroll_to(target);
        cx.notify();
    }

    /// Ends the drag; true when the release must not reach the cards as a click.
    fn release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let swallow = std::mem::take(&mut self.swallow_click);
        if !drag.moved {
            return swallow;
        }
        if let (Some(first), Some(last)) = (drag.samples.front(), drag.samples.back()) {
            let dt = last.1.duration_since(first.1).as_secs_f32() * 1000.;
            if dt > 10. && last.1.elapsed() < Duration::from_millis(120) {
                let velocity = ((last.0 - first.0) / dt).clamp(-MAX_VELOCITY, MAX_VELOCITY);
                if velocity.abs() > 0.15 {
                    self.coast(velocity, cx);
                }
            }
        }
        cx.notify();
        true
    }
}

/// A horizontal shelf. Gaps and padding given to it apply to the scrolling content.
#[derive(IntoElement)]
pub struct ScrollableRow {
    id: ElementId,
    state: Option<Entity<ScrollRowState>>,
    style: StyleRefinement,
    fade: Option<Hsla>,
    no_fade: bool,
    children: Vec<AnyElement>,
}

impl ScrollableRow {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            state: None,
            style: StyleRefinement::default(),
            fade: None,
            no_fade: false,
            children: Vec::new(),
        }
    }

    /// Uses a state owned by the caller.
    pub fn state(mut self, state: &Entity<ScrollRowState>) -> Self {
        self.state = Some(state.clone());
        self
    }

    /// The background the edges fade into; `bg_primary` when unset.
    pub fn fade_color(mut self, color: Hsla) -> Self {
        self.fade = Some(color);
        self
    }

    pub fn no_fade(mut self) -> Self {
        self.no_fade = true;
        self
    }
}

impl Styled for ScrollableRow {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ScrollableRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollableRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = match self.state {
            Some(state) => {
                // an outside state does not redraw this view by itself
                let view = window.current_view();
                window.use_keyed_state(self.id.clone(), cx, |_, cx| {
                    cx.observe(&state, move |_, _, cx| App::notify(cx, view))
                        .detach();
                });
                state
            }
            None => window.use_keyed_state(self.id.clone(), cx, |_, _| ScrollRowState::new()),
        };
        let (handle, left, right, dragging) = {
            let row = state.read(cx);
            let dragging = row.drag.as_ref().is_some_and(|drag| drag.moved);
            (row.handle.clone(), row.left, row.right, dragging)
        };

        // listeners registered before the cards get the release first
        let input = {
            let state = state.clone();
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    let press = state.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble
                            && event.button == MouseButton::Left
                            && hitbox.is_hovered(window)
                        {
                            press.update(cx, |row, _| row.press(f32::from(event.position.x)));
                        }
                    });
                    let movement = state.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && movement.read(cx).drag.is_some() {
                            movement.update(cx, |row, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    row.drag_to(f32::from(event.position.x), cx);
                                } else {
                                    row.release(cx);
                                }
                            });
                        }
                    });
                    let release = state.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture
                            && release.read(cx).drag.is_some()
                            && release.update(cx, |row, cx| row.release(cx))
                        {
                            cx.stop_propagation();
                        }
                    });
                },
            )
            .absolute()
            .size_full()
        };

        let edges = {
            let state = state.clone();
            let handle = handle.clone();
            canvas(
                move |_, window, cx| {
                    let scrolled = -f32::from(handle.offset().x);
                    let max = f32::from(handle.max_offset().x);
                    let now = (scrolled > 1., scrolled.ceil() < max - 1.);
                    let row = state.read(cx);
                    if now != (row.left, row.right) {
                        let state = state.clone();
                        window.on_next_frame(move |_, cx| {
                            state.update(cx, |row, cx| {
                                (row.left, row.right) = now;
                                cx.notify();
                            });
                        });
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full()
        };

        let color = self.fade.unwrap_or(cx.colors().bg_primary);
        let fade = move |angle: f32| {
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

        let mut scroller = div().id(self.id);
        *scroller.style() = self.style;
        let scroller = scroller
            .flex()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&handle)
            .map(|d| {
                if dragging {
                    d.cursor_grabbing()
                } else {
                    d.cursor_grab()
                }
            })
            .children(self.children);

        div()
            .relative()
            .min_w_0()
            .child(input)
            .child(scroller)
            .child(edges)
            .when(!self.no_fade && left, |row| row.child(fade(90.).left_0()))
            .when(!self.no_fade && right, |row| {
                row.child(fade(270.).right_0())
            })
    }
}
