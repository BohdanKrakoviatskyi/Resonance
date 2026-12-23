//! The numbers under the header: what the library holds and how much has been played.

use gpui::{
    App, FontWeight, IntoElement, ParentElement as _, SharedString, Styled as _, div, px,
};

use super::{data::Data, modules::surface};
use crate::{
    i18n::t,
    theme::{ActiveTheme as _, font, text},
};

fn counted(value: usize) -> SharedString {
    value.to_string().into()
}

fn tile(value: SharedString, label: SharedString, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(
            div()
                .truncate()
                .font_family(font::DISPLAY)
                .text_size(px(22.))
                .line_height(px(26.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(value),
        )
        .child(
            div()
                .truncate()
                .text_size(text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_tertiary)
                .child(label),
        )
}

/// Liked songs, playlists, saved albums and the plays of the chosen range.
pub(super) fn overview(data: &Data, cx: &App) -> impl IntoElement + use<> {
    surface(cx)
        .flex_row()
        .items_center()
        .gap(px(16.))
        .px(px(16.))
        .py(px(12.))
        .child(tile(counted(data.liked), t("library.liked_songs"), cx))
        .child(tile(counted(data.playlists), t("common.playlists"), cx))
        .child(tile(counted(data.saved_albums), t("artist.albums"), cx))
        .child(tile(counted(data.plays), t("profile.stat_played"), cx))
}
