//! The popup of the equalizer and speed pickers (`PlayerPopup` in `MiniPlayer.tsx`): its panel
//! grows out of the toggle that opened it and shrinks back, the content fades in on top.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, ElementId, IntoElement, Pixels,
    RenderOnce, SpringAnimation, SpringConfig, Window, div, prelude::*, px,
};

use crate::{
    state::MotionPrefs,
    theme::{self, ActiveTheme},
    util::ease,
};

/// The popups' width.
pub const POPUP_WIDTH: f32 = 300.;
const PADDING: f32 = 16.;
/// How long a popup stays mounted after it was told to close.
pub const POPUP_EXIT: Duration = Duration::from_millis(220);

/// The toggle the panel grows from, relative to the popup's bottom left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopupOrigin {
    pub left: f32,
    pub bottom: f32,
    pub width: f32,
    pub height: f32,
}

/// Height of the measured content, kept between frames.
struct Measured(f32);

/// Draws `child` and reports its height to `state`.
fn measured(state: gpui::Entity<Measured>, child: AnyElement) -> impl IntoElement {
    div()
        .on_children_prepainted(move |bounds: Vec<Bounds<Pixels>>, window, cx| {
            let Some(bounds) = bounds.first() else {
                return;
            };
            let height = f32::from(bounds.size.height);
            if (state.read(cx).0 - height).abs() > 0.5 {
                let state = state.clone();
                window.defer(cx, move |_, cx| {
                    state.update(cx, |state, cx| {
                        state.0 = height;
                        cx.notify();
                    });
                });
            }
        })
        .child(child)
}

/// The panel and its content. Place it with an absolute parent; `open` false plays the way out.
#[derive(IntoElement)]
pub struct PlayerPopup {
    id: ElementId,
    content: AnyElement,
    origin: PopupOrigin,
    open: bool,
}

impl PlayerPopup {
    pub fn new(id: impl Into<ElementId>, content: impl IntoElement, open: bool) -> Self {
        Self {
            id: id.into(),
            content: content.into_any_element(),
            origin: PopupOrigin::default(),
            open,
        }
    }

    pub fn origin(mut self, origin: PopupOrigin) -> Self {
        self.origin = origin;
        self
    }
}

impl RenderOnce for PlayerPopup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let height = window.use_keyed_state(self.id.clone(), cx, |_, _| Measured(0.));
        let full = height.read(cx).0;
        let morph = MotionPrefs::global(cx).read(cx).popup_morph();
        let colors = cx.colors().clone();
        let (origin, open) = (self.origin, self.open);
        let panel = div()
            .absolute()
            .bg(colors.bg_panel)
            .border_1()
            .border_color(colors.border_primary.opacity(0.5))
            .shadow(theme::shadow(8., 24., 0.18));
        let body = div()
            .relative()
            .p(px(PADDING))
            .child(measured(height, self.content));
        let popup = div().id(self.id).relative().w(px(POPUP_WIDTH)).occlude();
        let fade = open as usize;

        if morph {
            let target = if open { 1. } else { 0. };
            let panel = panel.with_spring(
                "popup-panel",
                SpringAnimation::new(SpringConfig::new(520., 41., 0.8))
                    .to(target)
                    .from(0.),
                move |panel, t: f32| {
                    let t = t.clamp(0., 1.);
                    let mix = |from: f32, to: f32| px(from + (to - from) * t);
                    // until the content is measured there is nothing to grow to
                    let height = full + 2. * PADDING;
                    let shown = if full > 0. { (t * 6.).min(1.) } else { 0. };
                    panel
                        .left(mix(origin.left, 0.))
                        .bottom(mix(origin.bottom, 0.))
                        .w(mix(origin.width, POPUP_WIDTH))
                        .h(mix(origin.height, height))
                        .rounded(theme::radius::PANEL)
                        .opacity(shown)
                },
            );
            let time = if open { 230. } else { 80. };
            let body = body.with_animation(
                ("popup-content", fade),
                Animation::new(Duration::from_millis(time as u64)),
                move |body, t| {
                    body.opacity(if open {
                        ((t * time - 70.) / 160.).clamp(0., 1.)
                    } else {
                        1. - t
                    })
                },
            );
            popup.child(panel).child(body).into_any_element()
        } else {
            popup
                .child(
                    panel
                        .size_full()
                        .top_0()
                        .left_0()
                        .rounded(crate::theme::radius::XL2),
                )
                .child(body)
                .with_animation(
                    ("popup-slide", fade),
                    Animation::new(Duration::from_millis(160)).with_easing(ease::out_quint_ui()),
                    move |popup, t| {
                        let t = if open { t } else { 1. - t };
                        popup.opacity(t).top(px(10. * (1. - t)))
                    },
                )
                .into_any_element()
        }
    }
}

/// A box whose height glides to that of its content; closed, it glides to nothing.
#[derive(IntoElement)]
pub struct AnimatedHeight {
    id: ElementId,
    content: Option<AnyElement>,
}

impl AnimatedHeight {
    pub fn new(id: impl Into<ElementId>, content: Option<impl IntoElement>) -> Self {
        Self {
            id: id.into(),
            content: content.map(IntoElement::into_any_element),
        }
    }
}

impl RenderOnce for AnimatedHeight {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Measured(0.));
        let height = if self.content.is_some() {
            state.read(cx).0
        } else {
            0.
        };
        let ready = state.read(cx).0 > 0.;
        let content = self.content.map(|content| measured(state, content));
        let outer = div().flex().flex_col().overflow_hidden().children(content);
        if ready {
            // about the original's 260ms ease
            outer
                .with_spring(
                    self.id,
                    SpringAnimation::new(SpringConfig::new(420., 41., 1.)).to(height),
                    |outer, height: f32| outer.h(px(height.max(0.))),
                )
                .into_any_element()
        } else {
            outer.into_any_element()
        }
    }
}
