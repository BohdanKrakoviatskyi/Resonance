//! "My Wave": the name of the page itself, with play and settings under it.

use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::wave::{self, Starting};
use crate::{
    i18n::{self, t},
    player::Player,
    state::{Modal, Modals},
    theme::{self, ActiveTheme as _, layout},
    ui::{IconButton, Spinner, page_title},
};

/// The inline texts of the original, which have no dictionary key.
pub(super) fn local(en: &'static str, ru: &'static str, uk: &'static str) -> SharedString {
    match i18n::locale() {
        "ru" => ru,
        "uk" => uk,
        _ => en,
    }
    .into()
}

pub struct MyWaveHero {
    starting: Starting,
    _player: Subscription,
}

impl MyWaveHero {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        Self {
            starting: Starting::default(),
            _player: cx.observe(&player, |this, player, cx| {
                this.starting.settle(player.read(cx).state());
                cx.notify();
            }),
        }
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        if self.starting.is_on() {
            return;
        }
        let player = Player::global(cx);
        let state = player.read(cx).state();
        if wave::playing(state) {
            player.update(cx, |player, cx| player.pause(cx));
        } else if wave::active(state) {
            player.update(cx, |player, cx| player.resume(cx));
        } else {
            self.starting.begin(cx);
        }
        cx.notify();
    }

    fn open_settings(&mut self, cx: &mut Context<Self>) {
        Modals::global(cx).update(cx, |modals, cx| modals.show(Modal::WaveSettings, cx));
    }
}

impl Render for MyWaveHero {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = Player::global(cx);
        let starting = self.starting.is_on();
        let pause = starting || wave::playing(player.read(cx).state());

        let colors = cx.colors().clone();
        let (ink, ground) = (colors.btn_primary_bg, colors.btn_primary_text);
        let play = div()
            .id("wave-play")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(60.))
            .rounded(theme::radius::FULL)
            .bg(ink)
            .cursor_pointer()
            .hover(move |s| s.bg(ink.opacity(0.88)))
            .active(move |s| s.bg(ink.opacity(0.76)))
            .on_click(cx.listener(|this, _, _, cx| this.play(cx)))
            .map(|button| {
                if starting {
                    return button.child(
                        Spinner::new()
                            .size(px(24.))
                            .thickness(px(2.))
                            .color(ground)
                            .track(gpui::transparent_black()),
                    );
                }
                button.child(
                    svg()
                        .path(if pause {
                            "icons/mingcute/pause-fill.svg"
                        } else {
                            "icons/mingcute/play-fill.svg"
                        })
                        .size(px(28.))
                        .when(!pause, |icon| icon.ml(px(3.)))
                        .text_color(ground),
                )
            });
        let settings = IconButton::new("wave-settings", "icons/mingcute/settings6-line.svg")
            .box_size(px(40.))
            .icon_size(px(20.))
            .tooltip(t("common.sidebar.settings"))
            .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)));

        div()
            .w_full()
            .px(layout::PAGE_EDGE)
            .child(page_title(t("home.myWave"), cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .mt(px(14.))
                    .child(play)
                    .child(settings)
                    .child(
                        div()
                            .max_w(px(330.))
                            .text_size(theme::text::LABEL)
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_secondary)
                            .child(local(
                                "An endless stream of what you play and what stands next to it.",
                                "Бесконечный поток из того, что вы слушаете, и того, что рядом.",
                                "Нескінченний потік із того, що ви слухаєте, і того, що поруч.",
                            )),
                    ),
            )
    }
}
