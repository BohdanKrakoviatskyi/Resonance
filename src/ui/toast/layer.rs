//! Draws the deck: three stacked cards, their springs, swipe and leaving animation.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, CursorStyle, ElementId, Entity, FontWeight,
    Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render,
    SharedString, Size, SpringConfig, SpringState, Subscription, Window, anchored, canvas,
    deferred, div, img, point, prelude::*, px, size, svg,
};

use super::{Toast, ToastStore, ToastVariant, store};
use crate::{
    theme::{self, ActiveTheme, radius},
    ui::{arc, stroke_glyph},
};

const TOP: f32 = 44.;
const PRIORITY: usize = 10_000;
const VISIBLE: usize = 3;
const LEAVE: Duration = Duration::from_millis(180);
const SWIPE_DISMISS_OFFSET_Y: f32 = -12.;
const SWIPE_DISMISS_VELOCITY_Y: f32 = -120.;

/// Where a card of a given depth rests: offset, scale, opacity.
fn rest(index: usize, in_settings: bool) -> (f32, f32, f32) {
    let shift = if in_settings { -19. } else { 0. };
    let (y, scale, opacity) = match index {
        0 => (0., 1., 1.),
        1 => (8., 0.96, 0.95),
        _ => (15., 0.92, 0.75),
    };
    (y + shift, scale, opacity)
}

struct Card {
    toast: Toast,
    index: usize,
    y: SpringState,
    scale: SpringState,
    opacity: SpringState,
}

struct Leaving {
    card: Card,
    since: Instant,
}

struct Swipe {
    id: SharedString,
    start: Pixels,
    offset: f32,
    velocity: f32,
    at: Instant,
    moved: bool,
}

/// The overlay that shows toasts. Create one and keep it as a child of the window's root view.
pub struct ToastLayer {
    store: Entity<ToastStore>,
    cards: Vec<Card>,
    leaving: Vec<Leaving>,
    swipe: Option<Swipe>,
    /// The press that just ended dragged the card: its click does not count.
    dragged: bool,
    active: Size<Pixels>,
    stepped: Instant,
    _observe: Subscription,
}

impl ToastLayer {
    /// The layer over the shared toast store.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = store(cx);
        let observe = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            cards: Vec::new(),
            leaving: Vec::new(),
            swipe: None,
            dragged: false,
            active: size(px(0.), px(0.)),
            stepped: Instant::now(),
            _observe: observe,
        }
    }

    /// Moves the springs towards the store's deck; true while something is still moving.
    fn advance(&mut self, cx: &App) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.stepped).as_secs_f32().min(0.05);
        self.stepped = now;
        let spring = SpringConfig::new(480., 38., 0.8);
        let toasts: Vec<Toast> = self
            .store
            .read(cx)
            .toasts
            .iter()
            .take(VISIBLE)
            .cloned()
            .collect();

        let mut previous: HashMap<SharedString, Card> = self
            .cards
            .drain(..)
            .map(|card| (card.toast.id.clone(), card))
            .collect();
        let mut moving = false;
        for (index, toast) in toasts.into_iter().enumerate() {
            let (y, scale, opacity) = rest(index, toast.in_settings);
            let still = |position: f32| SpringState {
                position,
                velocity: 0.,
            };
            self.leaving.retain(|l| l.card.toast.id != toast.id);
            let mut card = match previous.remove(&toast.id) {
                Some(card) => Card {
                    toast,
                    index,
                    ..card
                },
                None => Card {
                    index,
                    y: still(if index == 0 { y - 20. } else { y }),
                    scale: still(if index == 0 { 0.95 } else { scale }),
                    opacity: still(0.),
                    toast,
                },
            };
            card.scale = spring.step(card.scale, scale, elapsed);
            card.opacity = spring.step(card.opacity, opacity, elapsed);
            match &self.swipe {
                Some(swipe) if swipe.id == card.toast.id => {
                    let elastic = if swipe.offset < 0. { 0.85 } else { 0.08 };
                    card.y = still(y + swipe.offset * elastic);
                }
                _ => card.y = spring.step(card.y, y, elapsed),
            }
            moving |= !spring.is_settled(card.y, y, 0.05)
                || !spring.is_settled(card.opacity, opacity, 0.005)
                || !spring.is_settled(card.scale, scale, 0.001);
            self.cards.push(card);
        }
        self.leaving.extend(
            previous
                .into_values()
                .map(|card| Leaving { card, since: now }),
        );
        self.leaving.retain(|l| now.duration_since(l.since) < LEAVE);
        moving || !self.leaving.is_empty()
    }

    fn close(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let removed = self.store.update(cx, |store, cx| {
            store.set_hovered(false, cx);
            store.remove(id, cx)
        });
        if let Some(on_dismiss) = removed.and_then(|t| t.options.on_dismiss) {
            window.defer(cx, move |_, cx| on_dismiss(cx));
        }
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.store
            .update(cx, |store, cx| store.set_hovered(hovered, cx));
    }

    fn drag_to(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let Some(swipe) = &mut self.swipe else { return };
        let offset = f32::from(y - swipe.start);
        let now = Instant::now();
        let elapsed = now.duration_since(swipe.at).as_secs_f32().max(0.001);
        swipe.velocity = (offset - swipe.offset) / elapsed;
        swipe.offset = offset;
        swipe.at = now;
        swipe.moved |= offset.abs() > 3.;
        cx.notify();
    }

    fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(swipe) = self.swipe.take() else {
            return;
        };
        self.dragged = swipe.moved;
        let fast = swipe.at.elapsed() < Duration::from_millis(100)
            && swipe.velocity < SWIPE_DISMISS_VELOCITY_Y;
        if swipe.moved && (swipe.offset < SWIPE_DISMISS_OFFSET_Y || fast) {
            self.close(&swipe.id, window, cx);
        }
        cx.notify();
    }

    fn card(
        &self,
        card: &Card,
        live: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let toast = &card.toast;
        let top = live && card.index == 0;
        let colors = cx.colors().clone();
        let options = &toast.options;
        let clickable = options.on_click.is_some();
        let description = options.description.clone();

        let icon: AnyElement = if let Some(custom) = options.icon.clone() {
            custom(window, cx)
        } else if let Some(cover) = options.cover.clone() {
            img(cover)
                .size(px(20.))
                .rounded(radius::XS)
                .into_any_element()
        } else {
            variant_icon(toast.variant, colors.text_tertiary)
        };
        let actor = [
            div().flex().flex_shrink_0().child(icon),
            div()
                .min_w_0()
                .max_w(px(if description.is_some() { 220. } else { 380. }))
                .truncate()
                .text_color(colors.text_primary)
                .font_weight(FontWeight::SEMIBOLD)
                .child(toast.text.clone()),
        ];
        let actor: AnyElement = match options.on_click.clone() {
            Some(on_click) => {
                let hover = colors.border_alpha_14;
                div()
                    .id("toast-actor")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(28.))
                    .min_w_0()
                    .pl(px(6.))
                    .pr(px(10.))
                    .rounded(radius::LG)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !this.dragged {
                            let on_click = on_click.clone();
                            window.defer(cx, move |window, cx| on_click(window, cx));
                        }
                    }))
                    .children(actor)
                    .into_any_element()
            }
            None => div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .children(actor)
                .into_any_element(),
        };

        let body = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.))
            .child(actor)
            .children(description.map(|description| {
                let muted = |child: SharedString| {
                    div()
                        .relative()
                        .top(px(1.))
                        .text_size(px(13.5))
                        .line_height(px(15.625))
                        .text_color(colors.text_tertiary)
                        .child(child)
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .child(muted("·".into()).flex_shrink_0())
                    .child(muted(description).min_w_0().max_w(px(260.)).truncate())
            }));

        let action = options.action.clone().map(|action| {
            let id = toast.id.clone();
            let (bg, hover) = (colors.border_alpha_14, colors.border_alpha_33);
            div()
                .id("toast-action")
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .h(px(28.))
                .px(px(10.))
                .rounded(radius::LG)
                .text_size(px(13.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .bg(bg)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let (run, id) = (action.on_click.clone(), id.clone());
                    if this.dragged {
                        return;
                    }
                    let view = cx.entity();
                    window.defer(cx, move |window, cx| {
                        run(window, cx);
                        view.update(cx, |this, cx| this.close(&id, window, cx));
                    });
                }))
                .children(action.icon.clone().map(|path| {
                    svg()
                        .path(path)
                        .size(px(14.))
                        .text_color(colors.text_primary)
                }))
                .child(action.label.clone())
        });

        let id = ElementId::Name(toast.id.clone());
        let mut shell = div()
            .id(id)
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .min_h(px(38.))
            .py(px(5.))
            .pl(px(if clickable { 5. } else { 12. }))
            .pr(px(if action.is_some() { 5. } else { 12. }))
            .max_w(px(520.).min(window.viewport_size().width - px(32.)))
            .rounded(radius::ITEM)
            .bg(colors.bg_elevated)
            .font_family(theme::font::SANS)
            .text_size(theme::text::BODY)
            .line_height(px(16.25))
            .opacity(card.opacity.position.clamp(0., 1.));

        if card.index > 0 && self.active.width > px(0.) {
            let scale = card.scale.position;
            shell = shell
                .w(self.active.width * scale)
                .h(self.active.height * scale)
                .min_h_0()
                .overflow_hidden();
        }
        if top {
            let view = cx.entity();
            let measure = canvas(
                move |bounds, _, cx| {
                    view.update(cx, |this, cx| {
                        if this.active != bounds.size {
                            this.active = bounds.size;
                            cx.notify();
                        }
                    });
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();
            let id = toast.id.clone();
            let cursor = match (&self.swipe, clickable) {
                (Some(_), _) => CursorStyle::ClosedHand,
                (None, true) => CursorStyle::Arrow,
                (None, false) => CursorStyle::OpenHand,
            };
            shell = shell
                .occlude()
                .cursor(cursor)
                .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                    if this.swipe.is_none() {
                        this.set_hovered(*inside, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        this.dragged = false;
                        this.swipe = Some(Swipe {
                            id: id.clone(),
                            start: event.position.y,
                            offset: 0.,
                            velocity: 0.,
                            at: Instant::now(),
                            moved: false,
                        });
                        this.set_hovered(true, cx);
                    }),
                )
                .child(measure);
        }
        shell.child(body).children(action).into_any_element()
    }
}

/// The 16px mark of a variant in its own color.
fn variant_icon(variant: ToastVariant, muted: Hsla) -> AnyElement {
    let size = px(16.);
    match variant {
        ToastVariant::Success | ToastVariant::Checkmark => {
            stroke_glyph(size, 24., 2.5, gpui::rgb(0x34a853).into(), |path, map| {
                path.move_to(map(20., 6.));
                path.line_to(map(9., 17.));
                path.line_to(map(4., 12.));
            })
            .into_any_element()
        }
        ToastVariant::Error => {
            stroke_glyph(size, 24., 2.5, gpui::rgb(0xea4335).into(), |path, map| {
                path.move_to(map(18., 6.));
                path.line_to(map(6., 18.));
                path.move_to(map(6., 6.));
                path.line_to(map(18., 18.));
            })
            .into_any_element()
        }
        ToastVariant::Loading | ToastVariant::Loader => {
            let blue: Hsla = gpui::rgb(0x4285f4).into();
            div()
                .size(size)
                .with_animation(
                    "toast-spin",
                    Animation::new(Duration::from_secs(1)).repeat(),
                    move |this, turn| {
                        this.relative()
                            .child(stroke_glyph(
                                size,
                                24.,
                                3.,
                                blue.opacity(0.25),
                                |path, map| arc(path, map, 12., 10., 0., 1.),
                            ))
                            .child(div().absolute().top_0().left_0().child(stroke_glyph(
                                size,
                                24.,
                                4.,
                                blue.opacity(0.75),
                                move |path, map| {
                                    arc(path, map, 12., 10., turn + 0.75, turn + 1.);
                                },
                            )))
                    },
                )
                .into_any_element()
        }
        ToastVariant::Info => div()
            .relative()
            .size(size)
            .child(stroke_glyph(size, 24., 2., muted, |path, map| {
                arc(path, map, 12., 9., 0., 1.);
            }))
            .child(div().absolute().top_0().left_0().child(stroke_glyph(
                size,
                24.,
                2.2,
                muted,
                |path, map| {
                    path.move_to(map(12., 11.));
                    path.line_to(map(12., 16.));
                    path.move_to(map(12., 7.7));
                    path.line_to(map(12., 7.9));
                },
            )))
            .into_any_element(),
    }
}

impl Render for ToastLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.advance(cx) {
            window.request_animation_frame();
        }
        if self.cards.is_empty() && self.leaving.is_empty() {
            return div().into_any_element();
        }
        let width = window.viewport_size().width;

        let row = |y: f32, child: AnyElement| {
            div()
                .absolute()
                .top(px(TOP + y))
                .left_0()
                .w(width)
                .flex()
                .justify_center()
                .child(child)
        };
        let mut rows = Vec::new();
        for leaving in &self.leaving {
            let t = (leaving.since.elapsed().as_secs_f32() / LEAVE.as_secs_f32()).min(1.);
            let eased = t * t;
            let from = &leaving.card;
            let (shift, _, _) = rest(0, from.toast.in_settings);
            let still = |position: f32| SpringState {
                position,
                velocity: 0.,
            };
            let card = Card {
                toast: from.toast.clone(),
                index: from.index,
                y: still(from.y.position + (shift - 48. - from.y.position) * eased),
                scale: still(from.scale.position + (0.92 - from.scale.position) * eased),
                opacity: still(from.opacity.position * (1. - eased)),
            };
            let element = self.card(&card, false, window, cx);
            rows.push(row(card.y.position, element));
        }
        // the back of the deck first, so the newest card is on top
        for card in self.cards.iter().rev() {
            let lift = if card.index > 0 {
                // cards shrink towards their bottom edge
                f32::from(self.active.height) * (1. - card.scale.position)
            } else {
                0.
            };
            let element = self.card(card, true, window, cx);
            rows.push(row(card.y.position + lift, element));
        }

        let view = cx.entity();
        let pointer = canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let moved = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() || moved.read(cx).swipe.is_none() {
                        return;
                    }
                    moved.update(cx, |this, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            this.drag_to(event.position.y, cx);
                        } else {
                            this.release(window, cx);
                        }
                    });
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase.bubble() && view.read(cx).swipe.is_some() {
                        view.update(cx, |this, cx| this.release(window, cx));
                    }
                });
            },
        );

        deferred(
            anchored().position(point(px(0.), px(0.))).child(
                div()
                    .relative()
                    .w(width)
                    .h(px(0.))
                    .child(pointer)
                    .children(rows),
            ),
        )
        .with_priority(PRIORITY)
        .into_any_element()
    }
}
