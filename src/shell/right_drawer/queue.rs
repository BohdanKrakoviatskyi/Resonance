//! The queue list of `RightDrawer.tsx` with `useListReorder`: virtual rows, drag reordering, the
//! removal and undo animations, and following the current track.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, Context, DispatchPhase, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, ScrollEvent, ScrollStrategy, Task, UniformListScrollHandle, Window, anchored,
    canvas, deferred, div, linear_color_stop, linear_gradient, point, prelude::*, px, uniform_list,
};

use super::RightDrawer;
use crate::{
    features::player::SongCard,
    i18n,
    models::Track,
    player::Player,
    theme::{self, ActiveTheme as _},
    ui::{self, ReorderDropPlaceholder, ToastAction, ToastOptions, ToastVariant},
    util::ease,
};

const ROW: f32 = 68.;
const PAD_TOP: f32 = 6.;
const PAD_BOTTOM: f32 = 16.;
const PAD_X: f32 = 10.;
/// The list reaches this far past its clip on both sides, so rows that slide in are drawn.
const OVERHANG: f32 = ROW;
const MAX_SCROLL_SPEED: f32 = 18.;
const DRAG_THRESHOLD: f32 = 6.;
const DRAG_SHIFT: Duration = Duration::from_millis(180);
const REMOVE_FADE: Duration = Duration::from_millis(180);
const SHIFT_DELAY: Duration = Duration::from_millis(90);
const SHIFT: Duration = Duration::from_millis(260);
const REMOVE: Duration = Duration::from_millis(350);
const FOLLOW: Duration = Duration::from_millis(350);

struct Drag {
    index: usize,
    track: Track,
    start: Point<Pixels>,
    position: Point<Pixels>,
    grab: Point<Pixels>,
    width: Pixels,
    active: bool,
    drop: usize,
    previous_drop: usize,
    drop_changed: Instant,
}

struct Removal {
    index: usize,
    started: Instant,
    _task: Task<()>,
}

struct Restore {
    index: usize,
    started: Instant,
}

/// What the list remembers between frames.
#[derive(Default)]
pub(super) struct QueueState {
    scroll: UniformListScrollHandle,
    drag: Option<Drag>,
    /// The last press ended a drag, so it is not a click.
    was_dragging: bool,
    removal: Option<Removal>,
    restore: Option<Restore>,
    current_id: Option<String>,
    /// A smooth scroll: from, to, start.
    follow: Option<(f32, f32, Instant)>,
}

impl QueueState {
    /// The drawer appeared: the current track is in the middle, without animation.
    pub(super) fn mount(&mut self, cx: &mut Context<RightDrawer>) {
        *self = Self::default();
        let state = Player::global(cx).read(cx).state();
        self.current_id = state.current_track().map(|track| track.id.clone());
        if let Some(index) = state.current_index {
            self.scroll
                .scroll_to_item_strict(index, ScrollStrategy::Center);
        }
    }

    pub(super) fn release_drag(&mut self) {
        self.drag = None;
    }

    fn offset(&self) -> f32 {
        f32::from(self.scroll.0.borrow().base_handle.offset().y)
    }

    fn set_offset(&self, y: f32) {
        let handle = self.scroll.0.borrow().base_handle.clone();
        handle.set_offset(point(handle.offset().x, px(y)));
    }

    /// The visible height of the list, without its overhang.
    fn height(&self) -> f32 {
        let height = self.scroll.0.borrow().base_handle.bounds().size.height;
        (f32::from(height) - 2. * OVERHANG).max(0.)
    }
}

/// The scroll distance that centers row `index` in a viewport `height` tall over `count` rows.
fn scroll_target(index: usize, count: usize, height: f32) -> f32 {
    let height = if height > 0. { height } else { 500. };
    let max = (count as f32 * ROW + PAD_TOP + PAD_BOTTOM - height).max(0.);
    (PAD_TOP + index as f32 * ROW + ROW / 2. - height / 2.)
        .round()
        .clamp(0., max)
}

/// The slot under `y` (measured from the first row's top); a slot is only left once the pointer is
/// a quarter into the next one.
fn drop_index(y: f32, count: usize, current: usize) -> usize {
    if count <= 1 {
        return 0;
    }
    let slot = (y / ROW).floor().clamp(0., (count - 1) as f32) as usize;
    let progress = (y - slot as f32 * ROW) / ROW;
    if (slot > current && progress < 0.25) || (slot < current && progress > 0.75) {
        current
    } else {
        slot
    }
}

/// How far row `index` steps aside while row `from` is held over slot `to`.
fn row_shift(index: usize, from: usize, to: usize) -> f32 {
    if index > from && index <= to {
        -ROW
    } else if index >= to && index < from {
        ROW
    } else {
        0.
    }
}

/// Eased progress of an animation that starts `delay` after `started`.
fn progress(started: Instant, delay: Duration, length: Duration) -> f32 {
    let t = started.elapsed().saturating_sub(delay).as_secs_f32() / length.as_secs_f32();
    ease::out_quint_ui()(t.min(1.))
}

impl RightDrawer {
    /// Scrolls smoothly to the current track when it changes.
    pub(super) fn follow_current(&mut self, cx: &mut Context<Self>) {
        let state = Player::global(cx).read(cx).state();
        let current = state.current_track().map(|track| track.id.clone());
        if current == self.queue.current_id {
            return;
        }
        if current.is_some()
            && let Some(index) = state.current_index
        {
            let target = scroll_target(index, state.queue.len(), self.queue.height());
            self.queue.follow = Some((self.queue.offset(), -target, Instant::now()));
            cx.notify();
        }
        self.queue.current_id = current;
    }

    pub(super) fn grab(&mut self, index: usize, start: Point<Pixels>, cx: &mut Context<Self>) {
        self.queue.was_dragging = false;
        if self.queue.removal.is_some() {
            return;
        }
        let Some(track) = Player::global(cx)
            .read(cx)
            .state()
            .queue
            .get(index)
            .cloned()
        else {
            return;
        };
        let bounds = self.queue.scroll.0.borrow().base_handle.bounds();
        let origin = point(
            bounds.left() + px(PAD_X),
            bounds.top() + px(OVERHANG + PAD_TOP + index as f32 * ROW + self.queue.offset()),
        );
        self.queue.drag = Some(Drag {
            index,
            track,
            start,
            position: start,
            grab: start - origin,
            width: bounds.size.width - px(2. * PAD_X),
            active: false,
            drop: index,
            previous_drop: index,
            drop_changed: Instant::now(),
        });
        cx.notify();
    }

    pub(super) fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.queue.drag else {
            return;
        };
        drag.position = position;
        let moved = position - drag.start;
        if !drag.active {
            if f32::from(moved.x).hypot(f32::from(moved.y)) < DRAG_THRESHOLD {
                return;
            }
            drag.active = true;
            self.queue.was_dragging = true;
            self.queue.follow = None;
        }
        self.update_drop(cx);
        cx.notify();
    }

    fn update_drop(&mut self, cx: &mut Context<Self>) {
        let count = Player::global(cx).read(cx).state().queue.len();
        let bounds = self.queue.scroll.0.borrow().base_handle.bounds();
        let top = f32::from(bounds.top()) + OVERHANG + PAD_TOP + self.queue.offset();
        let Some(drag) = &mut self.queue.drag else {
            return;
        };
        let drop = drop_index(f32::from(drag.position.y) - top, count, drag.drop);
        if drop != drag.drop {
            drag.previous_drop = drag.drop;
            drag.drop = drop;
            drag.drop_changed = Instant::now();
        }
    }

    pub(super) fn drop_row(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.queue.drag.take() else {
            return;
        };
        if drag.active && drag.drop != drag.index {
            Player::global(cx).update(cx, |player, cx| {
                // the queue may have changed while the row was held
                let held = player.state().queue.get(drag.index).map(|t| &t.id);
                if held == Some(&drag.track.id) {
                    player.reorder_queue(drag.index, drag.drop, cx);
                }
            });
        }
        cx.notify();
    }

    /// One frame of scrolling while the row is held near an edge.
    fn auto_scroll(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.queue.drag.as_ref().filter(|drag| drag.active) else {
            return;
        };
        let bounds = self.queue.scroll.0.borrow().base_handle.bounds();
        let y = f32::from(drag.position.y);
        let top = f32::from(bounds.top()) + OVERHANG + ROW;
        let bottom = f32::from(bounds.bottom()) - OVERHANG - ROW;
        let speed = |distance: f32| {
            let ratio = distance.min(ROW) / ROW;
            (ratio * ratio * MAX_SCROLL_SPEED + 2.).round()
        };
        let delta = if y < top {
            -speed(top - y)
        } else if y > bottom {
            speed(y - bottom)
        } else {
            return;
        };
        let max = f32::from(self.queue.scroll.0.borrow().base_handle.max_offset().y);
        let offset = (self.queue.offset() - delta).clamp(-max, 0.);
        self.queue.set_offset(offset);
        self.update_drop(cx);
    }

    /// Fades the row out, then takes it from the queue and offers to undo.
    pub(super) fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(id) = Player::global(cx)
            .read(cx)
            .state()
            .queue
            .get(index)
            .map(|track| track.id.clone())
        else {
            return;
        };
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REMOVE).await;
            let _ = this.update(cx, |this, cx| this.finish_removal(index, &id, cx));
        });
        self.queue.restore = None;
        self.queue.removal = Some(Removal {
            index,
            started: Instant::now(),
            _task: task,
        });
        cx.notify();
    }

    fn finish_removal(&mut self, index: usize, id: &str, cx: &mut Context<Self>) {
        let removed = Player::global(cx).update(cx, |player, cx| {
            // only remove that same track
            let same = player.state().queue.get(index).is_some_and(|t| t.id == id);
            same.then(|| player.remove_from_queue(index, cx)).flatten()
        });
        self.queue.removal = None;
        cx.notify();
        let Some(track) = removed else {
            return;
        };
        let artists = track.artists_line();
        let description = if artists.is_empty() {
            track.title.clone()
        } else {
            format!("{} — {artists}", track.title)
        };
        let this = cx.entity().downgrade();
        let undo = ToastAction::new(i18n::t("common.undo"), move |_, cx| {
            Player::global(cx).update(cx, |player, cx| {
                player.insert_into_queue(index, track.clone(), cx)
            });
            let _ = this.update(cx, |this, cx| {
                this.queue.restore = Some(Restore {
                    index,
                    started: Instant::now(),
                });
                cx.notify();
            });
        })
        .icon("icons/mingcute/back2-line.svg");
        ui::show(
            cx,
            i18n::t("common.removed_from_queue"),
            ToastVariant::Checkmark,
            ToastOptions::default()
                .description(description)
                .action(undo),
        );
    }

    /// Vertical offset and opacity of row `index`, and whether it still moves.
    fn row_motion(&self, index: usize) -> (f32, f32, f32, bool) {
        let (mut y, mut x, mut opacity, mut moving) = (0., 0., 1., false);
        if let Some(drag) = self.queue.drag.as_ref().filter(|drag| drag.active) {
            if index == drag.index {
                opacity = 0.;
            } else {
                let t = progress(drag.drop_changed, Duration::ZERO, DRAG_SHIFT);
                let from = row_shift(index, drag.index, drag.previous_drop);
                let to = row_shift(index, drag.index, drag.drop);
                y = from + (to - from) * t;
                moving = from != to && drag.drop_changed.elapsed() < DRAG_SHIFT;
            }
        }
        if let Some(removal) = &self.queue.removal {
            if index == removal.index {
                let t = progress(removal.started, Duration::ZERO, REMOVE_FADE);
                (x, opacity) = (-6. * t, 1. - t);
                moving = true;
            } else if index > removal.index {
                y = -ROW * progress(removal.started, SHIFT_DELAY, SHIFT);
                moving = true;
            }
        }
        if let Some(restore) = &self.queue.restore {
            let delay = SHIFT - SHIFT_DELAY;
            if restore.started.elapsed() < REMOVE {
                if index == restore.index {
                    let t = progress(restore.started, delay, REMOVE_FADE);
                    (x, opacity) = (-6. * (1. - t), t);
                    moving = true;
                } else if index > restore.index {
                    y = -ROW * (1. - progress(restore.started, Duration::ZERO, SHIFT));
                    moving = true;
                }
            }
        }
        (x, y, opacity, moving)
    }

    fn rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let player = Player::global(cx);
        let state = player.read(cx).state();
        let current = state.current_index;
        let tracks: Vec<(usize, Track)> = range
            .filter_map(|index| Some((index, state.queue.get(index)?.clone())))
            .collect();
        let colors = cx.colors();
        let (fill, fill_subtle) = (colors.fill, colors.fill_subtle);
        let held = self.queue.drag.as_ref().filter(|drag| drag.active);
        let drop = held.map(|drag| drag.drop);
        let dragging = held.is_some();

        tracks
            .into_iter()
            .map(|(index, track)| {
                let (x, y, opacity, moving) = self.row_motion(index);
                if moving {
                    window.request_animation_frame();
                }
                let is_current = current == Some(index);
                let grab = cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.button == MouseButton::Left {
                        this.grab(index, event.position, cx);
                    }
                });
                let play = cx.listener(move |this, _: &(), _, cx| {
                    if !this.queue.was_dragging {
                        Player::global(cx)
                            .update(cx, |player, cx| player.play_from_queue(index, cx));
                    }
                });
                // the row around the card draws the background
                let mut card = SongCard::new(("queue-card", index), track)
                    .hover_background(gpui::transparent_black())
                    .on_play(move |window, cx| play(&(), window, cx));
                if !dragging && self.queue.removal.is_none() {
                    card = card.on_grab(move |event, window, cx| grab(event, window, cx));
                }
                if current.is_none_or(|current| index > current) && self.queue.removal.is_none() {
                    let remove = cx.listener(move |this, _: &(), _, cx| this.remove(index, cx));
                    card = card.on_remove_from_queue(move |window, cx| remove(&(), window, cx));
                }
                let body = div()
                    .id(("queue-row", index))
                    .size_full()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .rounded(theme::radius::ITEM)
                    .map(|body| {
                        if is_current {
                            body.bg(fill)
                        } else {
                            body.hover(move |style| style.bg(fill_subtle))
                        }
                    })
                    .child(card);
                div()
                    .relative()
                    .w_full()
                    .h(px(ROW))
                    .when(drop == Some(index), |row| {
                        row.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .py(px(2.))
                                .child(ReorderDropPlaceholder::new()),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .left(px(x))
                            .top(px(y))
                            .size_full()
                            .py(px(2.))
                            .opacity(opacity)
                            .child(body),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Window-wide pointer tracking while a row is pressed.
    fn drag_listeners(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moved = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moved.update(cx, |this, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.drag_to(event.position, cx);
                            } else {
                                this.drop_row(cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        this.update(cx, |this, cx| this.drop_row(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// `FloatingDragCard`. The shared one is anchored by its own size, which flips it to the
    /// other side of the pointer at the window's edge; a zero-sized anchor follows freely.
    fn floating_card(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let drag = self.queue.drag.as_ref().filter(|drag| drag.active)?;
        let colors = cx.colors();
        let card = div()
            .absolute()
            .w(drag.width)
            .rounded(theme::radius::CONTROL)
            .bg(colors.bg_primary)
            .border_1()
            .border_color(colors.border_primary)
            .child(
                div().bg(colors.border_alpha_14).child(
                    div()
                        .rounded(crate::theme::radius::CONTROL)
                        .bg(colors.bg_elevated)
                        .border_1()
                        .border_color(theme::white(0.1))
                        .child(SongCard::new("queue-floating", drag.track.clone()).no_menu()),
                ),
            );
        Some(
            deferred(
                anchored()
                    .position(drag.position - drag.grab)
                    .child(div().size_0().child(card)),
            )
            .with_priority(100),
        )
    }

    /// The scrolling part under the header.
    pub(super) fn queue_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors();
        let (tertiary, canvas_color) = (colors.text_tertiary, colors.bg_canvas);
        let count = Player::global(cx).read(cx).state().queue.len();
        let area = div().flex_1().min_h_0().relative().overflow_hidden();
        if count == 0 {
            return area
                .flex()
                .items_center()
                .justify_center()
                .text_size(theme::text::LABEL)
                .text_color(tertiary)
                .child(i18n::t("player.queue_empty"))
                .into_any_element();
        }

        if let Some((from, to, started)) = self.queue.follow {
            let t = progress(started, Duration::ZERO, FOLLOW);
            self.queue.set_offset(from + (to - from) * t);
            if started.elapsed() < FOLLOW {
                window.request_animation_frame();
            } else {
                self.queue.follow = None;
            }
        }
        self.auto_scroll(cx);
        if self.queue.drag.as_ref().is_some_and(|drag| drag.active) {
            window.request_animation_frame();
        }
        let scrolled = self.queue.offset() < -2.;
        let drag_listeners = self.queue.drag.is_some().then(|| self.drag_listeners(cx));
        let floating = self.floating_card(cx);

        let rows = cx.processor(|this, range, window, cx| this.rows(range, window, cx));
        // the wheel takes over from a smooth scroll
        let wheel = cx.listener(|this: &mut Self, _: &ScrollEvent, _, cx| {
            this.queue.follow = None;
            cx.notify();
        });
        area.child(
            uniform_list("queue-list", count, rows)
                .track_scroll(&self.queue.scroll)
                .on_scroll(wheel)
                .absolute()
                .left_0()
                .right_0()
                .top(px(-OVERHANG))
                .bottom(px(-OVERHANG))
                .px(px(PAD_X))
                .pt(px(OVERHANG + PAD_TOP))
                .pb(px(OVERHANG + PAD_BOTTOM)),
        )
        .when(scrolled, |area| {
            area.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(18.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(canvas_color, 0.),
                        linear_color_stop(canvas_color.alpha(0.), 1.),
                    )),
            )
        })
        .children(drag_listeners)
        .children(floating)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_the_current_row_within_the_content() {
        assert_eq!(scroll_target(0, 30, 500.), 0.);
        assert_eq!(scroll_target(10, 30, 500.), 470.);
        assert_eq!(scroll_target(29, 30, 500.), 1562.);
        assert_eq!(scroll_target(2, 3, 500.), 0.);
    }

    #[test]
    fn leaves_a_slot_only_a_quarter_into_the_next() {
        assert_eq!(drop_index(ROW + 10., 5, 0), 0);
        assert_eq!(drop_index(ROW + 20., 5, 0), 1);
        assert_eq!(drop_index(ROW - 10., 5, 1), 1);
        assert_eq!(drop_index(ROW - 30., 5, 1), 0);
        assert_eq!(drop_index(900., 5, 1), 4);
    }

    #[test]
    fn rows_between_the_held_one_and_its_slot_step_aside() {
        assert_eq!(row_shift(2, 1, 3), -ROW);
        assert_eq!(row_shift(4, 1, 3), 0.);
        assert_eq!(row_shift(1, 3, 1), ROW);
        assert_eq!(row_shift(0, 3, 1), 0.);
    }
}
