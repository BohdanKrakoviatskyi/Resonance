//! Port of `PopularTracksSection.tsx`: a titled shelf of track and album cards.

use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{feed::Card, page::HomePage, section_heading::section_heading};
use crate::{
    features::artist::ArtistLink,
    i18n::t,
    models::{Track, TrackArtist},
    player::{DoubleClick, Player},
    router::{self, CollectionKind, Preview, Route},
    theme::{self, ActiveTheme as _, layout, radius},
    ui::{CoverImage, ExplicitBadge, ScrollableRow, ToastOptions, ToastVariant, show_toast},
};

/// What one card of a shelf stands for.
#[derive(Clone)]
pub enum Item {
    Track(Track),
    Album(Card),
}

fn credits(artists: &[TrackArtist]) -> String {
    artists
        .iter()
        .map(|artist| artist.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The square picture and the two lines under it, without behavior.
pub(super) fn card_frame(
    picture: impl IntoElement,
    title: SharedString,
    below: AnyElement,
    side: Pixels,
    cx: &App,
) -> [AnyElement; 2] {
    let colors = cx.colors();
    [
        div()
            .relative()
            .flex_none()
            .size(side)
            .rounded(radius::CONTROL)
            .bg(colors.border_alpha_14)
            .child(picture)
            .into_any_element(),
        div()
            .flex()
            .flex_col()
            .mt(px(8.))
            .child(
                div()
                    .truncate()
                    .text_size(theme::text::LABEL)
                    .line_height(px(20.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(title),
            )
            .child(below)
            .into_any_element(),
    ]
}

impl HomePage {
    /// Plays one track the way a click on its card does.
    pub(super) fn play_card_track(track: Track, cx: &mut App) {
        let context = SharedString::from(format!("{} Radio", track.title));
        let cover = SharedString::from(track.cover_url().to_owned());
        Player::global(cx).update(cx, |player, cx| {
            player.play_track(track.clone(), vec![track], Some(context), Some(cover), cx)
        });
    }

    /// A single click plays after a moment; a double click does what the settings say instead.
    fn click_track(&mut self, track: Track, clicks: usize, cx: &mut Context<Self>) {
        self.pending_play = None;
        if clicks >= 2 {
            let player = Player::global(cx);
            let behavior = player.update(cx, |player, cx| player.double_click(track.clone(), cx));
            let message = match behavior {
                DoubleClick::Play => return Self::play_card_track(track, cx),
                DoubleClick::Next => "common.play_next",
                DoubleClick::Queue => "common.added_to_queue",
            };
            let description = match track.artists_line() {
                artists if artists.is_empty() => track.title.clone(),
                artists => format!("{} — {artists}", track.title),
            };
            show_toast(
                cx,
                t(message),
                ToastVariant::Checkmark,
                ToastOptions::default().description(description),
            );
            return;
        }
        self.pending_play = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            this.update(cx, |this, cx| {
                this.pending_play = None;
                Self::play_card_track(track, cx);
            })
            .ok();
        }));
    }

    fn item_card(
        &self,
        section: &'static str,
        index: usize,
        item: Item,
        side: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = SharedString::from(format!("{section}-{index}"));
        let (title, cover, explicit, artists) = match &item {
            Item::Track(track) => (
                track.title.clone(),
                track.cover_url().to_owned(),
                track.explicit,
                track.artists.clone(),
            ),
            Item::Album(album) => (
                album.title.clone(),
                album.cover_url.clone(),
                false,
                album.artists.clone(),
            ),
        };
        let below = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .h(px(19.5))
            .text_size(theme::text::BODY)
            .line_height(px(19.5))
            .text_color(cx.colors().text_tertiary)
            .when(explicit, |line| {
                line.child(
                    div()
                        .flex_none()
                        .mr(px(6.))
                        .child(ExplicitBadge::new().md()),
                )
            })
            .child(ArtistLink::new(
                SharedString::from(format!("{group}-artists")),
                artists,
            ));
        let picture = CoverImage::new(cover)
            .size(side)
            .radius(radius::CONTROL)
            .hover_group(group.clone());
        let parts = card_frame(picture, title.into(), below.into_any_element(), side, cx);
        let menu_item = item.clone();
        div()
            .id(group.clone())
            .group(group)
            .flex_none()
            .w(side)
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, event: &ClickEvent, _, cx| match &item {
                    Item::Track(track) => this.click_track(track.clone(), event.click_count(), cx),
                    Item::Album(album) => router::navigate(
                        Route::Collection {
                            kind: CollectionKind::Album,
                            id: album.id.clone().into(),
                            preview: Preview {
                                title: Some(album.title.clone().into()),
                                subtitle: Some(credits(&album.artists).into()),
                                cover_url: Some(album.cover_url.clone().into()),
                            },
                        },
                        cx,
                    ),
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_menu(menu_item.clone().into(), event.position, cx);
                }),
            )
            .children(parts)
            .into_any_element()
    }

    /// Nothing for an empty list, so that one missing shelf leaves no gap.
    pub(super) fn shelf(
        &self,
        section: &'static str,
        title: &str,
        items: Vec<Item>,
        margin_top: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if items.is_empty() {
            return None;
        }
        let (_, side) = layout::cards(window.viewport_size());
        let cards: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(index, item)| self.item_card(section, index, item, side, cx))
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .child(section_heading(t(title), margin_top, cx))
                .child(
                    ScrollableRow::new(section)
                        .gap(layout::CARD_GAP)
                        .px(layout::PAGE_EDGE)
                        .mt(px(12.))
                        .children(cards),
                )
                .into_any_element(),
        )
    }

    /// The same cards as a wall of up to two whole rows.
    pub(super) fn wall(
        &self,
        section: &'static str,
        title: &str,
        items: Vec<Item>,
        margin_top: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if items.is_empty() {
            return None;
        }
        let (columns, side) = layout::cards(window.viewport_size());
        let shown = if items.len() > columns {
            (items.len() / columns).min(2) * columns
        } else {
            items.len()
        };
        let cards: Vec<AnyElement> = items
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(index, item)| self.item_card(section, index, item, side, cx))
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .child(section_heading(t(title), margin_top, cx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x(layout::CARD_GAP)
                        .gap_y(px(18.))
                        .px(layout::PAGE_EDGE)
                        .mt(px(12.))
                        .children(cards),
                )
                .into_any_element(),
        )
    }
}
