//! Port of `WaveSettingsModal.tsx`. Styles are the listener's top artists, counted on this device.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Context, ElementId, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::{
    my_wave_hero::local,
    taste::{Style, Taste},
    wave::Starting,
};
use crate::{
    i18n::t,
    player::Player,
    state::{Modal, Modals, WavePrefs, wave_prefs_store::WaveDiscovery},
    theme::{self, ActiveTheme as _, radius},
    ui::{Dialog, DialogActions, DialogButton, DialogHeader, Spinner},
    util::ease::cubic_bezier,
};

const WIDTH: f32 = 440.;
pub(super) const DISCOVERY: [WaveDiscovery; 3] = [
    WaveDiscovery::Familiar,
    WaveDiscovery::Balanced,
    WaveDiscovery::Fresh,
];

/// The name and the caption of each step of [`DISCOVERY`].
pub(super) fn discovery_labels() -> [(SharedString, SharedString); 3] {
    [
        (
            t("home.myWaveFamiliar"),
            local("From likes", "Из лайков", "З уподобань"),
        ),
        (
            t("home.myWaveBalanced"),
            local("Your pace", "Ваш ритм", "Ваш темп"),
        ),
        (
            t("home.myWaveFresh"),
            local("With charts", "С чартами", "З чартами"),
        ),
    ]
}

pub struct WaveSettingsModal {
    open: bool,
    styles: Vec<Style>,
    style: Option<String>,
    discovery: usize,
    /// Where the highlight slides from, and how often it has moved.
    previous: usize,
    moves: usize,
    starting: Starting,
    _subscriptions: [Subscription; 2],
}

impl WaveSettingsModal {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modals = Modals::global(cx);
        let player = Player::global(cx);
        Self {
            open: false,
            styles: Vec::new(),
            style: None,
            discovery: 1,
            previous: 1,
            moves: 0,
            starting: Starting::default(),
            _subscriptions: [
                cx.observe(&modals, |this, modals, cx| {
                    let open = modals.read(cx).open == Some(Modal::WaveSettings);
                    if open == this.open {
                        return;
                    }
                    this.open = open;
                    if open {
                        this.reset(cx);
                    }
                    cx.notify();
                }),
                cx.observe(&player, |this, player, cx| {
                    let Some(arrived) = this.starting.settle(player.read(cx).state()) else {
                        return;
                    };
                    if arrived && this.open {
                        Self::close(cx);
                    }
                    cx.notify();
                }),
            ],
        }
    }

    /// The draft starts from the stored preferences.
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.styles = Taste::read(cx).styles();
        let prefs = WavePrefs::global(cx);
        let prefs = prefs.read(cx);
        self.style = prefs
            .style_id()
            .filter(|id| self.styles.iter().any(|style| style.id == *id))
            .map(str::to_owned);
        self.discovery = DISCOVERY
            .iter()
            .position(|d| *d == prefs.discovery())
            .unwrap_or(1);
        self.previous = self.discovery;
    }

    fn close(cx: &mut App) {
        Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.starting.is_on() {
            return;
        }
        let (style, discovery) = (self.style.clone(), DISCOVERY[self.discovery]);
        WavePrefs::global(cx).update(cx, |prefs, cx| prefs.set_prefs(style, discovery, cx));
        self.starting.begin(cx);
        cx.notify();
    }

    fn chip(
        &self,
        id: ElementId,
        style: Option<String>,
        title: SharedString,
        share: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.colors().clone();
        let selected = self.style == style;
        let accent = colors
            .accent_brand
            .opacity(if cx.theme().is_dark { 0.18 } else { 0.35 });
        div()
            .id(id)
            .flex()
            .items_center()
            .max_w_full()
            .py(px(7.))
            .px(px(14.))
            .rounded(radius::CONTROL)
            .text_size(theme::text::LABEL)
            .line_height(px(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary)
            .cursor_pointer()
            .map(|chip| {
                if selected {
                    chip.bg(accent)
                } else {
                    chip.bg(colors.fill)
                        .hover(|style| style.bg(colors.fill_hover))
                }
            })
            .when(selected, |chip| {
                chip.child(
                    svg()
                        .path("icons/mingcute/check-fill.svg")
                        .flex_none()
                        .mr(px(6.))
                        .size(px(14.))
                        .text_color(colors.accent_brand_text),
                )
            })
            .child(div().min_w_0().truncate().child(title))
            .children(share.map(|share| {
                div()
                    .flex_none()
                    .ml(px(6.))
                    .text_size(theme::text::CAPTION)
                    .font_weight(FontWeight::NORMAL)
                    .text_color(colors.text_tertiary)
                    .child(format!("{}%", (share * 100.).round().max(1.)))
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.style = style.clone();
                cx.notify();
            }))
            .into_any_element()
    }

    fn style_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let auto = self.chip(
            "wave-style-auto".into(),
            None,
            local("Auto", "Авто", "Авто"),
            None,
            cx,
        );
        let chips: Vec<AnyElement> = self
            .styles
            .iter()
            .enumerate()
            .map(|(index, style)| {
                self.chip(
                    ("wave-style", index).into(),
                    Some(style.id.clone()),
                    style.name.clone().into(),
                    Some(style.share),
                    cx,
                )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(auto)
                    .children(chips),
            )
            .when(self.styles.is_empty(), |column| {
                column.child(
                    div()
                        .text_size(theme::text::CAPTION)
                        .text_color(cx.colors().text_tertiary)
                        .child(t("home.myWaveStylesEmpty")),
                )
            })
    }

    fn discovery_picker(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        // two 2px paddings and two 2px gaps around three equal parts
        let segment = (width - 40. - 8.) / 3.;
        let offset = |index: usize| 2. + index as f32 * (segment + 2.);
        let (from, to) = (offset(self.previous), offset(self.discovery));
        let highlight = div()
            .absolute()
            .top(px(2.))
            .bottom(px(2.))
            .w(px(segment))
            .rounded(radius::LG)
            .bg(colors
                .accent_brand
                .opacity(if cx.theme().is_dark { 0.12 } else { 0.2 }))
            .with_animation(
                ("wave-discovery", self.moves),
                Animation::new(Duration::from_millis(250))
                    .with_easing(cubic_bezier(0.32, 0.72, 0., 1.)),
                move |highlight, delta| highlight.left(px(from + (to - from) * delta)),
            );
        let labels = discovery_labels();
        let options = labels
            .into_iter()
            .enumerate()
            .map(|(index, (label, caption))| {
                let selected = index == self.discovery;
                div()
                    .id(("wave-discovery-option", index))
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .px(px(10.))
                    .py(px(6.))
                    .cursor_pointer()
                    .text_size(theme::text::LABEL)
                    .line_height(px(17.5))
                    .text_color(if selected {
                        colors.text_primary
                    } else {
                        colors.text_secondary
                    })
                    .hover(|style| style.text_color(colors.text_primary))
                    .child(label)
                    .child(
                        div()
                            .text_size(theme::text::CAPTION)
                            .line_height(px(15.))
                            .text_color(colors.text_tertiary)
                            .child(caption),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.discovery != index {
                            this.previous = this.discovery;
                            this.discovery = index;
                            this.moves += 1;
                            cx.notify();
                        }
                    }))
            });
        div()
            .relative()
            .flex()
            .gap(px(2.))
            .p(px(2.))
            .rounded(radius::ITEM)
            .bg(colors.fill.opacity(0.6))
            .child(highlight)
            .children(options)
    }
}

fn labelled(label: SharedString, content: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(theme::text::LABEL)
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .child(content)
}

impl Render for WaveSettingsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = Dialog::new("wave-settings").open(self.open);
        if !self.open {
            return dialog;
        }
        let colors = cx.colors().clone();
        let starting = self.starting.is_on();
        let width = WIDTH.min(f32::from(window.viewport_size().width) - 32.);
        let styles = self.style_picker(cx).into_any_element();
        let discovery = self.discovery_picker(width, cx).into_any_element();
        let view = cx.weak_entity();

        let close = div()
            .id("wave-settings-close")
            .absolute()
            // 12px from the panel's edge, past its 20px top padding
            .top(px(-8.))
            .right(px(12.))
            .flex()
            .items_center()
            .justify_center()
            .size(px(30.))
            .rounded(crate::theme::radius::CONTROL)
            .map(|close| {
                if starting {
                    close.opacity(0.4)
                } else {
                    close
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.fill))
                        .on_click(|_, _, cx| Self::close(cx))
                }
            })
            .child(
                svg()
                    .path("icons/mingcute/close-line.svg")
                    .size(px(17.))
                    .text_color(colors.text_tertiary),
            );
        let ink = colors.btn_primary_text;
        let slot = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.))
            .map(|slot| {
                if starting {
                    slot.opacity(0.8)
                        .child(Spinner::new().size(px(14.)).color(ink))
                } else {
                    slot.child(
                        svg()
                            .path("icons/mingcute/play-fill.svg")
                            .size(px(16.))
                            .text_color(ink),
                    )
                }
            });

        dialog
            .max_width(px(WIDTH))
            .animate_height()
            .on_close(move |_, cx| {
                let busy = view.read_with(cx, |this, _| this.starting.is_on());
                if !busy.unwrap_or(false) {
                    Self::close(cx);
                }
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        DialogHeader::new(t("home.myWaveTune"))
                            .description(t("home.myWaveTuneHint"))
                            .pr(px(28.)),
                    )
                    .child(labelled(t("home.myWaveStyles"), styles))
                    .child(labelled(t("home.myWaveDiscovery"), discovery))
                    .child(
                        DialogActions::new()
                            .flex_nowrap()
                            .pt(px(2.))
                            .child(
                                DialogButton::new("wave-cancel")
                                    .disabled(starting)
                                    .label(t("common.cancel"))
                                    .on_click(|_, _, cx| Self::close(cx)),
                            )
                            .child(
                                DialogButton::new("wave-apply")
                                    .primary()
                                    .child(slot)
                                    .label(t("home.myWavePlay"))
                                    .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                            ),
                    ),
            )
            .child(close)
    }
}
