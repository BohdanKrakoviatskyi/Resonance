//! "My Wave": a pane of lit glass with the name, play and settings over the tuning dial.

use gpui::{
    AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, canvas, div, prelude::FluentBuilder as _, px,
    svg,
};

use super::{
    wave::{self, Starting},
    wave_dial::{Tuned, WaveDial},
};
use crate::{
    i18n::{self, t},
    player::Player,
    state::{Modal, Modals},
    theme::{self, ActiveTheme as _, dial, font, radius},
    ui::{Button, Spinner, paint_glass},
};

/// The scale under the title: names, marks and the needle's foot.
const SCALE: f32 = 132.;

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
    dial: Entity<WaveDial>,
    starting: Starting,
    _subscriptions: [Subscription; 2],
}

impl MyWaveHero {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        let dial = cx.new(|cx| WaveDial::new(window, cx));
        Self {
            starting: Starting::default(),
            _subscriptions: [
                cx.observe(&player, |this, player, cx| {
                    this.starting.settle(player.read(cx).state());
                    cx.notify();
                }),
                // a wave that is on goes over to the new station; one that is off stays off
                cx.subscribe(&dial, |this, _, _: &Tuned, cx| {
                    let on = wave::playing(Player::global(cx).read(cx).state());
                    if on && !this.starting.is_on() {
                        this.starting.begin(cx);
                        cx.notify();
                    }
                }),
            ],
            dial,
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

        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_family(font::DISPLAY)
            .font_weight(FontWeight::EXTRA_BOLD)
            .text_size(px(72.))
            .line_height(px(66.))
            .text_color(dial::bright())
            .child(t("home.myWave"));

        let ink = cx.colors().btn_primary_text;
        let label = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .when(starting, |label| label.opacity(0.3))
            .child(
                svg()
                    .path(if pause {
                        "icons/mingcute/pause-fill.svg"
                    } else {
                        "icons/mingcute/play-fill.svg"
                    })
                    .size(px(17.))
                    .text_color(ink),
            )
            .child(if pause {
                t("settings.notifications.playback_action")
            } else {
                t("home.myWavePlay")
            });
        let play = Button::new("wave-play")
            .relative()
            .h(px(40.))
            .min_w(px(136.))
            .px(px(22.))
            .border_0()
            .flex_none()
            .text_size(theme::text::TITLE)
            .font_weight(FontWeight::SEMIBOLD)
            .child(label)
            .when(starting, |button| {
                button.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Spinner::new().size(px(14.)).color(ink)),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| this.play(cx)));
        let settings = Button::new("wave-settings")
            .secondary()
            .icon("icons/mingcute/settings6-line.svg")
            .icon_size(px(18.))
            .h(px(40.))
            .w(px(48.))
            .px(px(0.))
            .border_0()
            .flex_none()
            .text_color(dial::bright())
            .bg(theme::white(0.1))
            .hover_bg(theme::white(0.18))
            .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)));

        div().w_full().px(px(14.)).pt(px(14.)).child(
            div()
                .relative()
                .flex()
                .flex_col()
                .w_full()
                .child(
                    canvas(
                        |_, _, _| (),
                        |bounds, (), window, _| paint_glass(bounds, radius::ITEM, window),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .pl(px(20.))
                        .pr(px(18.))
                        .pt(px(16.))
                        .pb(px(14.))
                        .child(title)
                        .child(play)
                        .child(settings),
                )
                .child(
                    div()
                        .relative()
                        .h(px(SCALE))
                        .mx(px(20.))
                        .child(self.dial.clone()),
                ),
        )
    }
}
