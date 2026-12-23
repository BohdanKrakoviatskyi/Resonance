//! Port of `MyWaveHero.tsx`: the title, play and settings, the glyph and its hint.

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathBuilder, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, canvas, deferred, div, point, prelude::FluentBuilder as _, px, relative, svg,
};

use super::{
    wave::{self, Starting},
    wave_glyph::WaveGlyph,
};
use crate::{
    i18n::{self, t},
    player::Player,
    state::{Modal, Modals},
    storage,
    theme::{self, ActiveTheme as _, font, radius},
    ui::{Button, Spinner},
};

const HINT_CLICKED_KEY: &str = "resonance_wave_glyph_hint_clicked";
const HINT_HIDDEN_KEY: &str = "resonance_wave_glyph_hint_hidden";
/// 24 + the two title lines + 20 + the 32px buttons + 14.
const HEIGHT: f32 = 210.9;

/// The inline texts of the original, which have no dictionary key.
pub(super) fn local(en: &'static str, ru: &'static str, uk: &'static str) -> SharedString {
    match i18n::locale() {
        "ru" => ru,
        "uk" => uk,
        _ => en,
    }
    .into()
}

/// Something lies over the page. The hint is drawn late, so it would show through.
fn covered(cx: &App) -> bool {
    let modals = Modals::global(cx).read(cx);
    modals.open.is_some()
        || modals.search_open
        || modals.settings_open
        || modals.profile_open
        || modals.right_drawer_open
        || Player::global(cx).read(cx).state().fullscreen
}

/// "My Wave" as two lines; a one-word translation stays on the second.
fn title_lines() -> (String, String) {
    let title = t("home.myWave");
    let (first, rest) = title.split_once(' ').unwrap_or(("", &title));
    let mut letters = rest.chars();
    let rest = letters
        .next()
        .map(|c| c.to_uppercase().chain(letters).collect())
        .unwrap_or_default();
    (first.to_owned(), rest)
}

pub struct MyWaveHero {
    glyph: Entity<WaveGlyph>,
    starting: Starting,
    hint_clicked: bool,
    hint_hidden: bool,
    _player: Subscription,
    _modals: Subscription,
}

impl MyWaveHero {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let player = Player::global(cx);
        Self {
            glyph: cx.new(|cx| WaveGlyph::new(window, cx)),
            starting: Starting::default(),
            hint_clicked: storage::load(HINT_CLICKED_KEY).unwrap_or(false),
            hint_hidden: storage::load(HINT_HIDDEN_KEY).unwrap_or(false),
            _modals: cx.observe(&Modals::global(cx), |_, _, cx| cx.notify()),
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
        if !self.hint_clicked {
            self.hint_clicked = true;
            storage::save(HINT_CLICKED_KEY, &true);
        }
        Modals::global(cx).update(cx, |modals, cx| modals.show(Modal::WaveSettings, cx));
        cx.notify();
    }

    fn hint(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let arrow = {
            let (fill, border) = (colors.bg_elevated, colors.border_primary);
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                    let mut shape = PathBuilder::fill();
                    shape.move_to(at(0., 6.));
                    shape.line_to(at(5.1, 0.9));
                    shape.curve_to(at(6.9, 0.9), at(6., 0.2));
                    shape.line_to(at(12., 6.));
                    shape.close();
                    if let Ok(path) = shape.build() {
                        window.paint_path(path, fill);
                    }
                    let mut edge = PathBuilder::stroke(px(1.));
                    edge.move_to(at(0.7, 6.));
                    edge.line_to(at(5.2, 1.5));
                    edge.curve_to(at(6.8, 1.5), at(6., 0.8));
                    edge.line_to(at(11.3, 6.));
                    if let Ok(path) = edge.build() {
                        window.paint_path(path, border);
                    }
                },
            )
            .absolute()
            .top(px(-6.))
            .left(relative(0.5))
            .ml(px(-6.))
            .w(px(12.))
            .h(px(6.))
        };
        let hide = self.hint_clicked.then(|| {
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .mx(px(7.))
                        .w(px(1.))
                        .h(px(12.))
                        .bg(colors.text_primary.opacity(0.15)),
                )
                .child(
                    div()
                        .id("wave-hint-hide")
                        .cursor_pointer()
                        .text_color(colors.text_secondary)
                        .hover(|style| style.text_color(colors.text_primary))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.hint_hidden = true;
                            storage::save(HINT_HIDDEN_KEY, &true);
                            cx.stop_propagation();
                            cx.notify();
                        }))
                        .child(t("profile.menu.hide")),
                )
        });
        div()
            .relative()
            .flex()
            .items_center()
            .h(px(30.))
            .px(px(12.))
            .rounded(radius::CONTROL)
            .border_1()
            .border_color(colors.border_primary)
            .bg(colors.bg_elevated)
            .whitespace_nowrap()
            .text_size(theme::text::BODY)
            .line_height(px(13.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(colors.text_primary)
            .child(arrow)
            .child(
                div()
                    .id("wave-hint")
                    .flex()
                    .gap(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)))
                    .child(div().text_color(colors.accent_brand_text).child(local(
                        "New!",
                        "Новое!",
                        "Нове!",
                    )))
                    .child(local(
                        "Click to configure",
                        "Нажми, чтобы настроить",
                        "Натисни, щоб налаштувати",
                    )),
            )
            .children(hide)
    }
}

impl Render for MyWaveHero {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let player = Player::global(cx);
        let starting = self.starting.is_on();
        let pause = starting || wave::playing(player.read(cx).state());
        let (line1, line2) = title_lines();

        let title = div()
            .flex()
            .flex_col()
            .items_start()
            .font_family(font::WAVE)
            .child(
                div()
                    .text_size(px(50.))
                    .line_height(px(46.5))
                    .h(px(46.5))
                    .text_color(colors.text_primary)
                    .child(line1),
            )
            .child(
                div()
                    .text_size(px(80.))
                    .line_height(px(74.4))
                    .h(px(74.4))
                    .text_color(colors.accent_brand_text)
                    .child(line2),
            );

        let ink = colors.btn_primary_text;
        let label = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(7.))
            .when(starting, |label| label.opacity(0.3))
            .child(
                svg()
                    .path(if pause {
                        "icons/mingcute/pause-fill.svg"
                    } else {
                        "icons/mingcute/play-fill.svg"
                    })
                    .size(px(16.))
                    .text_color(ink),
            )
            .child(if pause {
                t("settings.notifications.playback_action")
            } else {
                t("home.myWavePlay")
            });
        let play = Button::new("wave-play")
            .relative()
            .h(px(32.))
            .min_w(px(132.))
            .px(px(22.))
            .rounded(px(9.))
            .border_0()
            .flex_none()
            .text_size(theme::text::LABEL)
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
        let (rest, hover) = if dark {
            (theme::white(0.1), theme::white(0.16))
        } else {
            (theme::black(0.05), theme::black(0.09))
        };
        let settings = Button::new("wave-settings")
            .secondary()
            .icon("icons/mingcute/settings6-line.svg")
            .h(px(32.))
            .w(px(52.))
            .px(px(0.))
            .rounded(px(9.))
            .border_0()
            .flex_none()
            .bg(rest)
            .hover_bg(hover)
            .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)));

        let glyph = div()
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(24.))
            .w(px(HEIGHT * 1.85))
            .max_w(relative(0.56))
            .child(
                div()
                    .id("wave-glyph-button")
                    .size_full()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)))
                    .child(self.glyph.clone()),
            )
            .when(!self.hint_hidden && !covered(cx), |area| {
                area.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(HEIGHT - 2.))
                        .flex()
                        .justify_center()
                        // above the row of mixes that follows
                        .child(deferred(self.hint(cx))),
                )
            });

        div()
            .relative()
            .flex()
            .items_center()
            .w_full()
            .px(px(24.))
            .pt(px(24.))
            .pb(px(14.))
            .child(
                div().flex().flex_col().items_start().child(title).child(
                    div()
                        .mt(px(20.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(play)
                        .child(settings),
                ),
            )
            .child(glyph)
    }
}
