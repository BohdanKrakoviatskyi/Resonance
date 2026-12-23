//! The printed half of the login page: the house sleeve, the name and the language picker.

use gpui::{App, FontWeight, IntoElement, ParentElement as _, Pixels, Size, Styled as _, div, px};

use crate::{
    i18n,
    theme::{ActiveTheme as _, font},
    ui::{MenuAlign, MenuIcon, MenuSelect, MenuSide, SelectOption, house_cover},
};

/// The left half of the login page.
pub fn login_brand_panel(size: Size<Pixels>, cx: &App) -> impl IntoElement {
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
        .p(px(32.))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(house_cover(size, cx)),
        )
        .child(
            div()
                .relative()
                .font_family(font::DISPLAY)
                .font_weight(FontWeight::BLACK)
                .text_size(px(92.))
                .line_height(px(82.))
                .text_color(colors.btn_primary_text)
                .children(crate::app::NAME.split(' ').map(|word| div().child(word))),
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
                    .bg(colors.bg_panel),
            ),
        )
}
