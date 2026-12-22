//! Port of `LoginBrandPanel.tsx`: the art, the logo and the language picker.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, IntoElement, ParentElement as _, Styled as _, div, px, svg};

use super::dithered_liner_art::{ArtCache, dithered_liner_art};
use crate::{
    i18n,
    theme::ActiveTheme as _,
    ui::{MenuAlign, MenuIcon, MenuSelect, MenuSide, SelectOption},
};

/// The left half of the login page.
pub fn login_brand_panel(art: &Rc<RefCell<ArtCache>>, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    let languages = i18n::LOCALES.iter().map(|(code, name, flag)| {
        SelectOption::new(*code, *name).icon(MenuIcon::Text((*flag).into()))
    });
    div()
        .relative()
        .flex()
        .flex_col()
        .justify_between()
        .h_full()
        .overflow_hidden()
        .p(px(28.))
        .child(
            div()
                .absolute()
                .inset_0()
                .child(dithered_liner_art(art, cx.theme().is_dark)),
        )
        .child(
            div().relative().flex().items_center().child(
                svg()
                    .path("images/logo.svg")
                    .w(px(30.86))
                    .h(px(24.))
                    .text_color(colors.text_primary),
            ),
        )
        .child(
            div().relative().flex().child(
                MenuSelect::new("login-language", i18n::locale())
                    .options(languages)
                    .side(MenuSide::Top)
                    .align(MenuAlign::Start)
                    .on_change(|code, _, cx| {
                        i18n::set_locale(code);
                        cx.refresh_windows();
                    })
                    .min_w(px(132.))
                    .bg(colors.bg_panel.opacity(0.96)),
            ),
        )
}
