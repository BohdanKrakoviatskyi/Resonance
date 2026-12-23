//! The hero buttons of the album, playlist and artist pages.

use gpui::{App, ElementId, Styled as _, px};

use crate::ui::{Button, hero_button, hero_fill_colors};

/// [`hero_button`] over a [`Button`].
pub fn hero_sized(button: Button) -> Button {
    hero_button(button)
}

/// A square icon button on the quiet fill.
pub fn glass_action(id: impl Into<ElementId>, icon: &'static str, size: f32, cx: &App) -> Button {
    let (rest, hover) = hero_fill_colors(cx);
    hero_sized(Button::new(id).secondary())
        .w(px(40.))
        .px(px(0.))
        .bg(rest)
        .hover_bg(hover)
        .icon(icon)
        .icon_size(px(size))
}
