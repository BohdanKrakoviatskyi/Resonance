//! The lit half of the login page: a large dial, the name and the language picker.

use gpui::{
    App, FontWeight, IntoElement, ParentElement as _, Styled as _, canvas, div, px, size, svg,
};

use crate::{
    i18n,
    theme::{ActiveTheme as _, dial, font, radius},
    ui::{
        MenuAlign, MenuIcon, MenuSelect, MenuSide, SelectOption, paint_glass, paint_needle,
        paint_resonance,
    },
};

/// The left half of the login page.
pub fn login_brand_panel(cx: &App) -> impl IntoElement {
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
            canvas(
                |_, _, _| (),
                |bounds, (), window, _| {
                    let glass = bounds.dilate(px(-10.));
                    paint_glass(glass, radius::ITEM, window);
                    let mut scale = glass;
                    scale.origin += gpui::point(px(28.), px(96.));
                    scale.size = size(glass.size.width - px(56.), glass.size.height - px(196.));
                    paint_resonance(scale, 0.62, px(12.), dial::mark(), window);
                    let needle = scale.left() + scale.size.width * 0.62;
                    paint_needle(needle, scale.top(), scale.bottom() + px(12.), 1., window);
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    svg()
                        .path("images/logo.svg")
                        .w(px(30.86))
                        .h(px(24.))
                        .text_color(dial::mark()),
                )
                .child(
                    div()
                        .font_family(font::DISPLAY)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(30.))
                        .line_height(px(30.))
                        .text_color(dial::bright())
                        .child(crate::app::NAME),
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
