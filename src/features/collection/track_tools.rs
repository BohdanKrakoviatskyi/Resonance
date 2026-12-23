//! The in-page track search and sort of `TrackSearch.tsx` and `TrackSort.tsx`.

use gpui::{
    App, Entity, Focusable as _, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    svg,
};

use crate::{
    i18n::{t, t_with},
    models::Track,
    theme::{ActiveTheme as _, text},
    ui::{TextInput, find_highlight_ranges, hero_glass},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOption {
    #[default]
    Default,
    Added,
    Title,
    Duration,
    Popularity,
}

impl SortOption {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Default => "track_sort.default",
            Self::Added => "track_sort.added",
            Self::Title => "track_sort.title",
            Self::Duration => "track_sort.duration",
            Self::Popularity => "track_sort.popularity",
        }
    }
}

/// "Added" only when some track has a date.
pub fn sort_options(tracks: &[Track]) -> Vec<SortOption> {
    use SortOption::*;
    let dated = tracks.iter().any(|track| track.added_at.is_some());
    [Default, Added, Title, Duration, Popularity]
        .into_iter()
        .filter(|option| *option != Added || dated)
        .collect()
}

/// Case-insensitive, with runs of digits compared as numbers (`numeric: true`).
fn natural_key(text: &str) -> Vec<(u64, String)> {
    let mut key: Vec<(u64, String)> = Vec::new();
    let mut digits = false;
    for c in text.chars().flat_map(char::to_lowercase) {
        let digit = c.is_ascii_digit();
        if key.is_empty() || digit != digits {
            key.push((0, String::new()));
            digits = digit;
        }
        if let Some(part) = key.last_mut() {
            match c.to_digit(10) {
                Some(value) => part.0 = part.0.saturating_mul(10).saturating_add(value.into()),
                None => part.1.push(c),
            }
        }
    }
    key
}

/// Indices of `tracks` in the order of `option`; ties keep the source order.
pub fn sorted_order(tracks: &[Track], option: SortOption) -> Vec<usize> {
    let mut order: Vec<usize> = (0..tracks.len()).collect();
    match option {
        SortOption::Default => {}
        SortOption::Title => order.sort_by_cached_key(|&ix| natural_key(&tracks[ix].title)),
        SortOption::Duration => order.sort_by_key(|&ix| tracks[ix].duration_ms),
        // newest first; RFC 3339 strings order as their times
        SortOption::Added => order.sort_by(|&a, &b| tracks[b].added_at.cmp(&tracks[a].added_at)),
        SortOption::Popularity => {
            order.sort_by_key(|&ix| std::cmp::Reverse(tracks[ix].plays.unwrap_or(0)))
        }
    }
    order
}

/// Every word of the query is somewhere in the title, the artists or the album.
pub fn matches(track: &Track, query: &str) -> bool {
    let haystack = format!(
        "{} {} {}",
        track.title,
        track.artists_line(),
        track
            .album
            .as_ref()
            .map_or("", |album| album.title.as_str())
    );
    query
        .split_whitespace()
        .all(|word| !find_highlight_ranges(&haystack, word).is_empty())
}

/// The 220px search box of the banner. `found` is the number of matches while filtering.
pub fn search_field(
    input: &Entity<TextInput>,
    found: Option<usize>,
    total: usize,
    cx: &App,
) -> gpui::Div {
    let colors = cx.colors().clone();
    let has_query = !input.read(cx).text().trim().is_empty();
    let clear = input.clone();
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(32.))
        .w(px(220.))
        .gap(px(8.))
        .px(px(10.))
        .rounded(crate::theme::radius::CONTROL)
        .bg(hero_glass(cx))
        .child(
            svg()
                .path("icons/mingcute/search2-line.svg")
                .size(px(16.))
                .flex_none()
                .text_color(colors.text_secondary),
        )
        .child(div().flex_1().min_w_0().child(input.clone()))
        .when_some(found.filter(|_| has_query), |field, found| {
            let count = t_with(
                "track_search.count",
                &[("count", &found.to_string()), ("total", &total.to_string())],
            );
            field.child(
                div()
                    .flex_none()
                    .text_size(text::CAPTION)
                    .text_color(colors.text_tertiary)
                    .child(count),
            )
        })
        .when(has_query, |field| {
            field.child(
                div()
                    .id("track-search-clear")
                    .group("track-search-clear")
                    .flex_none()
                    .mr(px(-2.))
                    .cursor_pointer()
                    .child(
                        svg()
                            .path("icons/mingcute/close-circle-fill.svg")
                            .size(px(15.))
                            .text_color(colors.text_tertiary)
                            .group_hover("track-search-clear", move |icon| {
                                icon.text_color(colors.text_primary)
                            }),
                    )
                    // keeps the focus in the field while clearing
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    })
                    .on_click(move |_, window, cx| {
                        clear.update(cx, |input, cx| {
                            input.set_text("", cx);
                            cx.emit(crate::ui::TextInputEvent::Change(String::new()));
                        });
                        let focus = clear.read(cx).focus_handle(cx);
                        window.focus(&focus, cx);
                    }),
            )
        })
}

/// What the list shows when nothing matches.
pub fn search_empty(
    query: &str,
    input: &Entity<TextInput>,
    window: &Window,
    cx: &App,
) -> gpui::Div {
    let colors = cx.colors().clone();
    let input = input.clone();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .min_h(window.viewport_size().height * 0.4)
        .child(
            svg()
                .path("icons/mingcute/search2-line.svg")
                .size(px(32.))
                .text_color(colors.text_tertiary.opacity(0.32)),
        )
        .child(
            div()
                .max_w(px(360.))
                .truncate()
                .text_size(text::LABEL)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .child(t_with("track_search.no_results", &[("query", query)])),
        )
        .child(
            div()
                .id("track-search-empty-clear")
                .cursor_pointer()
                .text_size(text::BODY)
                .text_color(colors.text_tertiary)
                .hover(move |style| style.text_color(colors.text_primary))
                .child(t("track_search.clear"))
                .on_click(move |_, _, cx| {
                    input.update(cx, |input, cx| {
                        input.set_text("", cx);
                        cx.emit(crate::ui::TextInputEvent::Change(String::new()));
                    });
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, duration_ms: u64, plays: Option<u64>) -> Track {
        Track {
            title: title.into(),
            duration_ms,
            plays,
            ..Track::default()
        }
    }

    #[test]
    fn orders() {
        let tracks = [
            track("Track 10", 3, Some(1)),
            track("track 2", 1, None),
            track("Alpha", 2, Some(9)),
        ];
        assert_eq!(sorted_order(&tracks, SortOption::Default), [0, 1, 2]);
        assert_eq!(sorted_order(&tracks, SortOption::Title), [2, 1, 0]);
        assert_eq!(sorted_order(&tracks, SortOption::Duration), [1, 2, 0]);
        assert_eq!(sorted_order(&tracks, SortOption::Popularity), [2, 0, 1]);
        assert!(!sort_options(&tracks).contains(&SortOption::Added));
        assert!(matches(&tracks[0], "10 trac"));
        assert!(!matches(&tracks[0], "alpha"));
    }
}
