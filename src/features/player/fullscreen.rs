//! Port of `FullscreenPlayer.tsx` and the way `AppFrame.tsx` mounts it: it slides over the window
//! while `PlayerState::fullscreen` is set. The window itself does not change.

mod backdrop;
mod column;
mod controls;

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, Context, Entity,
    FontWeight, InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _,
    PathBuilder, Pixels, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Window, canvas, div, fill, point, prelude::FluentBuilder as _, px, size, svg,
};

use self::{backdrop::Backdrop, controls::Bar};
use crate::{
    features::lyrics::{LyricsNotchControls, LyricsState, LyricsView, Phase},
    i18n::t,
    player::{Player, PlayerStatus, Repeat},
    state::Library,
    theme::{self, Colors, black, radius, white},
    ui::{Notch, NotchAlign, NotchTone, Spinner, sync_layer, use_layer},
    util::ease::cubic_bezier,
};

/// Runs when Escape is pressed over the player.
type EscapeHandler = Rc<dyn Fn(&mut Window, &mut App)>;

const SLIDE: Duration = Duration::from_millis(280);
/// The close and lyrics notches leave after this long without the pointer moving.
const IDLE: Duration = Duration::from_secs(3);
const CHROME_FADE: Duration = Duration::from_millis(300);

/// A value on its way somewhere.
struct Ease {
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
    curve: Curve,
}

struct Curve(Box<dyn Fn(f32) -> f32>);

impl<F: Fn(f32) -> f32 + 'static> From<F> for Curve {
    fn from(curve: F) -> Self {
        Self(Box::new(curve))
    }
}

impl Ease {
    fn still(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started: Instant::now(),
            duration: Duration::from_millis(1),
            curve: (|t| t).into(),
        }
    }

    fn value(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / self.duration.as_secs_f32())
        .min(1.);
        if t >= 1. {
            return self.to;
        }
        self.from + (self.to - self.from) * (self.curve.0)(t)
    }
}

/// What the open player draws; ordinary playback ticks that change none of it do not redraw it.
#[derive(Default, PartialEq)]
struct Shown {
    track: Option<String>,
    status: PlayerStatus,
    duration_ms: u64,
    /// The position shown by the timeline, to the second.
    position_s: u64,
    volume: u32,
    shuffle: bool,
    repeat: Repeat,
}

/// The fullscreen player. Renders nothing while it is closed.
pub struct FullscreenPlayer {
    open: bool,
    shown: Shown,
    toggled: Instant,
    backdrop: Backdrop,
    lyrics: Entity<LyricsView>,
    notch: Entity<LyricsNotchControls>,
    /// Lyrics are absent for good: the column is laid out sideways.
    compact: bool,
    /// The pointer position being dragged on the timeline, 0..1.
    scrub: Option<f32>,
    volume_drag: Option<f32>,
    fill: Ease,
    liked_at: Option<Instant>,
    chrome: bool,
    over_chrome: bool,
    idle: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl FullscreenPlayer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let lyrics_state = LyricsState::global(cx);
        let notch = cx.new(|cx| LyricsNotchControls::new(window, cx));
        let subscriptions = vec![
            cx.observe(&player, |this: &mut Self, _, cx| this.sync(cx)),
            cx.observe(&lyrics_state, |_, _, cx| cx.notify()),
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&crate::state::AccountLikes::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&crate::state::YoutubeLibrary::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&notch, |_, _, cx| cx.notify()),
        ];
        let mut this = Self {
            open: false,
            shown: Shown::default(),
            toggled: Instant::now() - SLIDE,
            backdrop: Backdrop::new(),
            lyrics: cx.new(|cx| LyricsView::new(window, cx)),
            notch,
            compact: false,
            scrub: None,
            volume_drag: None,
            fill: Ease::still(0.),
            liked_at: None,
            chrome: true,
            over_chrome: false,
            idle: None,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        if this.open {
            this.toggled = Instant::now() - SLIDE;
        }
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let player = Player::global(cx);
        let (open, empty, shown) = {
            let player = player.read(cx);
            let state = player.state();
            (
                state.fullscreen,
                state.current_track().is_none(),
                Shown {
                    track: state.current_track().map(|track| track.id.clone()),
                    status: state.status,
                    duration_ms: state.duration_ms,
                    position_s: player.position_now() / 1000,
                    volume: state.volume.to_bits(),
                    shuffle: state.shuffle,
                    repeat: state.repeat,
                },
            )
        };
        if open && empty {
            player.update(cx, |player, cx| player.set_fullscreen(false, cx));
            return;
        }
        let changed = open != self.open || shown != self.shown;
        if open != self.open {
            self.open = open;
            self.toggled = Instant::now();
            self.scrub = None;
            self.volume_drag = None;
            if open {
                self.wake(cx);
            } else {
                self.idle = None;
            }
        }
        self.shown = shown;
        // the player ticks several times a second; the fullscreen layer only redraws when what
        // it shows actually changed
        if changed {
            cx.notify();
        }
    }

    /// Shows the notches and starts the countdown to hide them.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if !self.chrome {
            self.chrome = true;
            cx.notify();
        }
        self.idle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(IDLE).await;
            this.update(cx, |this, cx| {
                if !this.over_chrome && !this.notch.read(cx).is_open() {
                    this.chrome = false;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn drag_to(&mut self, bar: Bar, ratio: f32, cx: &mut Context<Self>) {
        match bar {
            Bar::Seek => self.scrub = Some(ratio),
            Bar::Volume => {
                self.volume_drag = Some(ratio);
                Player::global(cx).update(cx, |player, cx| {
                    player.set_volume(column::volume_gain(ratio), cx)
                });
            }
        }
        cx.notify();
    }

    fn dragging(&self, bar: Bar) -> bool {
        match bar {
            Bar::Seek => self.scrub.is_some(),
            Bar::Volume => self.volume_drag.is_some(),
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.volume_drag = None;
        if let Some(ratio) = self.scrub.take() {
            let player = Player::global(cx);
            let duration = player.read(cx).state().duration_ms;
            let position = (ratio as f64 * duration as f64) as u64;
            self.fill = Ease::still(ratio);
            player.update(cx, |player, cx| player.seek(position, cx));
        }
        cx.notify();
    }

    /// The notch shape wrapper that keeps the chrome up while hovered and fades it.
    fn chrome_layer(
        &self,
        id: &'static str,
        content: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let visible = self.chrome;
        div()
            .id(id)
            .occlude()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.over_chrome = *hovered;
                this.wake(cx);
            }))
            .child(content)
            .with_animation(
                (id, usize::from(visible)),
                Animation::new(CHROME_FADE),
                move |this, t| this.opacity(if visible { t } else { 1. - t }),
            )
            .into_any_element()
    }

    fn close_notch(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = div()
            .id("fullscreen-close")
            .flex()
            .items_center()
            .justify_center()
            .size(px(26.))
            .rounded(radius::CONTROL)
            .rounded_br(px(10.))
            .cursor_pointer()
            .hover(|s| s.bg(white(0.1)))
            .tooltip(crate::ui::tooltip(t("player.close_fullscreen")))
            .on_click(|_, _, cx| close(cx))
            .child(
                svg()
                    .path("icons/mingcute/down-line.svg")
                    .size(px(16.))
                    .text_color(white(0.7)),
            );
        self.chrome_layer(
            "fullscreen-close-notch",
            Notch::new(NotchAlign::Start)
                .tone(NotchTone::Glass)
                .child(button),
            cx,
        )
    }

    fn top_notch(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let phase = LyricsState::global(cx).read(cx).phase().clone();
        if phase == Phase::Idle {
            return None;
        }
        let status = |text: gpui::SharedString| {
            div()
                .id("lyrics-status")
                .flex()
                .items_center()
                .h(px(26.))
                .pr(px(5.))
                .whitespace_nowrap()
                .text_color(white(0.7))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.))
                        .child(
                            svg()
                                .path("icons/mingcute/music-fill.svg")
                                .size(px(16.))
                                .text_color(white(0.7)),
                        ),
                )
                .child(
                    div()
                        .text_size(theme::text::CAPTION)
                        .line_height(px(26.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(text),
                )
        };
        let mut notch = Notch::new(NotchAlign::Center).tone(NotchTone::Glass);
        if phase != Phase::Loading && LyricsNotchControls::has_controls(cx) {
            notch = notch.child(div().text_color(white(1.)).child(self.notch.clone()));
        }
        notch = match phase {
            Phase::Idle | Phase::Ready(_) => notch,
            Phase::Loading => notch.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(26.))
                    .child(
                        Spinner::new()
                            .size(px(14.))
                            .thickness(px(1.5))
                            .color(white(0.7))
                            .track(gpui::transparent_black()),
                    ),
            ),
            Phase::Instrumental => notch.child(status(
                t("player.instrumental")
                    .trim_start_matches('♪')
                    .trim_start()
                    .to_owned()
                    .into(),
            )),
            Phase::Missing => notch.child(status(t("player.no_lyrics"))),
            Phase::Failed(_) => notch.child(
                status(t("player.failed_load_lyrics"))
                    .cursor_pointer()
                    .hover(|s| s.text_color(white(1.)))
                    .on_click(|_, _, cx| {
                        LyricsState::global(cx).update(cx, |state, cx| state.reload(cx))
                    }),
            ),
        };
        let layer = self.chrome_layer("fullscreen-top-notch", notch, cx);
        Some(
            div()
                .child(layer)
                .relative()
                .with_animation(
                    "top-notch-enter",
                    Animation::new(Duration::from_millis(400))
                        .with_easing(cubic_bezier(0.32, 0.72, 0., 1.)),
                    |this, t| this.top(px(-12. * (1. - t))).opacity(t),
                )
                .into_any_element(),
        )
    }
}

fn close(cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| player.set_fullscreen(false, cx));
}

/// `FullscreenFrameGlass`: a dim 6px frame whose bottom corners curve inward.
fn frame_glass() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds: Bounds<Pixels>, (), window, _| {
            let (w, h) = (bounds.size.width, bounds.size.height);
            let at = |x: Pixels, y: Pixels| bounds.origin + point(x, y);
            let color = black(0.35);
            let (edge, corner) = (px(6.), px(18.));
            for (x, y, width, height) in [
                (px(0.), px(0.), w, edge),
                (px(0.), edge, edge, h - edge - corner),
                (w - edge, edge, edge, h - edge - corner),
                (corner, h - edge, w - corner * 2., edge),
            ] {
                window.paint_quad(fill(Bounds::new(at(x, y), size(width, height)), color));
            }
            let radii = point(px(12.), px(12.));
            for mirrored in [false, true] {
                let x = |x: f32| if mirrored { w - px(x) } else { px(x) };
                let mut path = PathBuilder::fill();
                path.move_to(at(x(0.), h - corner));
                path.line_to(at(x(6.), h - corner));
                path.arc_to(radii, px(0.), false, mirrored, at(x(18.), h - edge));
                path.line_to(at(x(18.), h));
                path.line_to(at(x(0.), h));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

impl Render for FullscreenPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layer = use_layer("fullscreen-player-layer".into(), window, cx);
        let escape: Option<EscapeHandler> = self
            .open
            .then(|| Rc::new(|_: &mut Window, cx: &mut App| close(cx)) as _);
        sync_layer(&layer, escape, cx);

        let passed = (self.toggled.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.);
        let has_track = Player::global(cx).read(cx).current_track().is_some();
        if !self.open && (passed >= 1. || !has_track) {
            self.backdrop.stop(window);
            return div().into_any_element();
        }
        if passed < 1. {
            window.request_animation_frame();
        }
        let eased = cubic_bezier(0.22, 1., 0.36, 1.)(passed);
        let hidden = if self.open { 1. - eased } else { eased };
        let height = window.viewport_size().height;

        let phase = LyricsState::global(cx).read(cx).phase().clone();
        match phase {
            Phase::Loading | Phase::Idle => {}
            Phase::Ready(_) => self.compact = false,
            _ => self.compact = true,
        }
        let compact = self.compact;
        let cover_url = Player::global(cx)
            .read(cx)
            .current_track()
            .map(|track| track.cover_url().to_owned())
            .unwrap_or_default();
        let backdrop = self
            .backdrop
            .element(&cover_url, |this| &mut this.backdrop, window, cx);
        let column = self.column(compact, window, cx);
        let lyrics = matches!(phase, Phase::Ready(_)).then(|| {
            let track = LyricsState::global(cx)
                .read(cx)
                .track()
                .map(|track| track.id.clone())
                .unwrap_or_default();
            div().size_full().child(self.lyrics.clone()).with_animation(
                gpui::SharedString::from(format!("lyrics-{track}")),
                Animation::new(Duration::from_millis(220)).with_easing(gpui::ease_in_out),
                |this, t| this.opacity(t),
            )
        });
        let notch = self.top_notch(cx);

        div()
            .id("fullscreen-player")
            .occlude()
            .absolute()
            .left_0()
            .top(height * hidden)
            .size_full()
            .overflow_hidden()
            .bg(black(1.))
            .font_family(theme::font::SANS)
            .text_color(white(1.))
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, _, cx| this.wake(cx)))
            .child(div().absolute().inset_0().bg(Colors::dark().bg_primary))
            .child(div().absolute().inset_0().child(backdrop))
            .child(div().absolute().inset_0().bg(black(0.4)))
            .child(frame_glass())
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(px(6.))
                    .right(px(6.))
                    .bottom(px(6.))
                    .flex()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(column),
                    )
                    .when(!compact, |this| {
                        this.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .relative()
                                .overflow_hidden()
                                .pl(px(8.))
                                .pr(px(24.))
                                .children(lyrics),
                        )
                    }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .children(notch),
            )
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(px(6.))
                    .child(self.close_notch(cx)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
