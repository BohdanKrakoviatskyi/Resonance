//! `SpeedPitchPicker.tsx`: speed, pitch and reverb.

mod ruler;

use std::rc::Rc;

use gpui::{
    App, Context, ElementId, FontWeight, IntoElement, Render, SharedString, Subscription, Window,
    div, prelude::*, px, svg,
};

use self::ruler::TickRuler;
use super::{controls::option_row, popup::AnimatedHeight};
use crate::{
    i18n::t,
    player::Player,
    theme::{self, ActiveTheme},
    ui::{PresetPills, TooltipExt as _},
};

const MIN_REVERB_ON_ENABLE: f32 = 0.1;
const DEFAULT_REVERB_LEVEL: f32 = 0.4;

/// What the picker shows of the player.
#[derive(Clone, Copy, PartialEq, Default)]
struct Shown {
    rate: f32,
    pitch: f32,
    linked: bool,
    keep: bool,
    reverb: bool,
    level: f32,
    track: bool,
    saved: bool,
}

fn shown(cx: &App) -> Shown {
    let state = Player::global(cx).read(cx).state();
    Shown {
        rate: state.playback_rate,
        pitch: state.pitch_semitones,
        linked: state.pitch_linked,
        keep: state.keep_speed_across_tracks,
        reverb: state.reverb_enabled,
        level: state.reverb_level,
        track: state.current_track().is_some(),
        saved: state.has_saved_speed_pitch(),
    }
}

type Change = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// One titled ruler with its stepper (`speed/RulerControl.tsx`).
#[derive(IntoElement)]
struct RulerControl {
    id: &'static str,
    label: SharedString,
    value: f32,
    range: (f32, f32, f32),
    neutral: Option<f32>,
    text: SharedString,
    on_change: Change,
}

fn step_button(
    id: ElementId,
    icon: &'static str,
    enabled: bool,
    label: SharedString,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let colors = cx.colors();
    let hover = if cx.theme().is_dark {
        theme::white(0.16)
    } else {
        theme::black(0.1)
    };
    div()
        .id(id)
        .flex()
        .w(px(36.))
        .h(px(28.))
        .items_center()
        .justify_center()
        .rounded(crate::theme::radius::CONTROL)
        .bg(colors.fill_hover)
        .tip(label)
        .map(|b| {
            if enabled {
                b.cursor_pointer().hover(move |s| s.bg(hover))
            } else {
                b.opacity(0.4)
            }
        })
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .text_color(colors.text_primary),
        )
}

impl RenderOnce for RulerControl {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let (min, max, step) = self.range;
        let value = self.value;
        let key = |name: &str| ElementId::Name(format!("{}-{name}", self.id).into());
        let shift = |delta: f32, on_change: Change| {
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let next = ((value + delta) * 1000.).round() / 1000.;
                on_change(next.clamp(min, max), window, cx);
            }
        };
        let less = step_button(
            key("less"),
            "icons/mingcute/minimize-line.svg",
            value > min,
            t("player.decrease"),
            cx,
        )
        .when(value > min, |b| {
            b.on_click(shift(-step, self.on_change.clone()))
        });
        let more = step_button(
            key("more"),
            "icons/mingcute/add-line.svg",
            value < max,
            t("player.increase"),
            cx,
        )
        .when(value < max, |b| {
            b.on_click(shift(step, self.on_change.clone()))
        });
        let reset = self
            .neutral
            .map(|neutral| (neutral, self.on_change.clone()));
        let readout = div()
            .id(key("value"))
            .flex()
            .min_w(px(64.))
            .h(px(28.))
            .px(px(10.))
            .items_center()
            .justify_center()
            .rounded(crate::theme::radius::CONTROL)
            .bg(colors.fill_hover)
            .text_size(theme::text::BODY)
            .font_weight(FontWeight::SEMIBOLD)
            .when_some(reset, |b, (neutral, on_change)| {
                b.cursor_pointer()
                    .on_click(move |_, window, cx| on_change(neutral, window, cx))
            })
            .child(self.text);
        let change = self.on_change;
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(theme::text::BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.label),
            )
            .child(
                TickRuler::new(key("ruler"), value, min, max, step)
                    .on_change(move |value, window, cx| change(value, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(less)
                    .child(readout)
                    .child(more),
            )
    }
}

fn player(cx: &mut App, change: impl FnOnce(&mut Player, &mut Context<Player>)) {
    Player::global(cx).update(cx, change);
}

/// Presets, the speed and pitch rulers, the switches and reverb.
pub struct SpeedPitchPicker {
    shown: Shown,
    _player: Subscription,
}

impl SpeedPitchPicker {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let entity = Player::global(cx);
        let _player = cx.observe(&entity, |this, _, cx| {
            let now = shown(cx);
            if now != this.shown {
                this.shown = now;
                cx.notify();
            }
        });
        Self {
            shown: shown(cx),
            _player,
        }
    }
}

impl Render for SpeedPitchPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.shown;
        let presets = [
            (0.8, "x0.8", t("player.preset_slowed")),
            (0.9, "x0.9", "x0.9".into()),
            (1.0, "x1.0", t("player.preset_normal")),
            (1.15, "x1.15", "x1.15".into()),
            (1.25, "x1.25", t("player.preset_speedup")),
            (1.35, "x1.35", t("player.preset_nightcore")),
        ]
        .into_iter()
        .fold(
            PresetPills::new("speed-presets", s.rate),
            |pills, (value, label, title)| pills.option_titled(value, label, title),
        )
        .is_active(|option, current| (current - option).abs() < 0.02)
        .on_change(|rate, _, cx| {
            let rate = *rate;
            player(cx, |p, cx| p.set_playback_rate(rate, cx));
        });

        let sign = if s.pitch > 0. { "+" } else { "" };
        let reverb_ruler = s.reverb.then(|| {
            div().pt(px(12.)).child(RulerControl {
                id: "reverb",
                label: t("player.reverb_amount"),
                value: s.level,
                range: (0.05, 1., 0.05),
                neutral: None,
                text: format!("{}%", (s.level * 100.).round()).into(),
                on_change: Rc::new(|level, _, cx| {
                    player(cx, |p, cx| p.set_reverb_level(level, cx))
                }),
            })
        });
        let reverb_title = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(t("player.reverb"))
            .child(
                svg()
                    .path("icons/mingcute/sparkles-fill.svg")
                    .size(px(13.))
                    .text_color(gpui::rgb(0xfbbf24)),
            );
        let level = s.level;

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .text_color(cx.colors().text_primary)
            .child(presets)
            .child(RulerControl {
                id: "speed",
                label: t("player.speed"),
                value: s.rate,
                range: (0.5, 2., 0.05),
                neutral: Some(1.),
                text: format!("x{:.2}", s.rate).into(),
                on_change: Rc::new(|rate, _, cx| player(cx, |p, cx| p.set_playback_rate(rate, cx))),
            })
            .child(RulerControl {
                id: "pitch",
                label: t("player.pitch"),
                value: s.pitch,
                range: (-12., 12., 0.5),
                neutral: Some(0.),
                text: format!("{sign}{:.1} st", s.pitch).into(),
                on_change: Rc::new(|pitch, _, cx| {
                    player(cx, |p, cx| p.set_pitch_semitones(pitch, cx))
                }),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .pt(px(2.))
                    .child(option_row(
                        "speed-linked",
                        t("player.link_speed_pitch"),
                        t(if s.linked {
                            "player.link_speed_pitch_hint"
                        } else {
                            "player.key_lock_hint"
                        }),
                        s.linked,
                        false,
                        |linked, _, cx| player(cx, |p, cx| p.set_pitch_linked(linked, cx)),
                        cx,
                    ))
                    .child(option_row(
                        "speed-keep",
                        t("player.keep_speed_across_tracks"),
                        t("player.keep_speed_hint"),
                        s.keep,
                        false,
                        |keep, _, cx| player(cx, |p, cx| p.set_keep_speed_across_tracks(keep, cx)),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(option_row(
                                "speed-reverb",
                                reverb_title,
                                t("player.reverb_hint"),
                                s.reverb,
                                false,
                                move |enabled, _, cx| {
                                    player(cx, |p, cx| {
                                        if enabled && level < MIN_REVERB_ON_ENABLE {
                                            p.set_reverb_level(DEFAULT_REVERB_LEVEL, cx);
                                        }
                                        p.set_reverb_enabled(enabled, cx);
                                    })
                                },
                                cx,
                            ))
                            .child(AnimatedHeight::new("reverb-amount", reverb_ruler)),
                    )
                    .child(option_row(
                        "speed-save-for-song",
                        t("player.save_for_this_song"),
                        t(if s.track {
                            "player.save_speed_for_song_hint"
                        } else {
                            "player.save_for_song_no_track"
                        }),
                        s.saved,
                        !s.track,
                        |saved, _, cx| player(cx, |p, cx| p.set_track_speed_pitch_saved(saved, cx)),
                        cx,
                    )),
            )
    }
}
