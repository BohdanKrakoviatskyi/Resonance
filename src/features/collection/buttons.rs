//! The hero buttons of the album, playlist and artist pages.

use gpui::{App, ElementId, Styled as _, px};

use crate::ui::{Button, hero_glass_colors};

/// `HERO_BUTTON_CLASS` over a [`Button`].
pub fn hero_sized(button: Button) -> Button {
    button
        .h(px(32.))
        .rounded(crate::theme::radius::CONTROL)
        .text_size(crate::theme::text::LABEL)
        .gap(px(7.))
        .flex_none()
}

/// A 52px icon button on the glass fill.
pub fn glass_action(id: impl Into<ElementId>, icon: &'static str, size: f32, cx: &App) -> Button {
    let (rest, hover) = hero_glass_colors(cx);
    hero_sized(Button::new(id).secondary())
        .w(px(52.))
        .px(px(0.))
        .bg(rest)
        .hover_bg(hover)
        .icon(icon)
        .icon_size(px(size))
}
