//! `TimelineSlider.tsx`: the seek bar. It keeps its own clock, so that playback redraws the bar
//! and not the player around it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Context, ElementId, EventEmitter, FontFeatures, Hsla,
    IntoElement, Pixels, Render, SpringAnimation, SpringConfig, Subscription, Task, Window, div,
    prelude::*, px,
};

use super::drag::{DragPhase, DragSurface, fraction_x};
use crate::{
    player::{Player, PlayerStatus},
    theme::{self, ActiveTheme, radius},
    util::{ease, format},
};

/// The height presets of the original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimelineSize {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
}

impl TimelineSize {
    /// Container height, bar height and how much the bar thickens under the pointer.
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            Self::Xs => (16., 4., 1.5),
            Self::Sm => (20., 5., 1.4),
            Self::Md => (24., 6., 1.35),
            Self::Lg => (28., 7., 1.3),
        }
    }
}

/// Sizes and colors of a [`Timeline`].
#[derive(Clone, Copy, Debug)]
pub struct TimelineStyle {
    pub size: TimelineSize,
    /// Overrides the preset's container height.
    pub height: Option<Pixels>,
    pub track: Hsla,
    pub track_active: Hsla,
    pub fill: Hsla,
    /// The elapsed and total times beside the bar, in this color.
    pub time_color: Option<Hsla>,
}

impl TimelineStyle {
    /// The bottom player's thin bar with its times.
    pub fn mini(cx: &App) -> Self {
        let colors = cx.colors();
        let dark = cx.theme().is_dark;
        Self {
            size: TimelineSize::Xs,
            height: Some(px(14.)),
            track: if dark {
                theme::white(0.18)
            } else {
                theme::black(0.1)
            },
            track_active: if dark {
                theme::white(0.34)
            } else {
                theme::black(0.18)
            },
            fill: if dark {
                colors.accent_brand
            } else {
                colors.accent_brand_text
            },
            time_color: Some(colors.text_tertiary),
        }
    }

    /// The fullscreen player's white bar; its times are drawn by the player itself.
    pub fn fullscreen(_: &App) -> Self {
        Self {
            size: TimelineSize::Md,
            height: None,
            track: theme::white(0.16),
            track_active: theme::white(0.3),
            fill: theme::white(1.),
            time_color: None,
        }
    }
}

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
    style: fn(&App) -> TimelineStyle,
    shown: Shown,
    /// The fill's last step: from, to, and which step it is.
    step: (f32, f32, usize),
    scrub: Option<u64>,
    hovered: bool,
    ticker: Option<Task<()>>,
    _player: Subscription,
}

impl EventEmitter<TimelineScrub> for Timeline {}

impl Timeline {
    pub fn new(style: fn(&App) -> TimelineStyle, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let _player = cx.observe(&player, |this, _, cx| this.refresh(cx));
        let mut this = Self {
            style,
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

impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = (self.style)(cx);
        let (container, bar, scale) = style.size.metrics();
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
                .flex_none()
                .w(px(36.))
                .text_size(px(11.))
                .line_height(px(11.))
                .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                .text_color(color)
                .child(format::duration(ms))
        };

        let fill = div()
            .absolute()
            .left_0()
            .top_0()
            .h_full()
            .rounded(radius::FULL)
            .bg(style.fill);
        let fill = match self.scrub {
            Some(at) if duration > 0 => fill
                .w(gpui::relative(at as f32 / duration as f32))
                .into_any_element(),
            _ => {
                let (from, to, step) = self.step;
                fill.with_animation(
                    ElementId::NamedInteger("timeline-step".into(), step as u64),
                    Animation::new(Duration::from_millis(600))
                        .with_easing(ease::out_quint_ui())
                        .with_max_fps(30.),
                    move |fill, t| fill.w(gpui::relative(from + (to - from) * t)),
                )
                .into_any_element()
            }
        };
        let thickness = bar * if active { scale } else { 1. };
        let track = div()
            .relative()
            .w_full()
            .rounded(radius::FULL)
            .bg(if active {
                style.track_active
            } else {
                style.track
            })
            .child(fill)
            .with_spring(
                "timeline-bar",
                SpringAnimation::new(SpringConfig::new(400., 30., 0.8)).to(thickness),
                |track, height| track.h(px(height)),
            );

        let this = cx.weak_entity();
        let seek = DragSurface::new("timeline-drag", move |phase, at, bounds, _, cx| {
            this.update(cx, |this, cx| this.drag(phase, fraction_x(at, bounds), cx))
                .ok();
        });

        div()
            .id("timeline")
            .flex()
            .items_center()
            .w_full()
            .h(style.height.unwrap_or(px(container)))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .children(
                style
                    .time_color
                    .map(|color| time(elapsed, color).flex().justify_end().pr(px(8.))),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .cursor_pointer()
                    .child(track)
                    .child(seek),
            )
            .children(
                style
                    .time_color
                    .map(|color| time(duration, color).pl(px(8.))),
            )
    }
}
