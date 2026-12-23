//! The player's buttons, shared by the bottom player and the fullscreen one.

mod morph;
mod morph_paths;

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, MouseButton, Pixels, RenderOnce,
    SharedString, Window, div, prelude::*, px, svg,
};

pub use morph::{MorphIcon, MorphShape};

use crate::{
    i18n::{t, t_with},
    models::Track,
    player::{Player, PlayerStatus, Repeat, equalizer::is_eq_active},
    state::{AccountLikes, Library, is_liked},
    theme::{self, ActiveTheme, radius},
    ui::{
        Spinner, ToastOptions, ToastVariant, ToggleSwitch, TooltipExt as _, control_focus,
        focus_ring, show_toast,
    },
};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Colors and box of a transport button.
#[derive(Clone, Copy, Debug)]
pub struct ButtonLook {
    pub width: Pixels,
    pub height: Pixels,
    pub color: Hsla,
    pub hover_color: Hsla,
    /// Of a toggle that is on.
    pub active_color: Hsla,
    pub hover_bg: Option<Hsla>,
    /// Of a plain button at rest.
    pub opacity: f32,
    /// Of a toggle that is off.
    pub off_opacity: f32,
    /// Toggles that are on carry a dot under the icon.
    pub dot: bool,
    /// Drawn as a raised key, not as a bare icon.
    pub raised: bool,
}

impl ButtonLook {
    /// The bottom player's 30px buttons.
    pub fn mini(cx: &App) -> Self {
        let colors = cx.colors();
        Self {
            width: px(30.),
            height: px(30.),
            color: colors.text_secondary,
            hover_color: colors.text_primary,
            active_color: colors.text_primary,
            hover_bg: Some(if cx.theme().is_dark {
                theme::white(0.09)
            } else {
                theme::black(0.05)
            }),
            opacity: 1.,
            off_opacity: 1.,
            dot: true,
            raised: false,
        }
    }

    /// A key of the bottom player's transport.
    pub fn key(cx: &App) -> Self {
        Self {
            width: px(46.),
            height: px(38.),
            color: cx.colors().text_primary.opacity(0.85),
            active_color: cx.colors().accent_brand_text,
            hover_bg: None,
            raised: true,
            ..Self::mini(cx)
        }
    }

    /// The fullscreen player's white 36px buttons.
    pub fn fullscreen() -> Self {
        Self {
            width: px(36.),
            height: px(36.),
            color: theme::white(1.),
            hover_color: theme::white(1.),
            active_color: theme::white(1.),
            hover_bg: None,
            opacity: 0.8,
            off_opacity: 0.6,
            dot: false,
            raised: false,
        }
    }

    /// The same look in another box.
    pub fn sized(mut self, side: Pixels) -> Self {
        self.width = side;
        self.height = side;
        self
    }
}

/// An icon button of the player.
#[derive(IntoElement)]
pub struct ControlButton {
    id: ElementId,
    icon: SharedString,
    icon_size: Pixels,
    look: ButtonLook,
    toggle: Option<bool>,
    fill: Option<Hsla>,
    badge: Option<Hsla>,
    tooltip: Option<SharedString>,
    on_click: Option<Handler>,
}

impl ControlButton {
    pub fn new(
        id: impl Into<ElementId>,
        icon: impl Into<SharedString>,
        icon_size: Pixels,
        look: ButtonLook,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            icon_size,
            look,
            toggle: None,
            fill: None,
            badge: None,
            tooltip: None,
            on_click: None,
        }
    }

    /// Makes it a toggle that is on or off.
    pub fn toggle(mut self, on: bool) -> Self {
        self.toggle = Some(on);
        self
    }

    /// A steady background with the icon in the hover color.
    pub fn fill(mut self, fill: Option<Hsla>) -> Self {
        self.fill = fill;
        self
    }

    /// A small dot on the icon's corner.
    pub fn badge(mut self, color: Option<Hsla>) -> Self {
        self.badge = color;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ControlButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(&self.id, window, cx);
        let look = self.look;
        let dark = cx.theme().is_dark;
        let on = self.toggle == Some(true);
        let plain = self.toggle.is_none();
        let color = if on {
            look.active_color
        } else if self.fill.is_some() {
            look.hover_color
        } else {
            look.color
        };
        let opacity = match self.toggle {
            Some(true) => 1.,
            Some(false) => look.off_opacity,
            None => look.opacity,
        };
        let hover_color = if on { color } else { look.hover_color };
        let group = SharedString::from("player-control");
        let icon = div()
            .relative()
            .flex()
            .child(
                svg()
                    .path(self.icon)
                    .size(self.icon_size)
                    .text_color(color)
                    .group_hover(group.clone(), move |s| s.text_color(hover_color)),
            )
            .children(self.badge.map(|color| {
                div()
                    .absolute()
                    .top(px(-2.))
                    .right(px(-2.))
                    .size(px(5.))
                    .rounded(radius::FULL)
                    .bg(color)
            }));
        div()
            .id(self.id)
            .group(group)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(look.width)
            .h(look.height)
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .opacity(opacity)
            .track_focus(&focus)
            .when_some(self.fill, |b, fill| b.bg(fill))
            .when(look.raised, |b| {
                b.bg(theme::key_face(dark))
                    .shadow(theme::key_shadow(dark))
                    .active(move |s| s.bg(theme::key_face_hover(dark)).pt(px(1.)))
            })
            .hover(move |mut s| {
                if look.raised {
                    s = s.bg(theme::key_face_hover(dark));
                }
                if let Some(bg) = look.hover_bg {
                    s = s.bg(bg);
                }
                if look.opacity < 1. && plain {
                    s = s.opacity(1.);
                }
                s
            })
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .when_some(self.on_click, |b, handler| {
                b.on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx);
                })
            })
            .when_some(self.tooltip, |b, text| b.tip(text))
            .child(icon)
            .when(on && look.dot, |b| {
                b.child(
                    div()
                        .absolute()
                        .bottom(px(3.))
                        .left((look.width - px(12.)) / 2.)
                        .w(px(12.))
                        .h(px(2.))
                        .rounded(radius::FULL)
                        .bg(color),
                )
            })
            .children(focus_ring(
                &focus,
                window,
                radius::CONTROL,
                look.hover_color.opacity(0.25),
            ))
    }
}

/// Shuffle on and off.
pub fn shuffle_button(
    id: impl Into<ElementId>,
    icon_size: Pixels,
    look: ButtonLook,
    cx: &App,
) -> ControlButton {
    let shuffle = Player::global(cx).read(cx).state().shuffle;
    ControlButton::new(id, "icons/player/shuffle-outline.svg", icon_size, look)
        .toggle(shuffle)
        .tooltip(t(if shuffle {
            "player.shuffle_on"
        } else {
            "player.shuffle_off"
        }))
        .on_click(move |_, _, cx| {
            Player::global(cx).update(cx, |p, cx| p.set_shuffle(!shuffle, cx));
        })
}

/// Previous track, or back to the start.
pub fn previous_button(
    id: impl Into<ElementId>,
    icon_size: Pixels,
    look: ButtonLook,
) -> ControlButton {
    ControlButton::new(id, "icons/player/skip-previous-bold.svg", icon_size, look)
        .on_click(|_, _, cx| Player::global(cx).update(cx, |p, cx| p.previous(cx)))
}

/// Next track.
pub fn next_button(id: impl Into<ElementId>, icon_size: Pixels, look: ButtonLook) -> ControlButton {
    ControlButton::new(id, "icons/player/skip-next-bold.svg", icon_size, look)
        .on_click(|_, _, cx| Player::global(cx).update(cx, |p, cx| p.next(cx)))
}

/// Off, all, one. `outline` picks the heavier icon of the bottom player.
pub fn repeat_button(
    id: impl Into<ElementId>,
    icon_size: Pixels,
    look: ButtonLook,
    outline: bool,
    cx: &App,
) -> ControlButton {
    let repeat = Player::global(cx).read(cx).state().repeat;
    let icon = match (repeat == Repeat::One, outline) {
        (true, true) => "icons/player/repeat-one-outline.svg",
        (true, false) => "icons/solar/repeat-one.svg",
        (false, true) => "icons/player/repeat-outline.svg",
        (false, false) => "icons/solar/repeat.svg",
    };
    ControlButton::new(id, icon, icon_size, look)
        .toggle(repeat != Repeat::Off)
        .tooltip(t(match repeat {
            Repeat::Off => "player.repeat_off",
            Repeat::All => "player.repeat_all",
            Repeat::One => "player.repeat_one",
        }))
        .on_click(|_, _, cx| Player::global(cx).update(cx, |p, cx| p.cycle_repeat(cx)))
}

/// Likes or unlikes a track in the player. The like of an account stays: it is only shown here.
pub fn press_like(track: Track, cx: &mut App) {
    let account = AccountLikes::global(cx).read(cx).liking(&track.id);
    Library::global(cx).update(cx, |library, cx| match account {
        Some(_) => library.set_liked(track, false, cx),
        None => {
            library.toggle_like(track, cx);
        }
    });
    if let Some(service) = account {
        let text = t_with("sign_in_window.account_like", &[("service", service.name())]);
        show_toast(cx, text, ToastVariant::Info, ToastOptions::default());
    }
}

/// The heart of `track`; filled in the brand color once liked.
pub fn like_button(
    id: impl Into<ElementId>,
    track: &Track,
    icon_size: Pixels,
    look: ButtonLook,
    cx: &App,
) -> ControlButton {
    let liked = is_liked(&track.id, cx);
    let brand = cx.colors().accent_brand_text;
    let look = if liked {
        ButtonLook {
            color: brand,
            hover_color: brand,
            opacity: 1.,
            ..look
        }
    } else {
        look
    };
    let icon = if liked {
        "icons/mingcute/heart-fill.svg"
    } else {
        "icons/mingcute/heart-line.svg"
    };
    let track = track.clone();
    ControlButton::new(id, icon, icon_size, look).on_click(move |_, _, cx| {
        press_like(track.clone(), cx);
    })
}

/// The background of a toggle whose popup is open or whose effect is on.
fn lit(on: bool, cx: &App) -> Option<Hsla> {
    on.then(|| {
        if cx.theme().is_dark {
            theme::white(0.1)
        } else {
            theme::black(0.06)
        }
    })
}

/// The equalizer toggle: bold while the curve is heard, dotted when saved for the track.
pub fn equalizer_button(
    id: impl Into<ElementId>,
    open: bool,
    look: ButtonLook,
    cx: &App,
) -> ControlButton {
    let player = Player::global(cx);
    let state = player.read(cx).state();
    let active = is_eq_active(state.eq_enabled, &state.eq_gains);
    let icon = if active {
        "icons/player/tuning2-bold.svg"
    } else {
        "icons/player/tuning2-outline.svg"
    };
    let size = px(if open { 19.5 } else { 18. });
    ControlButton::new(id, icon, size, look)
        .fill(lit(open || active, cx))
        .badge(state.has_saved_eq().then(|| cx.colors().accent_primary))
        .tooltip(t("player.equalizer"))
}

/// The speed and pitch toggle.
pub fn speed_button(
    id: impl Into<ElementId>,
    open: bool,
    look: ButtonLook,
    cx: &App,
) -> ControlButton {
    let player = Player::global(cx);
    let state = player.read(cx).state();
    let changed = (state.playback_rate - 1.).abs() > 0.001 || state.pitch_semitones.abs() > 0.001;
    let icon = if changed {
        "icons/player/playback-speed-bold.svg"
    } else {
        "icons/player/playback-speed-outline.svg"
    };
    let size = px(if open { 19.5 } else { 18. });
    ControlButton::new(id, icon, size, look)
        .fill(lit(open || changed, cx))
        .badge(
            state
                .has_saved_speed_pitch()
                .then(|| cx.colors().accent_primary),
        )
        .tooltip(format!(
            "{}: x{:.2}",
            t("player.speed_pitch"),
            state.playback_rate
        ))
}

/// A titled switch with a hint under it (`speed/OptionToggle.tsx`).
pub fn option_row(
    id: impl Into<ElementId>,
    title: impl IntoElement,
    hint: SharedString,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Div {
    let colors = cx.colors();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .when(disabled, |row| row.opacity(0.5))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(theme::text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(14.85))
                        .text_color(colors.text_tertiary)
                        .child(hint),
                ),
        )
        .child(
            ToggleSwitch::new(id, checked)
                .disabled(disabled)
                .on_change(on_change),
        )
}

/// Play or pause, with a ring turning over the icon while a track loads.
#[derive(IntoElement)]
pub struct PlayPauseButton {
    id: ElementId,
    width: Pixels,
    side: Pixels,
    icon_size: Pixels,
    spinner: Pixels,
    nudge: Pixels,
    color: Hsla,
    bg: Option<Hsla>,
    opacity: f32,
}

impl PlayPauseButton {
    /// The bottom player's wide lit key.
    pub fn mini(id: impl Into<ElementId>, cx: &App) -> Self {
        Self {
            id: id.into(),
            width: px(72.),
            side: px(38.),
            icon_size: px(18.),
            spinner: px(16.),
            nudge: px(0.5),
            color: cx.colors().btn_primary_text,
            bg: Some(cx.colors().btn_primary_bg),
            opacity: 1.,
        }
    }

    /// The fullscreen player's bare white 44px button.
    pub fn fullscreen(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            width: px(44.),
            side: px(44.),
            icon_size: px(30.),
            spinner: px(24.),
            nudge: px(2.),
            color: theme::white(1.),
            bg: None,
            opacity: 0.95,
        }
    }

    pub fn size(mut self, side: Pixels, icon_size: Pixels) -> Self {
        self.width = side;
        self.side = side;
        self.icon_size = icon_size;
        self.spinner = self.spinner.min(icon_size);
        self
    }

    pub fn colors(mut self, color: Hsla, bg: Option<Hsla>) -> Self {
        self.color = color;
        self.bg = bg;
        self
    }
}

impl RenderOnce for PlayPauseButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(&self.id, window, cx);
        let status = Player::global(cx).read(cx).state().status;
        let playing = status == PlayerStatus::Playing;
        let shape = if playing {
            MorphShape::Pause
        } else {
            MorphShape::Play
        };
        let loading = status == PlayerStatus::Loading;
        // the icon stays mounted under the spinner, so that it still morphs when loading ends
        let color = if loading {
            self.color.opacity(0.)
        } else {
            self.color
        };
        let nudge = if playing { px(0.) } else { self.nudge };
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(self.width)
            .h(self.side)
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .opacity(self.opacity)
            .track_focus(&focus)
            .when_some(self.bg, |b, bg| {
                b.bg(bg)
                    .shadow(theme::key_shadow(cx.theme().is_dark))
                    .hover(move |s| s.bg(bg.opacity(0.9)))
            })
            .when(self.bg.is_none(), |b| b.hover(|s| s.opacity(1.)))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(|_, _, cx| {
                cx.stop_propagation();
                Player::global(cx).update(cx, |p, cx| p.toggle_play_pause(cx));
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(self.icon_size)
                    .child(div().absolute().top_0().left(nudge).child(MorphIcon::new(
                        "play-pause",
                        shape,
                        self.icon_size,
                        color,
                    )))
                    .when(loading, |icon| {
                        icon.child(
                            Spinner::new()
                                .id("play-loading")
                                .size(self.spinner)
                                .thickness(px(2.))
                                .color(self.color),
                        )
                    }),
            )
            .children(focus_ring(
                &focus,
                window,
                radius::CONTROL,
                cx.colors().text_primary.opacity(0.25),
            ))
    }
}
