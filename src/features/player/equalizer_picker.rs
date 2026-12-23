//! `EqualizerPicker.tsx`: the ten band equalizer with its presets.

use gpui::{
    AnimationExt as _, AnyElement, App, AppContext as _, Context, ElementId, Entity, FontWeight,
    IntoElement, Render, ScrollDelta, SharedString, SpringAnimation, SpringConfig, Subscription,
    Window, div, prelude::*, px, svg,
};

use super::{
    controls::option_row,
    drag::{DragPhase, DragSurface, fraction_up},
    popup::AnimatedHeight,
};
use crate::{
    i18n::t,
    player::{
        Player,
        equalizer::{
            EQ_BANDS, EQ_MAX_CUSTOM_PRESETS, EQ_MAX_DB, EQ_MIN_DB, EQ_PRESET_CATEGORIES,
            EQ_PRESET_NAME_MAX, EQ_PRESETS, EqCustomPreset, EqPresetCategory, clamp_eq_gain,
            find_eq_custom_preset, find_eq_preset, format_eq_frequency,
        },
    },
    theme::{self, ActiveTheme, radius},
    ui::{
        TextInput, TextInputEvent, TooltipExt as _, measure_item, measure_track, sliding_pill,
        use_pill_track,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Preset(EqPresetCategory),
    Custom,
}

impl Tab {
    fn all() -> impl Iterator<Item = Tab> {
        EQ_PRESET_CATEGORIES
            .into_iter()
            .map(Tab::Preset)
            .chain([Tab::Custom])
    }

    fn label(self) -> &'static str {
        match self {
            Tab::Preset(EqPresetCategory::Enhance) => "player.eq_tab_enhance",
            Tab::Preset(EqPresetCategory::Genre) => "player.eq_tab_genre",
            Tab::Preset(EqPresetCategory::Accent) => "player.eq_tab_accent",
            Tab::Custom => "player.eq_tab_custom",
        }
    }
}

/// What the picker shows of the player.
#[derive(Clone, PartialEq, Default)]
struct Shown {
    enabled: bool,
    gains: Vec<f32>,
    presets: Vec<EqCustomPreset>,
    track: bool,
    saved: bool,
}

fn shown(cx: &App) -> Shown {
    let state = Player::global(cx).read(cx).state();
    Shown {
        enabled: state.eq_enabled,
        gains: state.eq_gains.clone(),
        presets: state.eq_custom_presets.clone(),
        track: state.current_track().is_some(),
        saved: state.has_saved_eq(),
    }
}

/// Touching a band or a preset means "I want the EQ": it is switched on.
fn apply_gains(gains: Vec<f32>, cx: &mut App) {
    Player::global(cx).update(cx, |player, cx| {
        player.set_eq_gains(gains, cx);
        if !player.state().eq_enabled {
            player.set_eq_enabled(true, cx);
        }
    });
}

fn set_band(index: usize, db: f32, cx: &mut App) {
    let mut gains = Player::global(cx).read(cx).state().eq_gains.clone();
    let db = clamp_eq_gain(db);
    if let Some(gain) = gains.get_mut(index)
        && *gain != db
    {
        *gain = db;
        apply_gains(gains, cx);
    }
}

fn format_db(db: f32) -> String {
    let sign = if db > 0. { "+" } else { "" };
    if db.fract() == 0. {
        format!("{sign}{}", db as i32)
    } else {
        format!("{sign}{db:.1}")
    }
}

/// The equalizer: on/off, presets by tab, the bands and "save for this song".
pub struct EqualizerPicker {
    tab: Tab,
    naming: Option<(Entity<TextInput>, Subscription)>,
    dragging: Option<usize>,
    shown: Shown,
    _player: Subscription,
}

impl EqualizerPicker {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let _player = cx.observe(&player, |this, _, cx| {
            let now = shown(cx);
            if now != this.shown {
                this.shown = now;
                cx.notify();
            }
        });
        let shown = shown(cx);
        // open on the tab that holds the curve in use
        let tab = match find_eq_preset(&shown.gains) {
            Some(preset) => Tab::Preset(preset.category),
            None if find_eq_custom_preset(&shown.presets, &shown.gains).is_some() => Tab::Custom,
            None => Tab::Preset(EqPresetCategory::Enhance),
        };
        Self {
            tab,
            naming: None,
            dragging: None,
            shown,
            _player,
        }
    }

    fn start_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("player.eq_preset_name"))
                .max_length(EQ_PRESET_NAME_MAX)
                .bare()
                .text_size(px(12.))
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let events = cx.subscribe(&input, |this, input, event, cx| {
            let empty = input.read(cx).text().trim().is_empty();
            match event {
                TextInputEvent::Submit => this.commit_name(cx),
                TextInputEvent::Change(_) => cx.notify(),
                TextInputEvent::Blur if empty => {
                    this.naming = None;
                    cx.notify();
                }
                _ => {}
            }
        });
        self.naming = Some((input, events));
        cx.notify();
    }

    fn commit_name(&mut self, cx: &mut Context<Self>) {
        let Some((input, _)) = &self.naming else {
            return;
        };
        let name = input.read(cx).text().trim().to_owned();
        if !name.is_empty() {
            Player::global(cx).update(cx, |player, cx| player.save_eq_preset(&name, cx));
        }
        self.naming = None;
        cx.notify();
    }

    fn tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = ElementId::Name("eq-tabs".into());
        let track = use_pill_track(&id, window, cx);
        let colors = cx.colors().clone();
        let active = Tab::all().position(|tab| tab == self.tab);
        let pill = sliding_pill(
            &track,
            active,
            SpringConfig::new(450., 32., 1.),
            div()
                .rounded(crate::theme::radius::CONTROL)
                .bg(colors.fill_hover),
            cx,
        );
        let buttons = Tab::all().enumerate().map(|(ix, tab)| {
            let on = tab == self.tab;
            div()
                .id(("eq-tab", ix))
                .relative()
                .flex()
                .flex_auto()
                .min_w_0()
                .items_center()
                .justify_center()
                .h(px(24.))
                .px(px(6.))
                .rounded(crate::theme::radius::CONTROL)
                .cursor_pointer()
                .text_color(if on {
                    colors.text_primary
                } else {
                    colors.text_tertiary
                })
                .when(!on, |b| b.hover(|s| s.text_color(colors.text_secondary)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = tab;
                    cx.notify();
                }))
                .child(measure_item(&track, ix))
                .child(div().truncate().child(t(tab.label())))
        });
        div()
            .relative()
            .flex()
            .gap(px(2.))
            .p(px(2.))
            .rounded(radius::CONTROL)
            .bg(if cx.theme().is_dark {
                theme::white(0.04)
            } else {
                theme::black(0.04)
            })
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(measure_track(&track))
            .children(pill)
            .children(buttons)
            .into_any_element()
    }

    fn presets(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let idle = if cx.theme().is_dark {
            theme::white(0.06)
        } else {
            theme::black(0.06)
        };
        let lit = colors.text_primary.opacity(0.8);
        let chip = move |id: ElementId, label: SharedString, on: bool| {
            div()
                .id(id)
                .flex()
                .w_full()
                .min_w_0()
                .h(px(26.))
                .px(px(6.))
                .items_center()
                .justify_center()
                .rounded(crate::theme::radius::CONTROL)
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .map(|chip| {
                    if on {
                        chip.bg(lit).text_color(colors.bg_primary)
                    } else {
                        chip.bg(idle)
                            .text_color(colors.text_secondary)
                            .hover(|s| s.text_color(colors.text_primary))
                    }
                })
                .child(div().truncate().child(label))
        };
        let shown = &self.shown;
        let preset = find_eq_preset(&shown.gains);
        let grid = || div().grid().grid_cols(3).gap(px(4.));

        if let Tab::Preset(category) = self.tab {
            return grid()
                .children(
                    EQ_PRESETS
                        .iter()
                        .filter(|p| p.category == category)
                        .map(|p| {
                            let on = shown.enabled && preset.is_some_and(|a| a.id == p.id);
                            chip(
                                ElementId::Name(p.id.into()),
                                t(&format!("player.eq_preset_{}", p.id)),
                                on,
                            )
                            .on_click(move |_, _, cx| apply_gains(p.gains.to_vec(), cx))
                        }),
                )
                .into_any_element();
        }

        let custom = preset
            .is_none()
            .then(|| find_eq_custom_preset(&shown.presets, &shown.gains))
            .flatten()
            .map(|p| p.id.clone());
        let saved = grid().children(shown.presets.iter().enumerate().map(|(ix, p)| {
            let on = shown.enabled && custom.as_ref() == Some(&p.id);
            let group = SharedString::from(format!("eq-custom-{ix}"));
            let gains = p.gains.clone();
            let id = p.id.clone();
            div()
                .group(group.clone())
                .relative()
                .min_w_0()
                .child(
                    chip(("eq-custom", ix).into(), p.name.clone().into(), on)
                        .on_click(move |_, _, cx| apply_gains(gains.clone(), cx)),
                )
                .child(
                    div()
                        .id(("eq-delete", ix))
                        .absolute()
                        .top(px(-4.))
                        .right(px(-4.))
                        .flex()
                        .size(px(16.))
                        .items_center()
                        .justify_center()
                        .rounded(radius::FULL)
                        .bg(colors.text_primary)
                        .cursor_pointer()
                        .opacity(0.)
                        .group_hover(group, |s| s.opacity(1.))
                        .tip(t("player.eq_delete_preset"))
                        .on_click(move |_, _, cx| {
                            Player::global(cx)
                                .update(cx, |player, cx| player.delete_eq_preset(&id, cx))
                        })
                        .child(
                            svg()
                                .path("icons/mingcute/close-line.svg")
                                .size(px(10.))
                                .text_color(colors.bg_primary),
                        ),
                )
        }));

        let footer =
            match &self.naming {
                Some((input, _)) => {
                    let empty = input.read(cx).text().trim().is_empty();
                    div()
                        .flex()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .h(px(26.))
                                .px(px(8.))
                                .items_center()
                                .rounded(crate::theme::radius::CONTROL)
                                .bg(idle)
                                .font_weight(FontWeight::MEDIUM)
                                .child(input.clone()),
                        )
                        .child(
                            div()
                                .id("eq-save")
                                .flex()
                                .flex_none()
                                .w(px(32.))
                                .h(px(26.))
                                .items_center()
                                .justify_center()
                                .rounded(crate::theme::radius::CONTROL)
                                .bg(lit)
                                .map(|b| {
                                    if empty {
                                        b.opacity(0.4)
                                    } else {
                                        b.cursor_pointer().on_click(
                                            cx.listener(|this, _, _, cx| this.commit_name(cx)),
                                        )
                                    }
                                })
                                .child(
                                    svg()
                                        .path("icons/mingcute/check-line.svg")
                                        .size(px(14.))
                                        .text_color(colors.bg_primary),
                                ),
                        )
                        .into_any_element()
                }
                None => {
                    let room = shown.presets.len() < EQ_MAX_CUSTOM_PRESETS;
                    div()
                        .id("eq-new")
                        .flex()
                        .h(px(26.))
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .rounded(crate::theme::radius::CONTROL)
                        .border_1()
                        .border_dashed()
                        .border_color(if cx.theme().is_dark {
                            theme::white(0.12)
                        } else {
                            theme::black(0.12)
                        })
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_secondary)
                        .map(|b| {
                            if room {
                                b.cursor_pointer()
                                    .hover(|s| s.text_color(colors.text_primary))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.start_naming(window, cx)
                                    }))
                            } else {
                                b.opacity(0.4)
                            }
                        })
                        .child(
                            svg()
                                .path("icons/mingcute/add-line.svg")
                                .size(px(12.))
                                .text_color(colors.text_secondary),
                        )
                        .child(t(if room {
                            "player.eq_save_preset"
                        } else {
                            "player.eq_presets_full"
                        }))
                        .into_any_element()
                }
            };
        let hint = (shown.presets.is_empty() && self.naming.is_none()).then(|| {
            div()
                .text_size(px(12.))
                .line_height(px(14.85))
                .text_color(colors.text_tertiary)
                .child(t("player.eq_custom_empty"))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(!shown.presets.is_empty(), |list| list.child(saved))
            .child(footer)
            .children(hint)
            .into_any_element()
    }

    fn band(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let value = self.shown.gains.get(index).copied().unwrap_or(0.);
        let ratio_of = |db: f32| (db - EQ_MIN_DB) / (EQ_MAX_DB - EQ_MIN_DB);
        let (ratio, zero) = (ratio_of(value), ratio_of(0.));
        let dragging = self.dragging == Some(index);
        let group = SharedString::from(format!("eq-band-{index}"));
        const HEIGHT: f32 = 112.;

        let rail = div()
            .absolute()
            .top_0()
            .left(px(7.))
            .w(px(4.))
            .h_full()
            .rounded(radius::FULL)
            .bg(if cx.theme().is_dark {
                theme::white(0.08)
            } else {
                theme::black(0.08)
            });
        let thumb_color = colors.text_primary;
        let fill_color = colors.text_primary.opacity(0.8);
        let level = move |layer: gpui::Div, ratio: f32| {
            let (low, high) = (ratio.min(zero), ratio.max(zero));
            layer
                .child(
                    div()
                        .absolute()
                        .left(px(7.))
                        .w(px(4.))
                        .bottom(px(low * HEIGHT))
                        .h(px((high - low) * HEIGHT))
                        .rounded(radius::FULL)
                        .bg(fill_color),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(2.))
                        .bottom(px(ratio * HEIGHT - 5.))
                        .w(px(14.))
                        .h(px(10.))
                        .rounded(crate::theme::radius::XS)
                        .bg(thumb_color)
                        .shadow(theme::shadow(1., 2., 0.2)),
                )
        };
        let layer = div().absolute().top_0().left_0().size_full();
        let layer = if dragging {
            level(layer, ratio).into_any_element()
        } else {
            // about the original's 320ms glide
            layer
                .with_spring(
                    ("eq-level", index),
                    SpringAnimation::new(SpringConfig::new(260., 32., 1.)).to(ratio),
                    level,
                )
                .into_any_element()
        };

        let this = cx.weak_entity();
        let surface = DragSurface::new(("eq-drag", index), move |phase, at, bounds, _, cx| {
            let db = EQ_MIN_DB + fraction_up(at, bounds) * (EQ_MAX_DB - EQ_MIN_DB);
            this.update(cx, |this, cx| {
                this.dragging = (phase != DragPhase::End).then_some(index);
                cx.notify();
            })
            .ok();
            if phase != DragPhase::End {
                set_band(index, db, cx);
            }
        })
        .on_double_click(move |_, cx| set_band(index, 0., cx));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .h(px(13.))
                    .text_size(px(11.))
                    .line_height(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if value.abs() > 0.01 {
                        colors.text_primary
                    } else {
                        colors.text_tertiary
                    })
                    .child(format_db(value)),
            )
            .child(
                div()
                    .id(("eq-band", index))
                    .group(group)
                    .relative()
                    .w(px(18.))
                    .h(px(HEIGHT))
                    .cursor_ns_resize()
                    .when(!self.shown.enabled, |b| b.opacity(0.45))
                    .on_scroll(move |event, _, cx| {
                        cx.stop_propagation();
                        let y = match event.delta {
                            ScrollDelta::Lines(delta) => delta.y,
                            ScrollDelta::Pixels(delta) => f32::from(delta.y),
                        };
                        if y != 0. {
                            let gains = &Player::global(cx).read(cx).state().eq_gains;
                            let value = gains.get(index).copied().unwrap_or(0.);
                            set_band(index, value + if y > 0. { 0.5 } else { -0.5 }, cx);
                        }
                    })
                    .child(rail)
                    .child(layer)
                    .child(surface),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_tertiary)
                    .child(format_eq_frequency(EQ_BANDS[index])),
            )
            .into_any_element()
    }
}

impl Render for EqualizerPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = self.tabs(window, cx);
        let presets = self.presets(cx);
        let bands: Vec<AnyElement> = (0..EQ_BANDS.len()).map(|ix| self.band(ix, cx)).collect();
        let (enabled, track, saved) = (self.shown.enabled, self.shown.track, self.shown.saved);
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .text_color(cx.colors().text_primary)
            .child(option_row(
                "eq-enabled",
                t("player.equalizer"),
                t("player.equalizer_hint"),
                enabled,
                false,
                |enabled, _, cx| {
                    Player::global(cx).update(cx, |player, cx| player.set_eq_enabled(enabled, cx))
                },
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(tabs)
                    .child(div().m(px(-4.)).child(AnimatedHeight::new(
                        "eq-presets",
                        Some(div().p(px(4.)).child(presets)),
                    ))),
            )
            .child(div().flex().children(bands))
            .child(div().pt(px(12.)).child(option_row(
                "eq-save-for-song",
                t("player.save_for_this_song"),
                t(if track {
                    "player.save_eq_for_song_hint"
                } else {
                    "player.save_for_song_no_track"
                }),
                saved,
                !track,
                |saved, _, cx| {
                    Player::global(cx).update(cx, |player, cx| player.set_track_eq_saved(saved, cx))
                },
                cx,
            )))
    }
}
