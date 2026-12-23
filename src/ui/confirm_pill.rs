//! Port of `ConfirmPill.tsx`: a two-step destructive action in one pill.

use std::{rc::Rc, time::Duration, time::Instant};

use gpui::{
    Animation, AnimationExt, App, ElementId, Entity, FontWeight, IntoElement, MouseExitEvent,
    MouseMoveEvent, Pixels, Point, Refineable, RenderOnce, SharedString, StyleRefinement, Task,
    Window, canvas, div, prelude::*, px, relative,
};

use super::cubic_bezier;
use crate::theme::{self, ActiveTheme, radius};

const DISARM_AFTER: Duration = Duration::from_secs(3);
const SETTLED_SPEED_PX_PER_MS: f32 = 0.25;
const STOPPED_AFTER: Duration = Duration::from_millis(50);
const SWAP: Duration = Duration::from_millis(280);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mode {
    #[default]
    Idle,
    Hover,
    Armed,
}

#[derive(Default)]
struct PillState {
    hovered: bool,
    armed: bool,
    last_move: Option<(Point<Pixels>, Instant)>,
    settle: Option<Task<()>>,
    disarm: Option<Task<()>>,
    mode: Mode,
    text: SharedString,
    previous: SharedString,
    swaps: usize,
}

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Disarms once the pointer is really outside; a press does not count as leaving.
fn pointer_leave(state: Entity<PillState>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let moved = state.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase.bubble() && !bounds.contains(&event.position) {
                    disarm(&moved, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                if phase.bubble() {
                    disarm(&state, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn disarm(state: &Entity<PillState>, cx: &mut App) {
    let pill = state.read(cx);
    if !pill.hovered && !pill.armed && pill.settle.is_none() {
        return;
    }
    state.update(cx, |state, cx| {
        state.settle = None;
        state.disarm = None;
        state.last_move = None;
        state.hovered = false;
        state.armed = false;
        cx.notify();
    });
}

/// Hover names the action, the first click arms it, the second confirms.
#[derive(IntoElement)]
pub struct ConfirmPill {
    id: ElementId,
    label: SharedString,
    action_label: SharedString,
    confirm_label: SharedString,
    disabled: bool,
    style: StyleRefinement,
    on_confirm: Option<Handler>,
}

impl ConfirmPill {
    /// `label` at rest, `action_label` on hover, `confirm_label` once armed.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        action_label: impl Into<SharedString>,
        confirm_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            action_label: action_label.into(),
            confirm_label: confirm_label.into(),
            disabled: false,
            style: StyleRefinement::default(),
            on_confirm: None,
        }
    }

    /// Shows the label only and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs on the second click.
    pub fn on_confirm(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(handler));
        self
    }
}

impl Styled for ConfirmPill {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ConfirmPill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| PillState::default());
        let (hovered, armed) = {
            let state = state.read(cx);
            (state.hovered, state.armed)
        };
        let mode = match (self.disabled, armed, hovered) {
            (true, ..) => Mode::Idle,
            (_, true, _) => Mode::Armed,
            (_, _, true) => Mode::Hover,
            _ => Mode::Idle,
        };
        let shown = match mode {
            Mode::Armed => self.confirm_label.clone(),
            Mode::Hover => self.action_label.clone(),
            Mode::Idle => self.label.clone(),
        };
        state.update(cx, |state, _| {
            if state.mode != mode {
                state.mode = mode;
                state.previous = std::mem::take(&mut state.text);
                state.swaps += 1;
            }
            state.text = shown.clone();
        });
        let (previous, swaps) = {
            let state = state.read(cx);
            (state.previous.clone(), state.swaps)
        };

        let dark = cx.theme().is_dark;
        let colors = cx.colors();
        let red: gpui::Hsla = gpui::rgb(if dark { 0xff453a } else { 0xff3b30 }).into();
        let tint: gpui::Hsla = gpui::rgba(0xff3b301f).into();
        let (bg, text) = match mode {
            Mode::Idle => (colors.fill, colors.text_secondary),
            Mode::Hover => (tint, red),
            Mode::Armed => (red, theme::white(1.)),
        };

        // every label takes its width, none of its height
        let mut sizers = vec![self.label.clone(), self.action_label.clone()];
        if armed {
            sizers.push(self.confirm_label.clone());
        }
        let sizers = div()
            .flex()
            .flex_col()
            .items_center()
            .h(px(0.))
            .overflow_hidden()
            .opacity(0.)
            .children(sizers);

        let layer = |text: SharedString| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .flex()
                .items_center()
                .justify_center()
                .h(relative(1.))
                .child(text)
        };
        let ease = cubic_bezier(0.22, 1., 0.36, 1.);
        let entering = if swaps == 0 {
            layer(shown).top_0().into_any_element()
        } else {
            layer(shown)
                .with_animation(
                    ("confirm-in", swaps),
                    Animation::new(SWAP).with_easing(ease.clone()),
                    |this, t| this.top(relative(1. - t)).opacity(t),
                )
                .into_any_element()
        };
        let leaving = (swaps > 0 && !previous.is_empty()).then(|| {
            layer(previous).with_animation(
                ("confirm-out", swaps),
                Animation::new(SWAP),
                move |this, t| {
                    // gone after 120 of the 280ms
                    this.top(relative(-ease(t)))
                        .opacity((1. - t * 280. / 120.).max(0.))
                },
            )
        });

        let (move_state, leave_state, click_state) = (state.clone(), state.clone(), state);
        let on_confirm = self.on_confirm;
        let mut pill = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(px(30.))
            .px(px(12.))
            .overflow_hidden()
            .rounded(radius::CONTROL)
            .bg(bg)
            .text_color(text)
            .text_size(theme::text::BODY)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap();
        pill.style().refine(&self.style);
        if !self.disabled {
            pill = pill
                .cursor_pointer()
                .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                    move_state.update(cx, |state, cx| {
                        if state.hovered {
                            return;
                        }
                        let now = Instant::now();
                        let fast = state.last_move.is_none_or(|(at, when)| {
                            let moved = event.position - at;
                            let ms = now.duration_since(when).as_secs_f32() * 1000.;
                            f32::from(moved.x).hypot(f32::from(moved.y)) / ms.max(1.)
                                >= SETTLED_SPEED_PX_PER_MS
                        });
                        state.last_move = Some((event.position, now));
                        if !fast {
                            state.hovered = true;
                            state.settle = None;
                            cx.notify();
                            return;
                        }
                        state.settle = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(STOPPED_AFTER).await;
                            this.update(cx, |state, cx| {
                                state.hovered = true;
                                cx.notify();
                            })
                            .ok();
                        }));
                    });
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let confirmed = click_state.update(cx, |state, cx| {
                        state.settle = None;
                        state.hovered = true;
                        cx.notify();
                        if state.armed {
                            state.armed = false;
                            state.disarm = None;
                            return true;
                        }
                        state.armed = true;
                        state.disarm = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(DISARM_AFTER).await;
                            this.update(cx, |state, cx| {
                                state.armed = false;
                                cx.notify();
                            })
                            .ok();
                        }));
                        false
                    });
                    if confirmed && let Some(on_confirm) = &on_confirm {
                        on_confirm(window, cx);
                    }
                });
        }

        let leave = (!self.disabled).then(|| pointer_leave(leave_state));
        pill.child(sizers)
            .children(leaving)
            .child(entering)
            .children(leave)
    }
}
