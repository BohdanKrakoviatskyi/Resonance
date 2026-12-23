//! The seek bar as a tuning dial: elapsed time, the scale of the track with its needle, length.
//! It keeps its own clock, so that playback redraws the dial and not the player around it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Context, ElementId, EventEmitter, FontWeight, Hsla,
    IntoElement, Render, Subscription, Task, Window, canvas, div, prelude::*, px,
};

use super::drag::{DragPhase, DragSurface, fraction_x};
use crate::{
    player::{Player, PlayerStatus},
    theme::{self, dial, radius},
    ui::{TimeScale, paint_glass, paint_time_scale},
    util::{ease, format},
};

/// The pointer moved over the bar while pressed (`None` once released).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineScrub(pub Option<u64>);

/// What the bar draws from: track, length, whole second shown and whether it runs.
#[derive(Clone, PartialEq, Eq, Default)]
struct Shown {
    track: Option<String>,
    duration_ms: u64,
    second: u64,
    playing: bool,
}

fn shown(cx: &App) -> Shown {
    let player = Player::global(cx).read(cx);
    let track = player.current_track();
    let duration_ms = match player.state().duration_ms {
        0 => track.map_or(0, |t| t.duration_ms),
        known => known,
    };
    Shown {
        track: track.map(|t| t.id.clone()),
        duration_ms,
        second: player.position_now() / 1000,
        playing: player.state().status == PlayerStatus::Playing,
    }
}

/// The seek bar of the current track.
pub struct Timeline {
    shown: Shown,
    /// The needle's last step: from, to, and which step it is.
    step: (f32, f32, usize),
    scrub: Option<u64>,
    hovered: bool,
    ticker: Option<Task<()>>,
    _player: Subscription,
}

impl EventEmitter<TimelineScrub> for Timeline {}

impl Timeline {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let _player = cx.observe(&player, |this, _, cx| this.refresh(cx));
        let mut this = Self {
            shown: Shown::default(),
            step: (0., 0., 0),
            scrub: None,
            hovered: false,
            ticker: None,
            _player,
        };
        this.refresh(cx);
        this
    }

    /// The position under the pointer while the bar is dragged.
    pub fn scrub_position(&self) -> Option<u64> {
        self.scrub
    }

    fn fraction(&self) -> f32 {
        match self.shown.duration_ms {
            0 => 0.,
            duration => ((self.shown.second * 1000) as f32 / duration as f32).clamp(0., 1.),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let now = shown(cx);
        if now == self.shown {
            return;
        }
        let same_track = now.track == self.shown.track;
        let playing = now.playing;
        self.shown = now;
        let next = self.fraction();
        if next != self.step.1 {
            // a new track starts where it is, without sweeping back
            let from = if same_track { self.step.1 } else { next };
            self.step = (from, next, self.step.2 + 1);
        }
        if !playing {
            self.ticker = None;
        } else if self.ticker.is_none() {
            self.ticker = Some(self.tick(cx));
        }
        cx.notify();
    }

    /// Wakes at each new second of the track while it plays.
    fn tick(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(wait) = this.update(cx, |_, cx| {
                    let player = Player::global(cx).read(cx);
                    let rate = player.state().playback_rate.max(0.1);
                    let left = 1000 - player.position_now() % 1000;
                    Duration::from_millis((left as f32 / rate) as u64 + 5)
                }) else {
                    break;
                };
                cx.background_executor().timer(wait).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        })
    }

    fn drag(&mut self, phase: DragPhase, fraction: f32, cx: &mut Context<Self>) {
        let position = (fraction as f64 * self.shown.duration_ms as f64) as u64;
        if phase == DragPhase::End {
            self.scrub = None;
            Player::global(cx).update(cx, |player, cx| player.seek(position, cx));
            // the bar is already there
            self.shown.second = position / 1000;
            let to = self.fraction();
            self.step = (to, to, self.step.2 + 1);
        } else {
            self.scrub = Some(position);
        }
        cx.emit(TimelineScrub(self.scrub));
        cx.notify();
    }
}

/// The glass with the scale and the needle at `at`.
fn scale(scale: TimeScale) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| paint_time_scale(bounds, scale, window, cx),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let duration = self.shown.duration_ms;
        let active = self.hovered || self.scrub.is_some();
        let elapsed = self
            .scrub
            .unwrap_or_else(|| Player::global(cx).read(cx).position_now());
        let elapsed = if duration > 0 {
            elapsed.min(duration)
        } else {
            elapsed
        };

        let time = |ms: u64, color: Hsla| {
            div()
                .flex()
                .flex_none()
                .w(px(68.))
                .justify_center()
                .font_family(theme::font::MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(15.))
                .line_height(px(18.))
                .text_color(color)
                .child(format::duration(ms))
        };

        let look = TimeScale {
            duration_ms: duration,
            at: 0.,
            active,
            lit: if self.shown.playing { 1. } else { 0. },
        };
        let dial = match self.scrub {
            Some(at) if duration > 0 => scale(TimeScale {
                at: at as f32 / duration as f32,
                ..look
            })
            .into_any_element(),
            _ => {
                let (from, to, step) = self.step;
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .with_animation(
                        ElementId::NamedInteger("timeline-step".into(), step as u64),
                        Animation::new(Duration::from_millis(600))
                            .with_easing(ease::out_quint_ui())
                            .with_max_fps(30.),
                        move |area, t| {
                            area.child(scale(TimeScale {
                                at: from + (to - from) * t,
                                ..look
                            }))
                        },
                    )
                    .into_any_element()
            }
        };

        let this = cx.weak_entity();
        let seek = DragSurface::new("timeline-drag", move |phase, at, bounds, _, cx| {
            this.update(cx, |this, cx| this.drag(phase, fraction_x(at, bounds), cx))
                .ok();
        });

        div()
            .id("timeline")
            .relative()
            .flex()
            .items_center()
            .size_full()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    |bounds, (), window, _| paint_glass(bounds, radius::CONTROL, window),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(time(elapsed, dial::bright()).relative())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .cursor_pointer()
                    .child(dial)
                    .child(seek),
            )
            .child(time(duration, dial::mark().opacity(0.75)).relative())
    }
}
