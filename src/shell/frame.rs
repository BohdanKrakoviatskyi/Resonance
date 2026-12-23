//! `AppFrame.tsx`: where the sleeve, header, page, rail and layers sit, and how they move.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AppContext as _, Context, DragMoveEvent, Entity, ExternalPaths,
    FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseMoveEvent,
    ParentElement as _, Pixels, PlatformInput, Render, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{
    drag::drag_area,
    header::Header,
    layers::Layers,
    outlet::Outlet,
    rail::Rail,
    toasts::{self, ImportCard},
    window_controls::{uses_native_controls, window_controls_corner},
};
use crate::{
    player::Player,
    router::{Route, Router},
    state::Modals,
    theme::{ActiveTheme as _, layout},
    util::ease,
};

const SLIDE: Duration = Duration::from_millis(280);

/// A 0..1 value easing towards open or closed over [`SLIDE`].
#[derive(Default)]
struct Slide {
    open: bool,
    from: f32,
    since: Option<Instant>,
}

impl Slide {
    /// The value now; asks for another frame while it moves.
    fn advance(&mut self, open: bool, window: &mut Window) -> f32 {
        if open != self.open {
            self.from = self.value();
            self.open = open;
            self.since = Some(Instant::now());
        }
        if self.since.is_some_and(|since| since.elapsed() < SLIDE) {
            window.request_animation_frame();
        } else {
            self.since = None;
        }
        self.value()
    }

    fn value(&self) -> f32 {
        let target = if self.open { 1. } else { 0. };
        let Some(since) = self.since else {
            return target;
        };
        let t = (since.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.);
        self.from + (target - self.from) * ease::out_quint_ui()(t)
    }
}

/// The playback facts the frame's layout depends on.
#[derive(Clone, Copy, Default, PartialEq)]
struct Playing {
    has_track: bool,
    fullscreen: bool,
}

fn playing(cx: &gpui::App) -> Playing {
    let player = Player::global(cx);
    let player = player.read(cx);
    let state = player.state();
    let has_track = player.current_track().is_some();
    Playing {
        has_track,
        fullscreen: state.fullscreen,
    }
}

/// The main window's content.
pub struct AppFrame {
    rail: Entity<Rail>,
    header: Entity<Header>,
    outlet: Entity<Outlet>,
    layers: Layers,
    /// Takes the focus from text fields, so the shortcuts work again.
    focus: FocusHandle,
    playing: Playing,
    fullscreen: Slide,
    search_was_open: bool,
    pub(super) import_card: ImportCard,
    _subscriptions: Vec<Subscription>,
}

impl AppFrame {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let modals = Modals::global(cx);
        let router = Router::global(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        let layers = Layers::new(window, cx);
        let mut subscriptions = toasts::subscribe(cx);
        subscriptions.extend([
            cx.observe(&player, |this, _, cx| this.follow_player(cx)),
            cx.observe_in(&modals, window, |this, modals, window, cx| {
                let search = modals.read(cx).search_open;
                // the keys come back to the frame when the search field goes away
                if this.search_was_open && !search {
                    window.focus(&this.focus, cx);
                }
                this.search_was_open = search;
                cx.notify();
            }),
            cx.observe(&router, |_, _, cx| cx.notify()),
            cx.observe(&layers.drawer, |_, _, cx| cx.notify()),
            // a focused element that left the tree would swallow the shortcuts
            cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)),
        ]);

        Self {
            rail: cx.new(Rail::new),
            header: cx.new(Header::new),
            outlet: cx.new(|cx| Outlet::new(window, cx)),
            layers,
            focus,
            playing: playing(cx),
            fullscreen: Slide::default(),
            search_was_open: false,
            import_card: ImportCard::default(),
            _subscriptions: subscriptions,
        }
    }

    /// The mounted search panel.
    #[cfg(test)]
    pub(crate) fn search_panel(&self) -> gpui::AnyView {
        self.layers.overlays[0].clone()
    }

    /// Re-lays the frame out when the player appears or fullscreen changes; the 4 Hz position
    /// updates change nothing here.
    fn follow_player(&mut self, cx: &mut Context<Self>) {
        let now = playing(cx);
        if now == self.playing {
            return;
        }
        let opened = now.fullscreen && !self.playing.fullscreen;
        self.playing = now;
        if now.fullscreen && !now.has_track {
            cx.defer(|cx| {
                Player::global(cx).update(cx, |player, cx| player.set_fullscreen(false, cx));
            });
        } else if opened {
            cx.defer(|cx| {
                Modals::global(cx).update(cx, |modals, cx| {
                    modals.set_right_drawer_open(false, cx);
                    modals.close_search(cx);
                });
            });
        }
        cx.notify();
    }
}

/// GPUI keeps hover off after a key press, and files dragged in from outside do not end that: the
/// drop zone would stay invisible and refuse the drop. A pointer move of our own does.
fn wake_hover(event: &DragMoveEvent<ExternalPaths>, window: &mut Window, cx: &mut gpui::App) {
    if !window.last_input_was_keyboard() {
        return;
    }
    let position = event.event.position;
    window.defer(cx, move |window, cx| {
        let moved = MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
    });
}

/// A press beside the search popup closes it.
fn close_search(_: &gpui::MouseDownEvent, _: &mut Window, cx: &mut gpui::App) {
    Modals::global(cx).update(cx, |modals, cx| {
        if modals.search_open {
            modals.close_search(cx);
        }
    });
}

impl AppFrame {
    /// The header, the page, the rail and the drawer.
    fn main_column(&mut self, width: Pixels, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let search_open = Modals::global(cx).read(cx).search_open;
        let covered = self.layers.drawer.read(cx).inset().max(layout::RAIL);
        let page = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(width - covered)
            .overflow_hidden()
            // the queue does not squeeze the page: it keeps its width and is clipped
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(width - layout::RAIL)
                    .child(self.outlet.clone()),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .flex_none()
                    .capture_any_mouse_down(close_search)
                    .child(self.header.clone()),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(page)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .child(self.rail.clone()),
                    )
                    // the page is guarded while search is open
                    .when(search_open, |area| {
                        area.child(
                            div()
                                .id("search-guard")
                                .absolute()
                                .inset_0()
                                .occlude()
                                .on_mouse_down(MouseButton::Left, close_search),
                        )
                    })
                    // it places itself at the right edge and closes itself
                    .child(self.layers.drawer.clone()),
            )
    }
}

impl Render for AppFrame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let viewport = window.viewport_size();
        let login = *Router::global(cx).read(cx).current() == Route::Login;
        let fullscreen = self.playing.fullscreen;
        let slide = self.fullscreen.advance(fullscreen, window);

        let root = div()
            .id("app-frame")
            .track_focus(&self.focus)
            .capture_key_down(|event, _, _| crate::features::shortcuts::note_key_down(event))
            .capture_any_mouse_down(|event, _, _| crate::ui::dismiss_tooltip(event.position))
            .on_drag_move::<ExternalPaths>(wake_hover)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(colors.bg_canvas)
            .text_color(colors.text_primary);

        let root = if login {
            let controls = if uses_native_controls(window) {
                None
            } else {
                Some(window_controls_corner(window, cx))
            };
            root.child(div().size_full().child(self.outlet.clone()))
                .child(
                    drag_area("login-drag", window, cx)
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(48.)),
                )
                .children(controls.map(|c| div().absolute().top(px(14.)).right(px(14.)).child(c)))
                .children(self.layers.overlays.iter().cloned())
        } else {
            let sleeve = layout::sleeve(viewport);
            let row = div()
                .flex()
                .size_full()
                .child(
                    div()
                        .flex_none()
                        .w(sleeve)
                        .h_full()
                        .capture_any_mouse_down(close_search)
                        .child(self.layers.sleeve.clone()),
                )
                .child(self.main_column(viewport.width - sleeve, cx));
            // the window can be taken by the top of the cover too
            let strip = drag_area("window-top", window, cx)
                .absolute()
                .top_0()
                .left_0()
                .w(sleeve)
                .h(px(28.));
            root.child(row)
                .child(strip)
                .when(slide > 0., |root| {
                    root.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(viewport.height * (1. - slide))
                            .h(viewport.height)
                            .overflow_hidden()
                            .bg(colors.bg_canvas)
                            .occlude()
                            .child(self.layers.fullscreen.clone()),
                    )
                })
                .children(self.layers.overlays.iter().cloned())
                .when(fullscreen && !uses_native_controls(window), |root| {
                    root.child(
                        div()
                            .absolute()
                            .top(px(14.))
                            .right(px(14.))
                            .child(window_controls_corner(window, cx)),
                    )
                })
        };

        div().size_full().child(root).with_animation(
            "app-shell-enter",
            Animation::new(Duration::from_millis(200)),
            |shell, t| shell.opacity(t),
        )
    }
}
