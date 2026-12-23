//! `SearchHistoryList.tsx`: the recent queries and opened results.

use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::{
    SearchPanel,
    model::{Hit, HitKind},
    open::close_search,
    results::scrolled,
};
use crate::{
    features::player::SongCard,
    i18n::t,
    state::{SearchHistory, search_history_store::SearchHistoryItem},
    theme::{ActiveTheme as _, radius},
};

fn forget(id: String, cx: &mut App) {
    SearchHistory::global(cx).update(cx, |history, cx| history.remove_item(&id, cx));
}

/// The cross at the end of a remembered row.
fn remove_button(row: usize, id: String, cx: &App) -> impl IntoElement + use<> {
    let colors = cx.colors();
    let (ink, strong) = (colors.text_tertiary, colors.text_primary);
    div()
        .id(("search-forget", row))
        .group("search-forget")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded(crate::theme::radius::CONTROL)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            forget(id.clone(), cx);
        })
        .child(
            svg()
                .path("icons/mingcute/close-line.svg")
                .size(px(16.))
                .text_color(ink)
                .group_hover("search-forget", move |s| s.text_color(strong)),
        )
}

impl SearchPanel {
    pub(super) fn activate_remembered(&mut self, row: usize, cx: &mut Context<Self>) {
        let item = SearchHistory::global(cx).read(cx).items().get(row).cloned();
        let Some(item) = item else { return };
        match Hit::remembered(&item) {
            Some(hit) => self.activate(hit, cx),
            None => self.submit_query(item.title, cx),
        }
    }

    /// A magnifier and a text: a recent query or a suggestion.
    pub(super) fn query_row(
        &self,
        id: impl Into<ElementId>,
        row: usize,
        text: SharedString,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = cx.colors();
        let fill = colors.border_alpha_14;
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .min_w_0()
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |s| s.bg(fill))
            .when(self.selected == Some(row), |d| d.bg(fill))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(12.))
                    .min_w_0()
                    .pl(px(12.))
                    .py(px(9.))
                    .child(
                        svg()
                            .path("icons/mingcute/search3-line.svg")
                            .flex_none()
                            .size(px(17.))
                            .text_color(colors.text_tertiary),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.5))
                            .text_color(colors.text_primary)
                            .child(text),
                    ),
            )
    }

    fn remembered_row(
        &self,
        row: usize,
        item: &SearchHistoryItem,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let remove = remove_button(row, item.id.clone(), cx);
        let Some(hit) = Hit::remembered(item) else {
            let query = item.title.clone();
            return self
                .query_row(("search-query", row), row, item.title.clone().into(), cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.submit_query(query.clone(), cx);
                }))
                .child(remove)
                .into_any_element();
        };
        let mut card = SongCard::new(("search-recent", row), hit.track.clone()).trailing(remove);
        if matches!(hit.kind, HitKind::Artist | HitKind::Profile) {
            card = card.circle();
        }
        if hit.kind == HitKind::Track {
            if let Some(duration) = item.duration.clone() {
                card = card.duration(duration);
            }
        } else {
            card = card.no_menu();
            if let Some(subtitle) = item.subtitle.clone() {
                card = card.subtitle(div().truncate().child(SharedString::from(subtitle)));
            }
        }
        let panel = cx.weak_entity();
        card = card
            .on_play(move |_: &mut Window, cx: &mut App| {
                let _ = panel.update(cx, |this, cx| this.activate(hit.clone(), cx));
            })
            .on_navigate(|_, cx| close_search(cx));
        self.framed(row, card, cx).into_any_element()
    }

    pub(super) fn history(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let items = SearchHistory::global(cx).read(cx).items().to_vec();
        let colors = cx.colors().clone();
        let strong = colors.text_primary;
        let heading = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .px(px(6.))
            .pt(px(4.))
            // the list's gap makes up the rest of the 10px
            .pb(px(4.))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(colors.text_secondary)
                    .child(t("common.recent_searches")),
            )
            .child(
                div()
                    .id("search-clear-history")
                    .text_size(px(13.))
                    .text_color(colors.text_tertiary)
                    .cursor_pointer()
                    .hover(move |s| s.text_color(strong))
                    .on_click(|_, _, cx| {
                        SearchHistory::global(cx).update(cx, |history, cx| history.clear(cx));
                    })
                    .child(t("common.clear_recent")),
            );
        let mut rows = vec![heading.into_any_element()];
        for (row, item) in items.iter().enumerate() {
            rows.push(self.remembered_row(row, item, cx));
        }
        scrolled(
            "search-history",
            &self.scroll,
            rows,
            cx.listener(|_, _, _, cx| cx.notify()),
            cx,
        )
        .max_h(px(480.))
        .into_any_element()
    }
}
