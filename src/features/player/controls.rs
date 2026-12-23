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
    state::{AccountLikes, Library, YoutubeLibrary, is_liked},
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
            hover_bg: Some(colors.fill),
            opacity: 1.,
            off_opacity: 1.,
            dot: true,
        }
    }

    /// The transport of the sleeve: bigger, in full ink.
    pub fn transport(cx: &App) -> Self {
        Self {
            width: px(44.),
            height: px(44.),
            color: cx.colors().text_primary,
            ..Self::mini(cx)
        }
    }

    /// The fullscreen player's 40px buttons.
    pub fn fullscreen(cx: &App) -> Self {
        let ink = cx.colors().text_primary;
        Self {
            width: px(40.),
            height: px(40.),
            color: ink,
            hover_color: ink,
            active_color: ink,
            hover_bg: None,
            opacity: 0.8,
            off_opacity: 0.6,
            dot: true,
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
    disabled: bool,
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
            disabled: false,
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

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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
        let opacity = if self.disabled { opacity * 0.5 } else { opacity };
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
            .when(!self.disabled, |b| b.cursor_pointer())
            .opacity(opacity)
            .track_focus(&focus)
            .when_some(self.fill, |b, fill| b.bg(fill))
            .active(move |s| s.opacity(0.6))
            .hover(move |mut s| {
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
            .when_some(self.on_click.filter(|_| !self.disabled), |b, handler| {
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
                        .bg(color),
                )
            })
            .children(focus_ring(
                &focus,
                window,
                radius::CONTROL,
                look.hover_color.opacity(0.8),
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

/// Likes or unlikes a track in the player. YouTube Music changes the account when the web
/// session can; other account likes stay read-only.
pub fn press_like(track: Track, cx: &mut App) {
    if !track.is_local() && !track.is_soundcloud() && YoutubeLibrary::can_mutate() {
        YoutubeLibrary::global(cx).update(cx, |library, cx| library.toggle_like(track, cx));
        return;
    }
    let account = AccountLikes::global(cx).read(cx).liking(&track.id);
    Library::global(cx).update(cx, |library, cx| match account {
        Some(_) => library.set_liked(track, false, cx),
        None => {
            library.toggle_like(track, cx);
        }
    });
    if let Some(service) = account {
        let text = t_with(
            "sign_in_window.account_like",
            &[("service", service.name())],
        );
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
    let pending = YoutubeLibrary::global(cx).read(cx).is_liking(&track.id);
    let track = track.clone();
    ControlButton::new(id, icon, icon_size, look)
        .disabled(pending)
        .on_click(move |_, _, cx| {
            press_like(track.clone(), cx);
        })
}

/// The background of a toggle whose popup is open or whose effect is on.
fn lit(on: bool, cx: &App) -> Option<Hsla> {
    on.then(|| cx.colors().fill_hover)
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
        .badge(state.has_saved_eq().then(|| cx.colors().text_primary))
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
                .then(|| cx.colors().text_primary),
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
    /// The sleeve's round button in solid ink.
    pub fn mini(id: impl Into<ElementId>, cx: &App) -> Self {
        Self {
            id: id.into(),
            width: px(60.),
            side: px(60.),
            icon_size: px(26.),
            spinner: px(24.),
            nudge: px(2.),
            color: cx.colors().btn_primary_text,
            bg: Some(cx.colors().btn_primary_bg),
            opacity: 1.,
        }
    }

    /// The fullscreen player's, larger.
    pub fn fullscreen(id: impl Into<ElementId>, cx: &App) -> Self {
        Self {
            id: id.into(),
            width: px(76.),
            side: px(76.),
            icon_size: px(32.),
            spinner: px(30.),
            nudge: px(2.),
            color: cx.colors().btn_primary_text,
            bg: Some(cx.colors().btn_primary_bg),
            opacity: 1.,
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
            .rounded(radius::FULL)
            .cursor_pointer()
            .opacity(self.opacity)
            .track_focus(&focus)
            .when_some(self.bg, |b, bg| {
                b.bg(bg)
                    .hover(move |s| s.bg(bg.opacity(0.88)))
                    .active(move |s| s.bg(bg.opacity(0.76)))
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
                radius::FULL,
                cx.colors().text_primary.opacity(0.8),
            ))
    }
}
