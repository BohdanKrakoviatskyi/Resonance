//! `OverlayScrollbar.tsx`: a thin thumb that follows a bent track at the right edge, appears while
//! scrolling or near the edge, thickens under the pointer and can be dragged.
//!
//! Place it as a sibling over the scroll container, inside the same `relative` box.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, DispatchPhase, ElementId, Entity, HitboxBehavior, IntoElement, LineCap,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, PathStyle, Pixels,
    Point, RenderOnce, ScrollHandle, StrokeOptions, Styled as _, Task, UniformListScrollHandle,
    Window, canvas, point, px, size,
};

use crate::theme::ActiveTheme as _;

/// Lists shorter than this have no overlay scrollbar.
pub const OVERLAY_SCROLLBAR_MIN_ITEMS: usize = 50;

const MIN_THUMB: f32 = 36.;
const MIN_CONTAINER: f32 = 120.;
const MIN_OVERFLOW: f32 = 24.;
const AT_TOP: f32 = 2.;
const NEAR_ZONE: f32 = 28.;
const HIDE_AFTER: Duration = Duration::from_millis(900);
const FADE: f32 = 0.3;
const GAP: f32 = 4.;
const BEND_RADIUS: f32 = 12.;
const BEND_ANGLE: f32 = std::f32::consts::PI * 5. / 18.;
const BEND_TRIM: f32 = 0.3;
const WIDTH_IDLE: f32 = 4.;
const WIDTH_ACTIVE: f32 = 8.;
const HIT_WIDTH: f32 = 22.;
const WIDTH_EASE: f32 = 0.28;

/// The bent track of a `width`×`height` viewport for a thumb `stroke` thick.
#[derive(Clone, Copy, Debug)]
struct Track {
    width: f32,
    height: f32,
    stroke: f32,
}

impl Track {
    fn center(&self) -> f32 {
        GAP + self.stroke / 2.
    }

    fn bend(&self) -> f32 {
        self.center() + BEND_RADIUS * BEND_ANGLE.sin()
    }

    fn arc(&self) -> f32 {
        BEND_RADIUS * BEND_ANGLE
    }

    fn straight(&self) -> f32 {
        (self.height - 2. * self.bend()).max(0.)
    }

    fn length(&self) -> f32 {
        2. * self.arc() + self.straight()
    }

    /// The point `s` pixels along the track from its top end.
    fn at(&self, s: f32) -> (f32, f32) {
        let right = self.width - self.center();
        let x = right - BEND_RADIUS;
        let (arc, straight) = (self.arc(), self.straight());
        if s < arc {
            let angle = -BEND_ANGLE + s / BEND_RADIUS;
            (
                x + BEND_RADIUS * angle.cos(),
                self.bend() + BEND_RADIUS * angle.sin(),
            )
        } else if s <= arc + straight {
            (right, self.bend() + s - arc)
        } else {
            let angle = (s - arc - straight) / BEND_RADIUS;
            (
                x + BEND_RADIUS * angle.cos(),
                self.bend() + straight + BEND_RADIUS * angle.sin(),
            )
        }
    }

    /// Thumb length and the room it can travel.
    fn thumb(&self, viewport: f32, content: f32) -> (f32, f32) {
        let length = self.length();
        let thumb = (length * viewport / content.max(1.)).max(MIN_THUMB);
        let trim = self.arc() * BEND_TRIM;
        (thumb, (length - thumb - 2. * trim).max(1.))
    }
}

struct Drag {
    y: f32,
    scrolled: f32,
    per_pixel: f32,
}

struct Bar {
    last: Option<f32>,
    shown: bool,
    alpha_from: f32,
    changed: Instant,
    near: bool,
    hovering: bool,
    drag: Option<Drag>,
    width: f32,
    hide: Option<Task<()>>,
}

impl Bar {
    fn new() -> Self {
        Self {
            last: None,
            shown: false,
            alpha_from: 0.,
            changed: Instant::now(),
            near: false,
            hovering: false,
            drag: None,
            width: WIDTH_IDLE,
            hide: None,
        }
    }

    fn active(&self) -> bool {
        self.near || self.hovering || self.drag.is_some()
    }

    fn alpha(&self) -> f32 {
        let t = (self.changed.elapsed().as_secs_f32() / FADE).min(1.);
        let eased = 1. - (1. - t) * (1. - t);
        let target = if self.shown { 1. } else { 0. };
        self.alpha_from + (target - self.alpha_from) * eased
    }

    fn fading(&self) -> bool {
        self.changed.elapsed().as_secs_f32() < FADE
    }

    fn set_shown(&mut self, shown: bool) {
        if self.shown != shown {
            self.alpha_from = self.alpha();
            self.shown = shown;
            self.changed = Instant::now();
        }
    }

    fn schedule_hide(&mut self, cx: &mut Context<Self>) {
        self.hide = None;
        if self.active() {
            return;
        }
        self.hide = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIDE_AFTER).await;
            this.update(cx, |bar, cx| {
                if !bar.active() {
                    bar.set_shown(false);
                    cx.notify();
                }
            })
            .ok();
        }));
    }
}

/// The overlay thumb of a vertical scroll container.
#[derive(IntoElement)]
pub struct OverlayScrollbar {
    id: ElementId,
    handle: ScrollHandle,
}

impl OverlayScrollbar {
    pub fn new(id: impl Into<ElementId>, handle: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            handle: handle.clone(),
        }
    }

    /// For a `uniform_list`.
    pub fn for_uniform_list(id: impl Into<ElementId>, handle: &UniformListScrollHandle) -> Self {
        Self::new(id, &handle.0.borrow().base_handle)
    }
}

fn scrolled(handle: &ScrollHandle) -> f32 {
    -f32::from(handle.offset().y)
}

fn eligible(height: f32, handle: &ScrollHandle) -> bool {
    height >= MIN_CONTAINER && f32::from(handle.max_offset().y) >= MIN_OVERFLOW
}

/// Whether `position` is on the drawn thumb's grab area.
fn on_thumb(
    position: Point<Pixels>,
    bounds: Bounds<Pixels>,
    track: Track,
    start: f32,
    thumb: f32,
) -> bool {
    let x = f32::from(position.x - bounds.origin.x);
    let y = f32::from(position.y - bounds.origin.y);
    let steps = (thumb / 4.).ceil().max(1.) as usize;
    (0..=steps).any(|i| {
        let (px, py) = track.at(start + thumb * i as f32 / steps as f32);
        (px - x).hypot(py - y) <= HIT_WIDTH / 2.
    })
}

fn paint(
    bounds: Bounds<Pixels>,
    handle: &ScrollHandle,
    state: &Entity<Bar>,
    hovered: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let height = f32::from(bounds.size.height);
    let now = scrolled(handle);
    let usable = eligible(height, handle);

    let moved = state.read(cx).last.is_some_and(|last| last != now);
    state.update(cx, |bar, cx| {
        bar.last = Some(now);
        if !usable || (now < AT_TOP && bar.drag.is_none()) {
            bar.set_shown(false);
        } else if moved {
            bar.set_shown(true);
            bar.schedule_hide(cx);
        }
        let target = if bar.active() {
            WIDTH_ACTIVE
        } else {
            WIDTH_IDLE
        };
        bar.width += (target - bar.width) * WIDTH_EASE;
        if (target - bar.width).abs() < 0.05 {
            bar.width = target;
        }
    });

    let bar = state.read(cx);
    let alpha = bar.alpha();
    let target = if bar.active() {
        WIDTH_ACTIVE
    } else {
        WIDTH_IDLE
    };
    if bar.fading() || bar.width != target {
        window.request_animation_frame();
    }
    let track = Track {
        width: f32::from(bounds.size.width),
        height,
        stroke: bar.width,
    };
    let overflow = f32::from(handle.max_offset().y);
    let (thumb, room) = track.thumb(height, height + overflow);
    let progress = if overflow > 0. {
        (now / overflow).clamp(0., 1.)
    } else {
        0.
    };
    let start = track.arc() * BEND_TRIM + progress * room;
    let (shown, dragging, strong, stroke) =
        (bar.shown, bar.drag.is_some(), bar.active(), bar.width);

    if usable && alpha > 0.001 {
        let opacity = if dragging {
            0.5
        } else if strong {
            0.4
        } else {
            0.26
        };
        let color = cx.colors().text_primary.opacity(opacity * alpha);
        let mut path =
            PathBuilder::stroke(px(stroke)).with_style(PathStyle::Stroke(StrokeOptions {
                line_width: stroke,
                line_cap: LineCap::Round,
                ..Default::default()
            }));
        let steps = (thumb / 2.).ceil().max(1.) as usize;
        for i in 0..=steps {
            let (x, y) = track.at((start + thumb * i as f32 / steps as f32).min(track.length()));
            let to = bounds.origin + point(px(x), px(y));
            if i == 0 {
                path.move_to(to);
            } else {
                path.line_to(to);
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }

    let press = state.clone();
    let press_handle = handle.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture
            || event.button != MouseButton::Left
            || !shown
            || !hovered
            || !hovered_strip(bounds, event.position)
            || !on_thumb(event.position, bounds, track, start, thumb)
        {
            return;
        }
        press.update(cx, |bar, cx| {
            bar.drag = Some(Drag {
                y: f32::from(event.position.y),
                scrolled: scrolled(&press_handle),
                per_pixel: f32::from(press_handle.max_offset().y) / room,
            });
            bar.hide = None;
            cx.notify();
        });
        cx.stop_propagation();
    });

    let movement = state.clone();
    let move_handle = handle.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        movement.update(cx, |bar, cx| {
            if let Some(drag) = &bar.drag {
                if event.pressed_button == Some(MouseButton::Left) {
                    let max = f32::from(move_handle.max_offset().y);
                    let delta = f32::from(event.position.y) - drag.y;
                    let to = (drag.scrolled + delta * drag.per_pixel).clamp(0., max);
                    move_handle.set_offset(point(move_handle.offset().x, px(-to)));
                } else {
                    bar.drag = None;
                    bar.schedule_hide(cx);
                }
                cx.notify();
                return;
            }
            let near = hovered
                && hovered_strip(bounds, event.position)
                && usable
                && scrolled(&move_handle) >= AT_TOP;
            let over = near && on_thumb(event.position, bounds, track, start, thumb);
            if near == bar.near && over == bar.hovering {
                return;
            }
            bar.near = near;
            bar.hovering = over;
            if near {
                bar.set_shown(true);
                bar.hide = None;
            } else {
                bar.schedule_hide(cx);
            }
            cx.notify();
        });
    });

    let release = state.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && release.read(cx).drag.is_some() {
            release.update(cx, |bar, cx| {
                bar.drag = None;
                bar.schedule_hide(cx);
                cx.notify();
            });
            cx.stop_propagation();
        }
    });
}

/// The strip along the right edge that wakes the thumb.
fn hovered_strip(bounds: Bounds<Pixels>, position: Point<Pixels>) -> bool {
    Bounds::new(
        point(bounds.right() - px(NEAR_ZONE), bounds.top()),
        size(px(NEAR_ZONE), bounds.size.height),
    )
    .contains(&position)
}

impl RenderOnce for OverlayScrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| Bar::new());
        let handle = self.handle;
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let hovered = hitbox.is_hovered(window);
                paint(bounds, &handle, &state, hovered, window, cx);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_is_continuous_and_stays_inside() {
        let track = Track {
            width: 300.,
            height: 400.,
            stroke: 4.,
        };
        let mut last = track.at(0.);
        assert!((last.1 - track.center()).abs() < 0.01);
        let mut s = 1.;
        while s <= track.length() {
            let next = track.at(s);
            assert!((next.0 - last.0).hypot(next.1 - last.1) < 1.1);
            assert!(next.0 <= track.width - track.center() + 0.01);
            last = next;
            s += 1.;
        }
        assert!((track.at(track.length()).1 - (400. - track.center())).abs() < 0.01);
    }

    #[test]
    fn thumb_has_a_minimum() {
        let track = Track {
            width: 300.,
            height: 400.,
            stroke: 4.,
        };
        assert_eq!(track.thumb(400., 100_000.).0, MIN_THUMB);
    }
}
