//! Port of `CanvasLyricsView.tsx`, `useLyricsCanvas.ts` and `canvas/lyricsCanvasRenderer.ts`:
//! the lyrics that follow the track. Untimed text is the same layout, static and scrolled by hand.

mod paint;

use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, CursorStyle, DispatchPhase, Hitbox, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    ScrollEvent, Styled as _, Subscription, Task, WeakEntity, Window, canvas, div, point, px,
};

use self::paint::{Draw, Laid};
use super::{
    model::Model,
    scroll::{Follower, Motion, max_scroll},
    store::LyricsState,
};
use crate::{
    i18n::t,
    player::{Player, PlayerStatus},
    state::{Modal, Modals},
    ui::{DropdownMenu, MenuItem},
    util::ease::cubic_bezier,
};

const FREE_SCROLL: Duration = Duration::from_millis(6_000);
const LINE_DELTA_PX: f32 = 40.;
const POLL: Duration = Duration::from_millis(50);
const FOG_TOP: f32 = 0.22;
const FOG_BOTTOM: f32 = 0.26;
const FOG_MS: f32 = 450.;

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    started: f32,
}

impl Tween {
    fn value(&self, now: f32) -> f32 {
        let t = ((now - self.started) / FOG_MS).clamp(0., 1.);
        self.from + (self.to - self.from) * cubic_bezier(0.22, 1., 0.36, 1.)(t)
    }

    fn retarget(&mut self, to: f32, now: f32) {
        if self.to != to {
            *self = Self {
                from: self.value(now),
                to,
                started: now,
            };
        }
    }

    fn moving(&self, now: f32) -> bool {
        self.from != self.to && now - self.started < FOG_MS
    }
}

/// The lyrics column of the fullscreen player. It takes the size of its parent.
pub struct LyricsView {
    model: Model,
    version: Option<u64>,
    laid: Laid,
    size: (f32, f32),
    motion: Motion,
    follower: Follower,
    following: bool,
    fog: (Tween, Tween),
    epoch: Instant,
    last_frame: f32,
    pressed: Option<Point<Pixels>>,
    menu_at: Option<Point<Pixels>>,
    free: Option<Task<()>>,
    poll: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl LyricsView {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = LyricsState::global(cx);
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&Player::global(cx), |_, _, cx| cx.notify()),
        ];
        let still = Tween {
            from: 0.,
            to: 0.,
            started: 0.,
        };
        Self {
            model: Model::default(),
            version: None,
            laid: Laid::default(),
            size: (0., 0.),
            motion: Motion::default(),
            follower: Follower::default(),
            following: true,
            fog: (still, still),
            epoch: Instant::now(),
            last_frame: 0.,
            pressed: None,
            menu_at: None,
            free: None,
            poll: None,
            _subscriptions: subscriptions,
        }
    }

    fn time_ms(&self, cx: &Context<Self>) -> i64 {
        Player::global(cx).read(cx).position_now() as i64 + self.model.shift_ms
    }

    /// Brings the model, layout and scroll up to date and returns what to paint.
    fn frame(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Draw> {
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let now = self.epoch.elapsed().as_secs_f32() * 1000.;
        let elapsed = (now - self.last_frame).clamp(0., 100.);
        self.last_frame = now;

        let state = LyricsState::global(cx);
        let version = state.read(cx).version();
        let new_text = self.version != Some(version);
        if new_text {
            self.version = Some(version);
            self.model = state.read(cx).model(cx).unwrap_or_default();
            self.following = true;
            self.free = None;
        }
        let resized = self.size != (width, height);
        if new_text || resized {
            if new_text || self.size.0 != width {
                self.laid = paint::lay_out(&self.model, width, window);
            }
            self.size = (width, height);
            if new_text {
                self.motion.jump_to(0.);
            }
            self.motion.set_max(max_scroll(&self.laid.spans, height));
            self.follower.reset();
        }

        let time = self.time_ms(cx);
        if self.following && self.model.timed {
            let jump = new_text || resized;
            if let Some((top, anchor)) =
                self.follower
                    .decide(&self.model.lines, &self.laid.spans, time, height)
            {
                if jump {
                    self.motion.jump_to(top);
                } else {
                    self.motion.glide_to(top, anchor, now);
                }
            }
        }
        self.motion.step(now, elapsed);
        let top = if self.motion.at_top() { 0. } else { FOG_TOP };
        let bottom = if self.motion.at_bottom() {
            0.
        } else {
            FOG_BOTTOM
        };
        self.fog.0.retarget(top, now);
        self.fog.1.retarget(bottom, now);

        let fog = (
            self.fog.0.value(now) * height,
            self.fog.1.value(now) * height,
        );
        let (draws, animating) = paint::draws(
            &self.model,
            &self.laid,
            &self.motion,
            (width, height),
            fog,
            time,
            now,
        );

        let playing = Player::global(cx).read(cx).state().status == PlayerStatus::Playing;
        self.poll = None;
        if self.motion.is_moving()
            || self.fog.0.moving(now)
            || self.fog.1.moving(now)
            || (animating && playing)
        {
            window.request_animation_frame();
        } else if playing && self.model.timed {
            self.poll = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(POLL).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            }));
        }
        draws
    }

    fn wheel(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.following = false;
        self.motion.wheel(delta);
        self.free = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FREE_SCROLL).await;
            this.update(cx, |this, cx| this.follow(cx)).ok();
        }));
        cx.notify();
    }

    /// Back to the sung line.
    fn follow(&mut self, cx: &mut Context<Self>) {
        self.following = true;
        self.follower.reset();
        self.free = None;
        cx.notify();
    }

    /// The start of the line under `y`, if a click there seeks.
    fn line_start_at(&self, y: f32) -> Option<u64> {
        if !self.model.timed {
            return None;
        }
        let at = y + self.motion.position;
        let index = self
            .laid
            .spans
            .iter()
            .position(|span| at >= span.top && at < span.top + span.height)?;
        Some(self.model.lines.get(index)?.start_ms as u64)
    }

    fn click(&mut self, y: f32, cx: &mut Context<Self>) {
        let Some(start) = self.line_start_at(y) else {
            return;
        };
        Player::global(cx).update(cx, |player, cx| player.seek(start, cx));
        self.follow(cx);
    }
}

fn listen(
    view: WeakEntity<LyricsView>,
    bounds: Bounds<Pixels>,
    hitbox: Hitbox,
    window: &mut Window,
) {
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                return;
            }
            let delta = event.delta.pixel_delta(px(LINE_DELTA_PX)).y;
            view.update(cx, |view, cx| view.wheel(-f32::from(delta), cx))
                .ok();
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                return;
            }
            view.update(cx, |view, cx| match event.button {
                MouseButton::Left => view.pressed = Some(event.position),
                MouseButton::Right => {
                    view.menu_at = Some(event.position);
                    cx.notify();
                }
                _ => {}
            })
            .ok();
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            let hovered = hitbox.is_hovered(window);
            view.update(cx, |view, cx| {
                let Some(down) = view.pressed.take() else {
                    return;
                };
                let moved = event.position - down;
                if hovered && f32::from(moved.x).hypot(f32::from(moved.y)) <= 6. {
                    view.click(f32::from(event.position.y - bounds.origin.y), cx);
                }
            })
            .ok();
        }
    });
    window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
            // the cursor is chosen while painting
            view.update(cx, |_, cx| cx.notify()).ok();
        }
    });
}

impl Render for LyricsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let track = LyricsState::global(cx).read(cx).track().cloned();
        let lines = canvas(
            {
                let view = view.clone();
                move |bounds, window, cx| {
                    let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                    let draws = view.update(cx, |view, cx| view.frame(bounds, window, cx));
                    (hitbox, draws)
                }
            },
            move |bounds, (hitbox, draws), window, cx| {
                let mouse = window.mouse_position();
                let clickable = view
                    .read(cx)
                    .line_start_at(f32::from(mouse.y - bounds.origin.y))
                    .is_some();
                if clickable {
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                }
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    for draw in &draws {
                        draw.paint(point(bounds.origin.x, bounds.origin.y), window, cx);
                    }
                });
                listen(view.downgrade(), bounds, hitbox, window);
            },
        )
        .size_full();
        let menu = track.map(|track| {
            let weak = cx.entity().downgrade();
            DropdownMenu::new("lyrics-report-menu")
                .open(self.menu_at.is_some())
                .position(self.menu_at)
                .on_open_change(move |open, _, cx| {
                    if !open {
                        weak.update(cx, |view, cx| {
                            view.menu_at = None;
                            cx.notify();
                        })
                        .ok();
                    }
                })
                .items([
                    MenuItem::new("search-lyrics", t("lyrics_search.title"))
                        .icon("icons/mingcute/search2-line.svg")
                        .on_click({
                            let track = track.clone();
                            move |_, cx| {
                                Modals::global(cx).update(cx, |modals, cx| {
                                    modals.show(Modal::LyricsSearch(track.clone()), cx)
                                });
                            }
                        }),
                    MenuItem::new("report-lyrics", t("player.report_lyrics.title"))
                        .icon("icons/mingcute/flag1-line.svg")
                        .on_click(move |_, cx| {
                            Modals::global(cx).update(cx, |modals, cx| {
                                modals.show(Modal::LyricsReport(track.clone()), cx)
                            });
                        }),
                ])
        });
        div().relative().size_full().child(lines).children(menu)
    }
}
