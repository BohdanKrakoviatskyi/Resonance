//! Port of `library/ui/modals/**`.

mod add_to_playlist;
mod confirm;
mod create_playlist;
mod import_likes;
mod import_review;
mod layer;

pub use import_likes::{open_import_likes, sign_in_to};
pub use crate::state::MusicService;
pub use layer::LibraryModals;

use gpui::{AnyElement, App, FontWeight, IntoElement, Pixels, SharedString, div, prelude::*, px};

use crate::{
    state::Modals,
    theme::{ActiveTheme as _, radius, text},
    ui::{CoverImage, ToastOptions, ToastVariant, show_toast},
};

fn close(cx: &mut App) {
    Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
}

fn toast(cx: &mut App, text: SharedString, variant: ToastVariant, description: Option<String>) {
    let mut options = ToastOptions::default();
    if let Some(description) = description.filter(|text| !text.is_empty()) {
        options = options.description(description);
    }
    show_toast(cx, text, variant, options);
}

/// The filled card naming what a dialog is about to change.
fn item_card(
    cover_url: String,
    cover_radius: Pixels,
    title: SharedString,
    subtitle: AnyElement,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.colors();
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .p(px(10.))
        .rounded(radius::XL2)
        .bg(colors.fill)
        .child(
            div()
                .flex_none()
                .size(px(52.))
                .rounded(cover_radius)
                .bg(colors.border_alpha_14)
                .child(
                    CoverImage::new(cover_url)
                        .size(px(52.))
                        .radius(cover_radius),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(text::CAPTION)
                        .text_color(colors.text_tertiary)
                        .child(subtitle),
                ),
        )
}

#[cfg(test)]
mod snapshots;
