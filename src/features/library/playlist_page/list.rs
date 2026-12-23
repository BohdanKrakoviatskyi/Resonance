//! The rows of the playlist page: only those in view are built, and they are dragged into order.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Point, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _,
    px, svg,
};

use super::{PlaylistPage, tracks::TrackSort};
use crate::{
    features::player::{PlaylistRef, SongCard},
    i18n::{t, t_with},
    models::{Cover, Track},
    state::Library,
    theme::{ActiveTheme as _, radius, text},
    ui::{FloatingDragCard, ReorderDropPlaceholder},
    util::format,
};

/// Height of a row with its 2px margins.
const ROW: f32 = 68.;
/// Rows built beyond each edge of the view.
const OVERSCAN: usize = 8;
/// `mx-[24px]` of the panel plus its `p-[4px]`.
const PANEL_MARGIN: f32 = 24.;
const PANEL_PADDING: f32 = 4.;
const DRAG_START: f32 = 6.;
const EDGE: f32 = 80.;
const MAX_SPEED: f32 = 22.;
/// The click that ends a drag plays nothing.
const CLICK_AFTER_DRAG: Duration = Duration::from_millis(100);
/// Height of the banner before it has been laid out.
const HERO_GUESS: f32 = 236.;

/// A row held by the pointer.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drag {
    from: usize,
    to: usize,
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    grab: Point<Pixels>,
    active: bool,
    /// When it was let go.
    ended: Option<Instant>,
}

/// The one scroller of the page: the banner and the rows.
pub(super) fn scroller(handle: &ScrollHandle) -> Stateful<gpui::Div> {
    div()
        .id("playlist-scroll")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(handle)
}

/// The rows to build for a list whose top is `scrolled` pixels above the view's.
fn window_of(scrolled: f32, viewport: f32, count: usize) -> std::ops::Range<usize> {
    let first = ((scrolled / ROW).floor().max(0.) as usize).saturating_sub(OVERSCAN);
    let last = ((scrolled + viewport) / ROW).ceil().max(0.) as usize + OVERSCAN;
    first.min(count)..last.min(count)
}

/// The slot under `y` pixels below the list's top, keeping the current one near a border.
fn drop_slot(y: f32, current: usize, count: usize) -> usize {
    let slot = ((y / ROW).floor().max(0.) as usize).min(count.saturating_sub(1));
    let progress = y / ROW - slot as f32;
    if (slot > current && progress < 0.25) || (slot < current && progress > 0.75) {
        current
    } else {
        slot
    }
}

/// Where row `index` is drawn while `from` hovers over `to`.
fn shifted(index: usize, from: usize, to: usize) -> f32 {
    let base = index as f32 * ROW;
    if index > from && index <= to {
        base - ROW
    } else if index >= to && index < from {
        base + ROW
    } else {
        base
    }
}

impl PlaylistPage {
    fn hero_height(&self) -> f32 {
        self.scroll
            .bounds_for_item(0)
            .map_or(HERO_GUESS, |bounds| f32::from(bounds.size.height))
    }

    /// The top of the first row, in window coordinates.
    fn list_top(&self) -> Pixels {
        self.scroll.bounds().top() + self.scroll.offset().y + px(self.hero_height() + PANEL_PADDING)
    }

    /// Scrolls while a row is dragged near an edge, and to the playing track when the page opens.
    pub(super) fn drive_scroll(&mut self, window: &mut Window) {
        let bounds = self.scroll.bounds();
        if bounds.size.height <= px(0.) {
            if self.reveal_current {
                window.request_animation_frame();
            }
            return;
        }
        if self.reveal_current {
            self.reveal_current = false;
            let row = self.current.as_ref().and_then(|current| {
                self.visible
                    .iter()
                    .position(|ix| self.sorted.get(*ix).is_some_and(|t| t.id == *current))
            });
            if let Some(row) = row {
                let center = self.hero_height() + PANEL_PADDING + (row as f32 + 0.5) * ROW;
                let top = (center - f32::from(bounds.size.height) / 2.)
                    .min(f32::from(self.scroll.max_offset().y))
                    .max(0.);
                self.scroll.set_offset(point(px(0.), px(-top)));
            }
        }
        let Some(drag) = self.drag.filter(|drag| drag.active && drag.ended.is_none()) else {
            return;
        };
        let y = f32::from(drag.pointer.y);
        let (top, bottom) = (
            f32::from(bounds.top()) + EDGE,
            f32::from(bounds.bottom()) - EDGE,
        );
        let speed = |distance: f32| (distance.min(EDGE) / EDGE).powi(2) * MAX_SPEED + 2.;
        let delta = if y < top {
            -speed(top - y)
        } else if y > bottom {
            speed(y - bottom)
        } else {
            0.
        };
        if delta != 0. {
            let max = f32::from(self.scroll.max_offset().y);
            let next = (f32::from(self.scroll.offset().y) - delta).clamp(-max, 0.);
            self.scroll.set_offset(point(px(0.), px(next)));
            self.update_slot();
            window.request_animation_frame();
        }
    }

    /// Reordering a filtered or sorted view would be ambiguous.
    fn can_reorder(&self) -> bool {
        !self.is_likes() && self.query.is_empty() && self.sort == TrackSort::Default
    }

    fn grab(&mut self, index: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        let origin = point(
            self.scroll.bounds().left() + px(PANEL_MARGIN + PANEL_PADDING),
            self.list_top() + px(index as f32 * ROW),
        );
        self.drag = Some(Drag {
            from: index,
            to: index,
            start: event.position,
            pointer: event.position,
            grab: event.position - origin,
            active: false,
            ended: None,
        });
        cx.notify();
    }

    fn update_slot(&mut self) {
        let top = self.list_top();
        let count = self.sorted.len();
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.active) {
            drag.to = drop_slot(f32::from(drag.pointer.y - top), drag.to, count);
        }
    }

    pub(super) fn drag_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.ended.is_none()) else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            return self.drag_end(cx);
        }
        drag.pointer = event.position;
        let moved = event.position - drag.start;
        if !drag.active && f32::from(moved.x).hypot(f32::from(moved.y)) >= DRAG_START {
            drag.active = true;
        }
        if drag.active {
            self.update_slot();
            cx.notify();
        }
    }

    pub(super) fn drag_end(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.ended.is_none()) else {
            return;
        };
        if !drag.active {
            self.drag = None;
            return cx.notify();
        }
        drag.ended = Some(Instant::now());
        drag.active = false;
        let (from, to) = (drag.from, drag.to);
        if from != to {
            // the library observer clears the drag and rebuilds the rows
            let id = self.id.clone();
            Library::global(cx).update(cx, |library, cx| {
                library.move_playlist_item(&id, from, to, cx);
            });
        }
        cx.notify();
    }

    fn drag_blocks_click(&self) -> bool {
        self.drag.is_some_and(|drag| {
            drag.active || drag.ended.is_some_and(|at| at.elapsed() < CLICK_AFTER_DRAG)
        })
    }

    /// The row of `sorted[index]`; `floating` is the copy under the pointer.
    fn card(
        &self,
        index: usize,
        track: &Track,
        floating: bool,
        cx: &mut Context<Self>,
    ) -> SongCard {
        let id = SharedString::from(match &track.playlist_item_id {
            Some(item) => format!("row-{item}-{floating}"),
            None => format!("row-{}-{index}-{floating}", track.id),
        });
        let mut shown = track.clone();
        if shown.cover_url().is_empty()
            && let Some(url) = self.cover_url()
        {
            shown.cover = Some(Cover {
                url: url.to_string(),
                ..Default::default()
            });
        }
        let mut card = SongCard::new(id, shown);
        if track.duration_ms > 0 {
            card = card.duration(format::duration(track.duration_ms));
        }
        if !self.is_likes()
            && let Some(view) = &self.view
        {
            card = card.playlist(PlaylistRef {
                id: self.id.clone(),
                item_id: track.playlist_item_id.clone().map(Into::into),
                title: view.title.clone(),
            });
        }
        if floating {
            return card;
        }
        if !self.query.is_empty() {
            card = card.highlight(self.query.clone());
        }
        let context = if self.is_likes() {
            self.view
                .as_ref()
                .map(|view| view.title.clone())
                .unwrap_or_default()
        } else {
            self.queue_context()
        };
        let page = cx.entity().downgrade();
        let played = track.clone();
        card = card.on_play(move |_, cx: &mut App| {
            let _ = page.update(cx, |this, cx| {
                if !this.drag_blocks_click() {
                    this.play_track(played.clone(), context.clone(), cx);
                }
            });
        });
        if self.can_reorder() && track.playlist_item_id.is_some() {
            let page = cx.entity().downgrade();
            card = card.on_grab(move |event, _, cx| {
                let _ = page.update(cx, |this, cx| this.grab(index, event, cx));
            });
        }
        card
    }

    fn empty_state(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let column = |fraction: f32, gap: f32| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_center()
                .gap(px(gap))
                .min_h(window.viewport_size().height * fraction)
        };
        let glyph = |path: &'static str, size: f32, color| {
            svg().path(path).size(px(size)).text_color(color)
        };
        if self.sorted.is_empty()
            && let Some(notice) = self.likes_notice(cx)
        {
            return Some(column(0.5, 12.).child(notice).into_any_element());
        }
        let colors = cx.colors();
        if self.sorted.is_empty() {
            return Some(
                column(0.5, 12.)
                    .child(glyph(
                        "icons/mingcute/playlist-fill.svg",
                        40.,
                        colors.border_alpha_33,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(text::TITLE)
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(t("playlist.empty_title")),
                            )
                            .child(
                                div()
                                    .text_size(text::BODY)
                                    .text_color(colors.text_tertiary)
                                    .child(t("playlist.empty_subtitle")),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if !self.visible.is_empty() {
            return None;
        }
        let primary = colors.text_primary;
        Some(
            column(0.4, 10.)
                .child(glyph(
                    "icons/mingcute/search2-line.svg",
                    32.,
                    colors.text_tertiary.opacity(0.7),
                ))
                .child(
                    div()
                        .max_w(px(360.))
                        .truncate()
                        .text_size(text::LABEL)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(t_with("track_search.no_results", &[("query", &self.query)])),
                )
                .child(
                    div()
                        .id("playlist-search-reset")
                        .cursor_pointer()
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary)
                        .hover(move |s| s.text_color(primary))
                        .child(t("track_search.clear"))
                        .on_click(cx.listener(|this, _, _, cx| this.clear_search(cx))),
                )
                .into_any_element(),
        )
    }

    /// The panel of rows under the banner.
    pub(super) fn render_list(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let panel = div()
            .mx(px(PANEL_MARGIN))
            .mb(px(24.))
            .overflow_hidden()
            .rounded(crate::theme::radius::XL2)
            .bg(colors.fill_subtle)
            .p(px(PANEL_PADDING));
        if let Some(empty) = self.empty_state(window, cx) {
            return panel.child(empty);
        }
        let count = self.visible.len();
        let measured = f32::from(self.scroll.bounds().size.height);
        let viewport = if measured > 0. {
            measured
        } else {
            f32::from(window.viewport_size().height)
        };
        let scrolled = -f32::from(self.scroll.offset().y) - self.hero_height() - PANEL_PADDING;
        let drag = self.drag.filter(|drag| drag.active);
        let placeholder = drag.map(|drag| {
            div()
                .absolute()
                .left_0()
                .top(px(drag.to as f32 * ROW))
                .w_full()
                .h(px(ROW))
                .py(px(2.))
                .child(ReorderDropPlaceholder::new())
        });
        let sorted = self.sorted.clone();
        let rows: Vec<AnyElement> = window_of(scrolled, viewport, count)
            .filter_map(|row| {
                let index = *self.visible.get(row)?;
                let track = sorted.get(index)?;
                let current = self.current.as_deref() == Some(track.id.as_str());
                let dragged = drag.is_some_and(|drag| drag.from == index);
                let top = drag.map_or(row as f32 * ROW, |drag| shifted(index, drag.from, drag.to));
                let (fill, hover) = (colors.fill, colors.fill_subtle);
                Some(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(top))
                        .w_full()
                        .h(px(ROW))
                        .py(px(2.))
                        .when(dragged, |row| row.opacity(0.))
                        .child(
                            div()
                                .id(("playlist-row", index))
                                .size_full()
                                .rounded(radius::ITEM)
                                .map(|row| {
                                    if current {
                                        row.bg(fill)
                                    } else {
                                        row.hover(move |s| s.bg(hover))
                                    }
                                })
                                .child(self.card(index, track, false, cx)),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        panel.child(
            div()
                .relative()
                .w_full()
                .h(px(count as f32 * ROW))
                .children(placeholder)
                .children(rows),
        )
    }

    pub(super) fn render_floating(&self, cx: &mut Context<Self>) -> Option<FloatingDragCard> {
        let drag = self.drag.filter(|drag| drag.active)?;
        let track = self.sorted.get(drag.from)?.clone();
        let width = self.scroll.bounds().size.width - px(2. * (PANEL_MARGIN + PANEL_PADDING));
        Some(
            FloatingDragCard::new(drag.pointer, drag.grab, width)
                .child(self.card(drag.from, &track, true, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_rows_in_view_and_moves_the_others_aside() {
        assert_eq!(window_of(-236., 700., 5000), 0..15);
        assert_eq!(window_of(68_000., 680., 5000), 992..1018);
        assert_eq!(window_of(900_000., 700., 10), 10..10);
        assert_eq!(drop_slot(140., 1, 10), 1);
        assert_eq!(drop_slot(200., 1, 10), 2);
        assert_eq!(drop_slot(9_000., 1, 10), 9);
        assert_eq!(shifted(2, 0, 2), ROW);
        assert_eq!(shifted(0, 2, 0), ROW);
        assert_eq!(shifted(3, 0, 2), 3. * ROW);
    }
}
