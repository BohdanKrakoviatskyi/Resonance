//! The name of a shelf: panel lettering with an engraved line that runs to the edge.

use gpui::{App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::theme::{ActiveTheme as _, font};

pub fn section_heading(title: SharedString, margin_top: f32, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .mt(px(margin_top))
        .pl(px(24.))
        .pr(px(14.))
        .child(
            div()
                .flex_none()
                .font_family(font::DISPLAY)
                .font_weight(FontWeight::BOLD)
                .text_size(px(34.))
                .line_height(px(36.))
                .text_color(colors.text_primary)
                .whitespace_nowrap()
                .child(title),
        )
        .child(div().flex_1().h(px(1.)).bg(colors.border_alpha_33))
}
