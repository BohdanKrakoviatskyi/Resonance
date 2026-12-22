//! `VolumePicker.tsx` and the bottom player's `HorizontalVolumeControl`: a mute button and a
//! level bar that can be dragged and scrolled.

use std::rc::Rc;

use gpui::{
    AnimationExt as _, App, ElementId, FontWeight, Hsla, IntoElement, MouseButton, Pixels,
    RenderOnce, ScrollDelta, ScrollEvent, SpringAnimation, SpringConfig, Window, div, prelude::*,
    px, svg,
};

use super::{
    controls::{MorphIcon, MorphShape},
    drag::{DragPhase, DragSurface, fraction_x},
};
use crate::{
    i18n::t,
    player::{Player, volume},
    theme::{self, ActiveTheme, radius},
    ui::TooltipExt as _,
};

/// One wheel notch on the slider.
const WHEEL_STEP: f32 = 0.04;

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Sizes and colors of a [`VolumeControl`].
#[derive(Clone, Copy, Debug)]
pub struct VolumeLook {
    /// Morphing solid icons, else the outlined ones.
    pub morph: bool,
    /// Below this level the icon shows one wave.
    pub low_below: f32,
    pub icon_size: Pixels,
    pub button_width: Pixels,
    pub button_height: Pixels,
    pub gap: Pixels,
    pub icon_color: Hsla,
    pub icon_hover_color: Hsla,
    pub button_hover_bg: Option<Hsla>,
    pub icon_opacity: f32,
    /// `None` takes the room that is left.
    pub track_width: Option<Pixels>,
    pub track_height: f32,
    /// How much the bar thickens under the pointer.
    pub active_scale: f32,
    pub track: Hsla,
    pub track_active: Hsla,
    pub fill: Hsla,
    pub height: Pixels,
}

impl VolumeLook {
    /// The bottom player's 80px bar.
    pub fn mini(cx: &App) -> Self {
        let colors = cx.colors();
        let dark = cx.theme().is_dark;
        Self {
            morph: false,
            low_below: 0.33,
            icon_size: px(18.),
            button_width: px(28.),
            button_height: px(30.),
            gap: px(4.),
            icon_color: colors.text_secondary,
            icon_hover_color: colors.text_primary,
            button_hover_bg: Some(if dark {
                theme::white(0.09)
            } else {
                theme::black(0.05)
            }),
            icon_opacity: 1.,
            track_width: Some(px(80.)),
            track_height: 4.,
            active_scale: 1.5,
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
            height: px(30.),
        }
    }

    /// The `sm` picker of the fullscreen player: white, 22px icon.
    pub fn fullscreen() -> Self {
        Self {
            morph: true,
            low_below: 0.4,
            icon_size: px(22.),
            button_width: px(24.),
            button_height: px(24.),
            gap: px(10.),
            icon_color: theme::white(1.),
            icon_hover_color: theme::white(1.),
            button_hover_bg: None,
            icon_opacity: 0.8,
            track_width: None,
            track_height: 6.,
            active_scale: 1.35,
            track: theme::white(0.18),
            track_active: theme::white(0.28),
            fill: theme::white(1.),
            height: px(24.),
        }
    }
}

/// The volume of the player.
#[derive(IntoElement)]
pub struct VolumeControl {
    id: ElementId,
    look: VolumeLook,
    on_interact: Option<Handler>,
}

impl VolumeControl {
    pub fn new(id: impl Into<ElementId>, look: VolumeLook) -> Self {
        Self {
            id: id.into(),
            look,
            on_interact: None,
        }
    }

    /// Runs when the button or the bar is pressed (the bottom player closes its popups).
    pub fn on_interact(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_interact = Some(Rc::new(handler));
        self
    }
}

fn set_level(level: f32, cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| {
        player.set_volume(volume::to_gain(level.clamp(0., 1.)), cx)
    });
}

/// The wheel moved up: a step louder, down: a step quieter.
fn wheel(event: &ScrollEvent, cx: &mut App) {
    let y = match event.delta {
        ScrollDelta::Lines(delta) => delta.y,
        ScrollDelta::Pixels(delta) => f32::from(delta.y),
    };
    if y == 0. {
        return;
    }
    let level = volume::to_level(Player::global(cx).read(cx).state().volume);
    let next = level + if y > 0. { WHEEL_STEP } else { -WHEEL_STEP };
    set_level((next * 100.).round() / 100., cx);
}

struct Hover(bool, bool);

impl RenderOnce for VolumeControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = |name: &'static str| {
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), name.into())
        };
        let state = window.use_keyed_state(key("state"), cx, |_, _| Hover(false, false));
        let look = self.look;
        let level = volume::to_level(Player::global(cx).read(cx).state().volume);
        let percent = (level * 100.).round();
        let Hover(hovered, dragging) = *state.read(cx);
        let active = hovered || dragging;

        let (outline, shape) = if level <= 0. {
            (
                "icons/player/volume-cross-outline.svg",
                MorphShape::VolumeMute,
            )
        } else if level < look.low_below {
            (
                "icons/player/volume-small-outline.svg",
                MorphShape::VolumeLow,
            )
        } else {
            (
                "icons/player/volume-loud-outline.svg",
                MorphShape::VolumeHigh,
            )
        };
        let group = gpui::SharedString::from("volume-button");
        let interact = self.on_interact.clone();
        let button = div()
            .id(key("mute"))
            .group(group.clone())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(look.button_width)
            .h(look.button_height)
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .opacity(look.icon_opacity)
            .hover(move |mut s| {
                s = s.opacity(1.);
                match look.button_hover_bg {
                    Some(bg) => s.bg(bg),
                    None => s,
                }
            })
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if let Some(interact) = &interact {
                    interact(window, cx);
                }
                Player::global(cx).update(cx, |player, cx| player.toggle_mute(cx));
            })
            .tip(format!("{}: {percent}%", t("player.volume")))
            .child(if look.morph {
                MorphIcon::new(key("icon"), shape, look.icon_size, look.icon_color)
                    .into_any_element()
            } else {
                svg()
                    .path(outline)
                    .size(look.icon_size)
                    .text_color(look.icon_color)
                    .group_hover(group, move |s| s.text_color(look.icon_hover_color))
                    .into_any_element()
            });

        let thickness = look.track_height * if active { look.active_scale } else { 1. };
        let bar = div()
            .relative()
            .w_full()
            .rounded(radius::FULL)
            .bg(if active {
                look.track_active
            } else {
                look.track
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .h_full()
                    .w(gpui::relative(level))
                    .rounded(radius::FULL)
                    .bg(look.fill),
            )
            .with_spring(
                key("bar"),
                SpringAnimation::new(SpringConfig::new(400., 30., 0.8)).to(thickness),
                |bar, height| bar.h(px(height)),
            );

        let drag = {
            let state = state.clone();
            let interact = self.on_interact.clone();
            DragSurface::new(key("drag"), move |phase, at, bounds, window, cx| {
                state.update(cx, |state, cx| {
                    state.1 = phase != DragPhase::End;
                    cx.notify();
                });
                if phase == DragPhase::Start
                    && let Some(interact) = &interact
                {
                    interact(window, cx);
                }
                if phase != DragPhase::End {
                    set_level(fraction_x(at, bounds), cx);
                }
            })
        };
        let track = div()
            .id(key("track"))
            .relative()
            .flex()
            .items_center()
            .h(px(20.))
            .cursor_pointer()
            .map(|track| match look.track_width {
                Some(width) => track.w(width).flex_none(),
                None => track.flex_1().min_w_0(),
            })
            .child(bar)
            .child(drag);

        let hover = state.clone();
        div()
            .id(self.id.clone())
            .flex()
            .items_center()
            .h(look.height)
            .gap(look.gap)
            .font_weight(FontWeight::MEDIUM)
            .on_scroll(|event, _, cx| {
                cx.stop_propagation();
                wheel(event, cx);
            })
            .on_hover(move |hovered, _, cx| {
                hover.update(cx, |state, cx| {
                    state.0 = *hovered;
                    cx.notify();
                });
            })
            .child(button)
            .child(track)
    }
}
