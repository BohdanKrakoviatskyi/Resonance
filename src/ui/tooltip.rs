//! Port of `Tooltip.tsx`, `GlobalTooltip.tsx` and `CursorFloat.tsx`: a bubble that trails the
//! pointer, up and to its left.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, AnyView, App, AppContext, Bounds, Context,
    DispatchPhase, ElementId, FontWeight, Hsla, IntoElement, MouseMoveEvent, PathBuilder, Pixels,
    Point, Render, SharedString, Size, SpringConfig, SpringState, Window, anchored, canvas, div,
    point, prelude::*, px, size,
};

use crate::theme::{self, ActiveTheme};

/// Hover time before a tooltip of the whole app (`title` attributes) shows.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(250);

const MARGIN: f32 = 8.;
/// The arrow sits this far in from the box's corner, its tip over the pointer.
const ARROW_INSET: f32 = 14.;
const GAP_ABOVE: f32 = 12.;
const GAP_BELOW: f32 = 24.;

thread_local! {
    static PRESSED_AT: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
}

/// A click closes the tooltip until the pointer moves on; the window reports every press here.
pub fn dismiss_tooltip(at: Point<Pixels>) {
    PRESSED_AT.set(Some(at));
}

fn dismissed(pointer: Point<Pixels>) -> bool {
    let near = |at: Point<Pixels>| {
        (f32::from(at.x) - f32::from(pointer.x)).abs() < 4.
            && (f32::from(at.y) - f32::from(pointer.y)).abs() < 4.
    };
    let hidden = PRESSED_AT.get().is_some_and(near);
    if !hidden {
        PRESSED_AT.set(None);
    }
    hidden
}

/// Where a bubble goes next to the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatPlacement {
    /// Top left corner of the bubble.
    pub origin: Point<Pixels>,
    /// The bubble did not fit to the left and grows to the right of the pointer.
    pub right: bool,
    /// The bubble did not fit above and sits below the pointer.
    pub below: bool,
}

/// Up and to the left of `at`; flipped where the window has no room, and clamped into it.
pub fn float_placement(
    at: Point<Pixels>,
    bubble: Size<Pixels>,
    viewport: Size<Pixels>,
) -> FloatPlacement {
    let (x, y) = (f32::from(at.x), f32::from(at.y));
    let (width, height) = (f32::from(bubble.width), f32::from(bubble.height));
    let mut left = x + ARROW_INSET - width;
    let right = left < MARGIN;
    if right {
        left = x - ARROW_INSET;
    }
    let mut top = y - GAP_ABOVE - height;
    let below = top < MARGIN;
    if below {
        top = y + GAP_BELOW;
    }
    let clamp = |value: f32, space: f32| value.max(MARGIN).min(space - MARGIN).round();
    FloatPlacement {
        origin: point(
            px(clamp(left, f32::from(viewport.width) - width)),
            px(clamp(top, f32::from(viewport.height) - height)),
        ),
        right,
        below,
    }
}

/// The 12x6 triangle of a bubble, drawn outside it: pointing down, or up when `below`.
fn arrow(placement: FloatPlacement, fill: Hsla, stroke: Option<Hsla>) -> impl IntoElement {
    let below = placement.below;
    let paint = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let at = |x: f32, y: f32| {
                let y = if below { y } else { 6. - y };
                bounds.origin + point(px(x), px(y))
            };
            let outline = |builder: &mut PathBuilder, left: f32, peak: f32| {
                builder.move_to(at(left, 6.));
                builder.line_to(at(5.1 + left * 0.15, peak));
                builder.curve_to(at(6.9 - left * 0.15, peak), at(6., peak - 0.5));
                builder.line_to(at(12. - left, 6.));
            };
            let mut body = PathBuilder::fill();
            outline(&mut body, 0., 0.9);
            body.close();
            if let Ok(path) = body.build() {
                window.paint_path(path, fill);
            }
            if let Some(stroke) = stroke {
                let mut border = PathBuilder::stroke(px(1.));
                outline(&mut border, 0.7, 1.5);
                if let Ok(path) = border.build() {
                    window.paint_path(path, stroke);
                }
            }
        },
    )
    .size_full();

    let holder = div().absolute().w(px(12.)).h(px(6.)).child(paint);
    let holder = if placement.right {
        holder.left(px(8.))
    } else {
        holder.right(px(8.))
    };
    if below {
        holder.top(px(-6.))
    } else {
        holder.bottom(px(-6.))
    }
}

type Content = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
enum Kind {
    /// `GlobalTooltip`: the small white/charcoal pill.
    Pill(SharedString),
    /// `Tooltip`: the bordered elevated box.
    Box { content: Content, multiline: bool },
}

struct TooltipView {
    kind: Kind,
    position: Option<(SpringState, SpringState)>,
    bubble: Size<Pixels>,
    stepped: Instant,
    /// Nothing was moving at the last render, so the time since then does not count.
    resting: bool,
}

impl TooltipView {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            position: None,
            bubble: size(px(0.), px(0.)),
            stepped: Instant::now(),
            resting: false,
        }
    }
}

impl Render for TooltipView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let measured = self.bubble.width > px(0.) && !dismissed(window.mouse_position());
        let placement =
            float_placement(window.mouse_position(), self.bubble, window.viewport_size());
        let target = (f32::from(placement.origin.x), f32::from(placement.origin.y));
        let spring = SpringConfig::new(520., 40., 0.5);
        let elapsed = if self.resting {
            1. / 60.
        } else {
            self.stepped.elapsed().as_secs_f32().min(0.05)
        };
        self.stepped = Instant::now();
        let rest = |position: f32| SpringState {
            position,
            velocity: 0.,
        };
        let (mut x, mut y) = match self.position {
            Some((x, y)) if measured => (
                spring.step(x, target.0, elapsed),
                spring.step(y, target.1, elapsed),
            ),
            _ => (rest(target.0), rest(target.1)),
        };
        self.resting = !measured
            || (spring.is_settled(x, target.0, 0.5) && spring.is_settled(y, target.1, 0.5));
        if self.resting {
            (x, y) = (rest(target.0), rest(target.1));
        } else {
            // frames only while the bubble glides; a resting or hidden one costs nothing
            window.request_animation_frame();
        }
        if measured {
            self.position = Some((x, y));
        }

        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let view = cx.entity();
        let id = view.entity_id();
        let measure = canvas(
            move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    if this.bubble != bounds.size {
                        this.bubble = bounds.size;
                        cx.notify();
                    }
                });
            },
            // the pointer moving is what wakes a resting tooltip
            move |_, _, window, _| {
                window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        cx.notify(id);
                    }
                });
            },
        )
        .absolute()
        .size_full();

        let bubble = match self.kind.clone() {
            Kind::Pill(text) => {
                let fill: Hsla = if dark {
                    gpui::rgb(0x1c1c1f).into()
                } else {
                    theme::white(1.)
                };
                let ink: Hsla = if dark {
                    theme::white(1.)
                } else {
                    gpui::rgb(0x18181b).into()
                };
                div()
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(crate::theme::radius::XS)
                    .bg(fill)
                    .shadow(theme::shadow(8., 20., if dark { 0.5 } else { 0.12 }))
                    .text_size(theme::text::CAPTION)
                    .line_height(px(15.))
                    .text_color(ink)
                    .whitespace_nowrap()
                    .child(text)
                    .child(arrow(placement, fill, None))
            }
            Kind::Box { content, multiline } => {
                let body = div()
                    .px(px(12.))
                    .rounded(crate::theme::radius::XS)
                    .border_1()
                    .border_color(colors.border_primary)
                    .bg(colors.bg_elevated)
                    .text_size(theme::text::BODY)
                    .text_color(colors.text_primary);
                let body = if multiline {
                    body.py(px(8.))
                        .min_w(px(180.))
                        .max_w(px(240.))
                        .line_height(px(17.875))
                } else {
                    body.h(px(30.))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .line_height(px(13.))
                };
                body.child(content(window, cx)).child(arrow(
                    placement,
                    colors.bg_elevated,
                    Some(colors.border_primary),
                ))
            }
        };

        let origin = point(px(x.position.round()), px(y.position.round()));
        anchored().position(origin).anchor(Anchor::TopLeft).child(
            div()
                .relative()
                .flex()
                .font_family(theme::font::SANS)
                .font_weight(FontWeight::MEDIUM)
                .child(bubble)
                .child(measure)
                .with_animation(
                    ElementId::Name("tooltip-fade".into()),
                    Animation::new(Duration::from_millis(140)),
                    move |this, t| this.opacity(if measured { t } else { 0. }),
                ),
        )
    }
}

fn builder(kind: Kind) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| cx.new(|_| TooltipView::new(kind.clone())).into()
}

/// The app-wide tooltip for `.tooltip(…)`: a small pill that follows the pointer.
pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    builder(Kind::Pill(text.into()))
}

/// The bordered tooltip of `Tooltip.tsx`; `multiline` wraps long text.
pub fn tooltip_box(
    text: impl Into<SharedString>,
    multiline: bool,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    builder(Kind::Box {
        content: Rc::new(move |_, _| text.clone().into_any_element()),
        multiline,
    })
}

/// The bordered tooltip around any content.
pub fn tooltip_element(
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    builder(Kind::Box {
        content: Rc::new(content),
        multiline: false,
    })
}

/// `.tip(text)`: the app-wide tooltip with its own delay.
pub trait TooltipExt: StatefulInteractiveElement {
    /// Shows `text` after the pointer rests on the element.
    fn tip(self, text: impl Into<SharedString>) -> Self {
        self.tooltip(tooltip(text))
            .tooltip_show_delay(TOOLTIP_DELAY)
    }
}

impl<E: StatefulInteractiveElement> TooltipExt for E {}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{TestAppContext, WindowAppearance, point, px, size};

    use super::{Kind, TooltipView, float_placement};
    use crate::theme::{Theme, ThemeMode};

    #[gpui::test]
    fn a_resting_tooltip_asks_for_no_frames(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::resolve(ThemeMode::Dark, WindowAppearance::Dark)));
        let window = cx.add_window(|_, _| TooltipView::new(Kind::Pill("Library".into())));
        let mut asked = 0;
        // well past the fade in
        for _ in 0..20 {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            asked = window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .expect("the window is open");
        }
        assert_eq!(asked, 0);
    }

    #[test]
    fn places_up_left_and_flips_at_edges() {
        let viewport = size(px(800.), px(600.));
        let bubble = size(px(100.), px(30.));
        let middle = float_placement(point(px(400.), px(300.)), bubble, viewport);
        assert_eq!(middle.origin, point(px(314.), px(258.)));
        assert!(!middle.right && !middle.below);
        let corner = float_placement(point(px(10.), px(10.)), bubble, viewport);
        assert!(corner.right && corner.below);
        assert_eq!(corner.origin, point(px(8.), px(34.)));
    }
}
