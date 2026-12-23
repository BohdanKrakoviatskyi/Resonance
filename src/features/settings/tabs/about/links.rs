//! `AboutTabLinks.tsx`.

use gpui::{App, FontWeight, IntoElement, div, prelude::*, px, svg};

use crate::{
    i18n::t,
    theme::{self, ActiveTheme as _, radius},
};

const LINKS: [(&str, &str, &str); 2] = [
    (
        "settings.about.github",
        "https://github.com/BohdanKrakoviatskyi/Resonance",
        "icons/mingcute/github-fill.svg",
    ),
    (
        "settings.about.report_issue",
        "https://github.com/BohdanKrakoviatskyi/Resonance/issues",
        "icons/mingcute/flag1-line.svg",
    ),
];

pub fn about_links(cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    let (text, fill, hover) = (colors.text_primary, colors.fill, colors.fill_hover);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .children(LINKS.map(|(label, url, icon)| {
            div()
                .id(label)
                .flex()
                .items_center()
                .h(px(38.))
                .gap(px(8.))
                .px(px(14.))
                .rounded(radius::ITEM)
                .cursor_pointer()
                .bg(fill)
                .hover(move |s| s.bg(hover))
                .text_size(theme::text::LABEL)
                .font_weight(FontWeight::MEDIUM)
                .text_color(text)
                .on_click(move |_, _, cx| cx.open_url(url))
                .child(svg().path(icon).size(px(17.)).text_color(text))
                .child(t(label))
        }))
}
