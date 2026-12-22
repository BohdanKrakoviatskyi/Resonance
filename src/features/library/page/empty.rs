//! The empty states of `LibraryGrid.tsx`.

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px, relative, svg,
};

use super::items::Tab;
use crate::{
    i18n::t,
    state::Modals,
    theme::{ActiveTheme as _, radius, text},
};

/// "Nothing found", or the invitation to add something to the tab.
pub(super) fn empty_state(tab: Tab, searching: bool, cx: &App) -> AnyElement {
    let colors = cx.colors();
    let column = |height: f32, gap: f32| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .text_center()
            .min_h(px(height))
            .gap(px(gap))
            .px(px(20.))
    };
    if searching {
        return column(300., 6.)
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_primary)
                    .child(t("common.no_results")),
            )
            .child(
                div()
                    .max_w(px(320.))
                    .text_size(text::BODY)
                    .text_color(colors.text_tertiary)
                    .child(t("common.try_another_search_clear")),
            )
            .into_any_element();
    }
    let (title, description) = match tab {
        Tab::All | Tab::Playlists => ("library.no_playlists_title", "library.no_playlists_desc"),
        Tab::Albums => ("library.no_albums_title", "library.no_albums_desc"),
        Tab::Artists => ("library.no_artists_title", "library.no_artists_desc"),
    };
    let creates = tab.shows_playlists();
    let button = div()
        .id("library-empty-action")
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(36.))
        .px(px(16.))
        .rounded(radius::LG)
        .text_size(text::BODY)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer();
    let button = if creates {
        button
            .bg(colors.btn_primary_bg)
            .text_color(colors.btn_primary_text)
            .hover(|s| s.opacity(0.9))
            .mt(px(2.))
    } else {
        let hover = colors.border_alpha_14;
        button
            .bg(colors.bg_elevated)
            .border_1()
            .border_color(colors.border_primary)
            .text_color(colors.text_primary)
            .hover(move |s| s.bg(hover))
            .mt(px(2.))
    };
    let button = button
        .child(
            svg()
                .path(if creates {
                    "icons/mingcute/add-line.svg"
                } else {
                    "icons/mingcute/search3-fill.svg"
                })
                .size(px(if creates { 16. } else { 15. }))
                .text_color(if creates {
                    colors.btn_primary_text
                } else {
                    colors.text_primary
                }),
        )
        .child(t(if creates {
            "library.create_playlist"
        } else {
            "library.search_music"
        }))
        .on_click(move |_, _, cx| {
            Modals::global(cx).update(cx, |modals, cx| {
                if creates {
                    modals.open_create_playlist("", None, None, cx);
                } else {
                    modals.open_search(cx);
                }
            });
        });
    column(320., 14.)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .max_w(px(360.))
                .child(
                    div()
                        .text_size(text::HEADING)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(t(title)),
                )
                .child(
                    div()
                        .text_size(text::BODY)
                        .line_height(relative(1.625))
                        .text_color(colors.text_tertiary)
                        .child(t(description)),
                ),
        )
        .child(button)
        .into_any_element()
}
