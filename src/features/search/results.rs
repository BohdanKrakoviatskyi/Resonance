//! The island under the bar: the filter chips and results (`SearchResultsList.tsx`).

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, svg,
};

use super::{
    SearchPanel,
    model::{Filter, Hit, HitKind},
    open::close_search,
};
use crate::{
    features::player::SongCard,
    i18n::t,
    state::SearchHistory,
    theme::{ActiveTheme as _, radius},
    ui::Button,
};

/// What the island lists right now.
pub(super) enum Rows {
    History,
    Hits(std::rc::Rc<Vec<Hit>>),
    Suggestions,
    Error(&'static str),
    Empty,
    /// One letter typed, or nothing to show yet.
    Nothing,
}

impl SearchPanel {
    pub(super) fn rows(&self) -> Rows {
        let query = self.query.trim();
        if query.is_empty() {
            return Rows::History;
        }
        if query.chars().count() < 2 {
            return Rows::Nothing;
        }
        if let Some(error) = self.error {
            return Rows::Error(error);
        }
        if self.filter == Filter::Users {
            return Rows::Empty;
        }
        match self.answers.get(&self.filter) {
            // the previous answer stays while the next one loads
            Some((_, hits)) if !hits.is_empty() => Rows::Hits(hits.clone()),
            Some((asked, _)) if asked == query => Rows::Empty,
            _ if !self.suggestions.is_empty() => Rows::Suggestions,
            _ => Rows::Nothing,
        }
    }

    pub(super) fn row_count(&self, cx: &App) -> usize {
        match self.rows() {
            Rows::History => SearchHistory::global(cx).read(cx).items().len(),
            Rows::Hits(hits) => hits.len(),
            Rows::Suggestions => self.suggestions.len(),
            _ => 0,
        }
    }

    /// Enter on a chosen row.
    pub(super) fn activate_row(&mut self, row: usize, cx: &mut Context<Self>) {
        match self.rows() {
            Rows::History => self.activate_remembered(row, cx),
            Rows::Hits(hits) => {
                if let Some(hit) = hits.get(row) {
                    self.activate(hit.clone(), cx);
                }
            }
            Rows::Suggestions => {
                if let Some(query) = self.suggestions.get(row) {
                    self.submit_query(query.clone(), cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn scroll_to_row(&self, row: usize) {
        // the history list has its heading as the first child
        let heading = usize::from(self.query.trim().is_empty());
        self.scroll.scroll_to_item(row + heading);
    }

    pub(super) fn island(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.rows();
        if matches!(rows, Rows::History) {
            return self.history(cx);
        }
        let body = match rows {
            Rows::Hits(hits) => {
                let cards: Vec<AnyElement> = hits
                    .iter()
                    .enumerate()
                    .map(|(row, hit)| self.hit_row(row, hit, cx))
                    .collect();
                scrolled(
                    "search-results",
                    &self.scroll,
                    cards,
                    cx.listener(|_, _, _, cx| cx.notify()),
                    cx,
                )
                .h_full()
                .into_any_element()
            }
            Rows::Suggestions => {
                let cards: Vec<AnyElement> = self
                    .suggestions
                    .iter()
                    .enumerate()
                    .map(|(row, text)| {
                        let query = text.clone();
                        self.query_row(("search-suggestion", row), row, text.clone().into(), cx)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.submit_query(query.clone(), cx);
                            }))
                            .into_any_element()
                    })
                    .collect();
                scrolled(
                    "search-suggestions",
                    &self.scroll,
                    cards,
                    cx.listener(|_, _, _, cx| cx.notify()),
                    cx,
                )
                .h_full()
                .into_any_element()
            }
            Rows::Empty => message(t("common.no_results"), t("common.try_another_search"), cx)
                .into_any_element(),
            Rows::Error(key) => message(t("common.no_results"), t(key), cx)
                .child(
                    div().mt(px(10.)).child(
                        Button::new("search-retry")
                            .label(t("offline.try_again"))
                            .secondary()
                            .on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
                    ),
                )
                .into_any_element(),
            _ => div().into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.filters(cx))
            .child(div().relative().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors().clone();
        let chips: Vec<_> = Filter::of(self.service)
            .iter()
            .copied()
            .enumerate()
            .map(|(index, filter)| {
                let active = filter == self.filter;
                let (ink, hover_ink, fill) = (
                    colors.text_secondary,
                    colors.text_primary,
                    colors.border_alpha_14,
                );
                let group: SharedString = format!("search-filter-{index}").into();
                div()
                    .id(("search-filter", index))
                    .group(group.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(7.))
                    .px(px(11.))
                    .py(px(7.))
                    .rounded(radius::ITEM)
                    .text_size(px(14.5))
                    .line_height(px(16.))
                    .cursor_pointer()
                    .map(|chip| {
                        if active {
                            chip.bg(fill)
                                .text_color(hover_ink)
                                .font_weight(gpui::FontWeight::MEDIUM)
                        } else {
                            chip.text_color(ink)
                                .hover(move |s| s.bg(fill).text_color(hover_ink))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
                    .child(
                        svg()
                            .path(filter.icon())
                            .size(px(15.))
                            .text_color(if active { hover_ink } else { ink })
                            .when(!active, |icon| {
                                icon.group_hover(group, move |s| s.text_color(hover_ink))
                            }),
                    )
                    .child(filter.label())
            })
            .collect();
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .gap(px(2.))
            .px(px(14.))
            .pt(px(12.))
            .pb(px(6.))
            .children(chips)
    }

    /// Frames a row, marking the one the arrow keys chose.
    pub(super) fn framed(&self, row: usize, card: impl IntoElement, cx: &App) -> gpui::Div {
        div()
            .flex_none()
            .w_full()
            .rounded(radius::ITEM)
            .when(self.selected == Some(row), |frame| {
                frame.bg(cx.colors().border_alpha_14)
            })
            .child(card)
    }

    fn hit_row(&self, row: usize, hit: &Hit, cx: &mut Context<Self>) -> AnyElement {
        let mut card = SongCard::new(("search-hit", row), hit.track.clone());
        match hit.kind {
            HitKind::Track => {
                card = card.show_source();
                if let Some(duration) = hit.duration() {
                    card = card.duration(duration);
                }
            }
            HitKind::Artist | HitKind::Profile => card = card.no_menu().circle(),
            HitKind::Album | HitKind::Playlist => card = card.no_menu(),
        }
        let panel = cx.weak_entity();
        let chosen = hit.clone();
        card = card
            .on_play(move |_: &mut Window, cx: &mut App| {
                let _ = panel.update(cx, |this, cx| this.activate(chosen.clone(), cx));
            })
            .on_navigate(|_, cx| close_search(cx));
        self.framed(row, card, cx).into_any_element()
    }
}

/// The centered two lines of an empty or failed search.
fn message(title: SharedString, detail: SharedString, cx: &App) -> gpui::Div {
    let colors = cx.colors();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h_full()
        .px(px(20.))
        .text_center()
        .child(
            div()
                .text_size(px(15.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(colors.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(colors.text_tertiary)
                .child(detail),
        )
}

/// A scrolling column of rows that fades out on the edges with more behind them.
pub(super) fn scrolled(
    id: &'static str,
    handle: &ScrollHandle,
    rows: Vec<AnyElement>,
    on_wheel: impl Fn(&gpui::ScrollEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Div {
    let panel = cx.colors().bg_panel;
    let scrolled = -handle.offset().y;
    let top = scrolled > px(0.5);
    let bottom = scrolled < handle.max_offset().y - px(1.);
    let fade = move |angle: f32| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(32.))
            .bg(linear_gradient(
                angle,
                linear_color_stop(panel, 0.),
                linear_color_stop(panel.opacity(0.), 1.),
            ))
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .child(
            div()
                .id(id)
                .flex()
                .flex_col()
                .gap(px(6.))
                .min_h_0()
                .h_full()
                .overflow_y_scroll()
                .track_scroll(handle)
                .on_scroll(on_wheel)
                .px(px(14.))
                .pt(px(8.))
                .pb(px(14.))
                .children(rows),
        )
        .when(top, |list| list.child(fade(180.).top_0()))
        .when(bottom, |list| list.child(fade(0.).bottom_0()))
}
