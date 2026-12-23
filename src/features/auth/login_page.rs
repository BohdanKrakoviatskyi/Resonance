//! Port of `LoginPage.tsx`. The original app's own accounts are gone: the page offers the YouTube sign-in
//! or going on without an account.

use std::{cell::RefCell, rc::Rc};

use gpui::{
    App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{dithered_art::ArtCache, login_brand_panel::login_brand_panel};
use crate::{
    i18n,
    router::{Route, Router},
    state::{
        YoutubeAuth,
        youtube_sign_in_store::{SignInReason, YoutubeAuthEvent},
    },
    theme::{self, ActiveTheme as _, font, radius},
    ui::Button,
};

const TERMS_URL: &str = "https://github.com/BohdanKrakoviatskyi/Resonance/blob/main/LICENSE";
const PRIVACY_URL: &str = "https://github.com/BohdanKrakoviatskyi/Resonance";
/// Below Tailwind's `md` the brand panel is hidden.
const BRAND_PANEL_FROM: f32 = 768.;

pub struct LoginPage {
    art: Rc<RefCell<ArtCache>>,
    _store: Subscription,
    _connected: Subscription,
}

/// Leaves for Home, replacing the login entry in the history.
fn leave(cx: &mut App) {
    Router::global(cx).update(cx, |router, cx| {
        if *router.current() == Route::Login {
            router.replace(Route::Home, cx);
        }
    });
}

impl LoginPage {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let youtube = YoutubeAuth::global(cx);
        // a signed-in user has nothing to do here
        if youtube.read(cx).is_signed_in() {
            cx.defer(leave);
        }
        Self {
            art: Rc::default(),
            _store: cx.observe(&youtube, |_, _, cx| cx.notify()),
            _connected: cx.subscribe(&youtube, |_, _, event, cx| {
                if matches!(event, YoutubeAuthEvent::Connected(_)) {
                    cx.defer(leave);
                }
            }),
        }
    }
}

fn legal_link(id: &'static str, key: &str, url: &'static str, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    let hover = colors.text_primary;
    div()
        .id(id)
        .underline()
        .text_color(colors.text_secondary)
        .cursor_pointer()
        .hover(move |s| s.text_color(hover))
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(i18n::t(key))
}

fn words(text: SharedString) -> impl Iterator<Item = gpui::Div> {
    let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
    words.into_iter().map(|word| div().child(word))
}

impl Render for LoginPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let edge_to_edge = window.is_maximized() || window.is_fullscreen();
        let brand = f32::from(window.viewport_size().width) >= BRAND_PANEL_FROM;
        let busy = YoutubeAuth::global(cx).read(cx).open;

        let heading = div()
            .mb(px(20.))
            .child(
                div()
                    .font_family(font::DISPLAY)
                    .text_size(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(27.6))
                    .child(i18n::t("login.auth_title_login")),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(theme::text::BODY)
                    .line_height(px(18.85))
                    .text_color(colors.text_tertiary)
                    .child(i18n::t("settings.youtube.description")),
            );

        let rule = || div().h(px(1.)).flex_1().bg(colors.border_primary);
        let actions = div()
            .flex()
            .flex_col()
            .child(
                Button::new("login-youtube")
                    .w_full()
                    .icon("icons/mingcute/youtube-fill.svg")
                    .label(i18n::t("login.btn_sign_in"))
                    .disabled(busy)
                    .on_click(|_, _, cx| {
                        YoutubeAuth::global(cx)
                            .update(cx, |auth, cx| auth.show(SignInReason::Manual, cx));
                    }),
            )
            .child(
                div()
                    .my(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(rule())
                    .child(
                        div()
                            .text_size(theme::text::CAPTION)
                            .text_color(colors.text_tertiary)
                            .child(i18n::t("login.separator_or")),
                    )
                    .child(rule()),
            )
            .child(
                Button::new("login-continue")
                    .secondary()
                    .w_full()
                    .label(i18n::t("login.btn_continue"))
                    .on_click(|_, _, cx| leave(cx)),
            );

        let legal = div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_x(px(3.))
            .text_size(px(11.))
            .line_height(px(16.5))
            .text_color(colors.text_tertiary)
            .children(words(i18n::t("login.legal")))
            .child(legal_link("login-terms", "login.legal_tos", TERMS_URL, cx))
            .children(words(i18n::t("login.legal_and")))
            .child(
                div()
                    .flex()
                    .child(legal_link(
                        "login-privacy",
                        "login.legal_pp",
                        PRIVACY_URL,
                        cx,
                    ))
                    .child("."),
            );

        let form = div()
            .id("login-column")
            .flex()
            .flex_col()
            .h_full()
            .min_w_0()
            .overflow_y_scroll()
            .px(px(28.))
            .py(px(28.))
            .child(
                // `my-auto`: centred, and scrollable from the top when too tall
                div().flex_1().flex().flex_col().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(360.))
                        .mx_auto()
                        .py(px(16.))
                        .child(heading)
                        .child(actions),
                ),
            )
            .child(legal);

        div()
            .relative()
            .flex()
            .size_full()
            .overflow_hidden()
            .bg(if dark {
                gpui::rgb(0x050506).into()
            } else {
                colors.bg_canvas
            })
            .when(!edge_to_edge, |page| {
                page.rounded(radius::ITEM).border_1().border_color(if dark {
                    theme::white(0.06)
                } else {
                    theme::black(0.06)
                })
            })
            .when(brand, |page| {
                // grid-cols-[1.05fr_1fr]
                page.child(
                    div()
                        .flex_grow(1.05)
                        .flex_shrink(1.)
                        .flex_basis(px(0.))
                        .h_full()
                        .min_w_0()
                        .child(login_brand_panel(&self.art, cx)),
                )
            })
            .child(
                div()
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .flex_basis(px(0.))
                    .h_full()
                    .min_w_0()
                    .child(form),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::AppContext as _;

    use super::*;
    use crate::theme::ThemeMode;

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_login() {
        for (mode, name) in [
            (ThemeMode::Dark, "login-dark"),
            (ThemeMode::Light, "login-light"),
        ] {
            let mut shot = crate::snapshot::Snapshot::open(1200., 780., mode, |window, cx| {
                cx.new(|cx| LoginPage::new(window, cx))
            });
            shot.settle(Duration::from_secs(2));
            shot.save(name);
        }
    }
}
