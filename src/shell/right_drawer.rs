//! Port of `RightDrawer.tsx`: the play queue beside the page.
//!
//! Listening rooms (`QueueRoomCard`, `RoomMembersModal`) live on the original app's server, so no room card
//! is shown, as for a signed-out user of the original.

mod header;
mod queue;

use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, DispatchPhase, Entity, IntoElement, MouseDownEvent, Pixels, Render,
    Subscription, Window, canvas, div, prelude::*, px,
};

use self::queue::QueueState;
use crate::{
    player::Player,
    state::Modals,
    theme::{layout, radius},
    util::ease,
};

/// How far the drawer travels, and how much of the page it covers: its width and the shell gap.
const TRAVEL: f32 = 446.;
const SLIDE: Duration = Duration::from_millis(280);

/// The slide of the drawer between hidden (0) and shown (1).
#[derive(Clone, Copy)]
struct Slide {
    from: f32,
    to: f32,
    started: Option<Instant>,
}

impl Slide {
    fn value(&self) -> f32 {
        let Some(started) = self.started else {
            return self.to;
        };
        let t = (started.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.);
        self.from + (self.to - self.from) * ease::out_quint_ui()(t)
    }

    fn running(&self) -> bool {
        self.started
            .is_some_and(|started| started.elapsed() < SLIDE)
    }
}

/// The queue drawer. It places itself at the right edge of its parent and renders nothing while
/// closed.
pub struct RightDrawer {
    slide: Slide,
    queue: QueueState,
    _subscriptions: Vec<Subscription>,
}

impl RightDrawer {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modals = Modals::global(cx);
        let player = Player::global(cx);
        let subscriptions = vec![
            cx.observe(&modals, |this, _, cx| this.sync(cx)),
            cx.observe(&player, |this, player, cx| this.on_player(&player, cx)),
        ];
        let shown = if Self::wanted(cx) { 1. } else { 0. };
        let mut this = Self {
            slide: Slide {
                from: shown,
                to: shown,
                started: None,
            },
            queue: QueueState::default(),
            _subscriptions: subscriptions,
        };
        if shown > 0. {
            this.queue.mount(cx);
        }
        this
    }

    /// How many pixels of the page's right side the drawer covers now; the shell clips the page
    /// by this much.
    pub fn inset(&self) -> Pixels {
        px(TRAVEL * self.slide.value())
    }

    /// Open, and neither search nor the fullscreen player is over it.
    fn wanted(cx: &Context<Self>) -> bool {
        let modals = Modals::global(cx).read(cx);
        modals.right_drawer_open
            && !modals.search_open
            && !Player::global(cx).read(cx).state().fullscreen
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let target = if Self::wanted(cx) { 1. } else { 0. };
        if target == self.slide.to {
            return;
        }
        let from = self.slide.value();
        if target > 0. {
            if from == 0. {
                self.queue.mount(cx);
            }
        } else {
            self.queue.release_drag();
        }
        self.slide = Slide {
            from,
            to: target,
            started: Some(Instant::now()),
        };
        cx.notify();
    }

    fn on_player(&mut self, player: &Entity<Player>, cx: &mut Context<Self>) {
        // the fullscreen player closes the queue for good, search only hides it
        if player.read(cx).state().fullscreen && Modals::global(cx).read(cx).right_drawer_open {
            Modals::global(cx).update(cx, |modals, cx| modals.set_right_drawer_open(false, cx));
        }
        self.sync(cx);
        if self.slide.value() > 0. {
            self.follow_current(cx);
            cx.notify();
        }
    }

    /// A press on the page closes the drawer; the sidebar, the player, the window's top edge,
    /// dialogs and toasts do not.
    fn closes_on(event: &MouseDownEvent, drawer: Bounds<Pixels>, window: &Window) -> bool {
        let at = event.position;
        let sidebar = layout::WINDOW_PADDING + layout::SIDEBAR;
        let toast = (at.x - window.viewport_size().width / 2.).abs() < px(220.) && at.y < px(160.);
        at.x < drawer.left() && at.x > sidebar && at.y > px(32.) && at.y < drawer.bottom() && !toast
    }

    fn outside_press() -> impl IntoElement {
        canvas(
            |_, _, _| (),
            |bounds, (), window, _| {
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || !Self::closes_on(event, bounds, window) {
                        return;
                    }
                    let modals = Modals::global(cx);
                    let state = modals.read(cx);
                    if state.right_drawer_open && state.open.is_none() && !state.settings_open {
                        modals.update(cx, |modals, cx| modals.set_right_drawer_open(false, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}

impl Render for RightDrawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.slide.value();
        if self.slide.running() {
            window.request_animation_frame();
        }
        if shown <= 0. && !self.slide.running() {
            return div().into_any_element();
        }
        div()
            .id("right-drawer")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(-TRAVEL * (1. - shown)))
            .w(layout::RIGHT_DRAWER)
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(radius::XL2)
            .child(Self::outside_press())
            .child(header::queue_header(cx))
            .child(self.queue_area(window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{AppContext as _, point, px};

    use super::RightDrawer;
    use crate::{
        models::{Cover, Track, TrackArtist},
        player::Player,
        snapshot::Snapshot,
        state::Modals,
        theme::ThemeMode,
    };

    fn seed(tracks: usize) {
        let dir = std::env::temp_dir().join(format!("resonance-snapshot-{}", std::process::id()));
        // SAFETY: snapshots run with --test-threads=1.
        unsafe { std::env::set_var("RESONANCE_DATA_DIR", &dir) };
        let queue: Vec<Track> = (0..tracks)
            .map(|i| Track {
                id: format!("id{i}"),
                title: format!("Track number {i}"),
                artists: vec![TrackArtist {
                    id: None,
                    name: "Artist".into(),
                }],
                cover: Some(Cover::default()),
                duration_ms: 200_000,
                ..Track::default()
            })
            .collect();
        crate::storage::save(
            "resonance_player_session_v2",
            &serde_json::json!({ "queue": queue, "currentIndex": 9, "shuffle": true }),
        );
    }

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_drawer() {
        for (tracks, mode, name) in [
            (30, ThemeMode::Dark, "drawer-dark"),
            (30, ThemeMode::Light, "drawer-light"),
            (0, ThemeMode::Dark, "drawer-empty"),
        ] {
            seed(tracks);
            let mut shot = Snapshot::open(440., 640., mode, |window, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.set_right_drawer_open(true, cx));
                cx.new(|cx| RightDrawer::new(window, cx))
            });
            shot.settle(Duration::from_secs(1));
            shot.save(name);
        }
    }

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_drawer_gestures() {
        seed(30);
        let mut view = None;
        let mut shot = Snapshot::open(440., 640., ThemeMode::Dark, |window, cx| {
            Modals::global(cx).update(cx, |modals, cx| modals.set_right_drawer_open(true, cx));
            let drawer = cx.new(|cx| RightDrawer::new(window, cx));
            view = Some(drawer.clone());
            drawer
        });
        let view = view.expect("the drawer is built");
        shot.settle(Duration::from_secs(1));
        let titles = |shot: &mut Snapshot| {
            shot.update(|_, cx| {
                let queue = &Player::global(cx).read(cx).state().queue;
                queue.iter().map(|t| t.id.clone()).collect::<Vec<_>>()
            })
        };

        // row 9 is centered: take it two slots down
        shot.update(|_, cx| {
            view.update(cx, |this, cx| {
                this.grab(9, point(px(100.), px(345.)), cx);
                this.drag_to(point(px(130.), px(485.)), cx);
            })
        });
        shot.settle(Duration::from_millis(500));
        shot.save("drawer-drag");
        shot.update(|_, cx| view.update(cx, |this, cx| this.drop_row(cx)));
        assert_eq!(titles(&mut shot)[9..12], ["id10", "id11", "id9"]);

        shot.update(|_, cx| view.update(cx, |this, cx| this.remove(12, cx)));
        shot.settle(Duration::from_millis(800));
        let after = titles(&mut shot);
        assert_eq!((after.len(), after[12].as_str()), (29, "id13"));
    }
}
