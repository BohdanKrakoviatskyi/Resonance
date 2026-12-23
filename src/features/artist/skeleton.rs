//! `ArtistPageSkeleton.tsx`.

use gpui::{
    App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div, px, relative,
};

use super::banner;
use crate::{theme::layout, ui::Skeleton};

const TITLE_WIDTHS: [f32; 5] = [0.38, 0.46, 0.32, 0.42, 0.35];
const SUBTITLE_WIDTHS: [f32; 5] = [0.20, 0.26, 0.18, 0.24, 0.22];
const CARD_WIDTHS: [f32; 6] = [0.78, 0.88, 0.68, 0.82, 0.72, 0.85];

fn bar(id: (&'static str, usize), width: f32, height: f32) -> Skeleton {
    Skeleton::new()
        .id(id)
        .flex_none()
        .w(px(width))
        .h(px(height))
}

fn cards(row: &'static str) -> impl IntoElement {
    div()
        .flex()
        .gap(px(16.))
        .overflow_hidden()
        .pb(px(10.))
        .children((0..6).map(move |index| {
            div()
                .flex_none()
                .w(px(180.))
                .child(bar((row, index), 180., 180.))
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(bar((row, index + 6), 180. * CARD_WIDTHS[index], 14.))
                        .child(bar((row, index + 12), 46., 12.)),
                )
        }))
}

fn hero() -> impl IntoElement {
    let button = |index, width| bar(("artist-button", index), width, 40.);
    div()
        .flex()
        .flex_none()
        .h(px(banner::HEIGHT))
        .w_full()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .justify_end()
                .px(layout::PAGE_EDGE)
                .pb(px(12.))
                .child(Skeleton::new().h(px(64.)).w(relative(0.7)))
                .child(Skeleton::new().mt(px(12.)).h(px(18.)).w(relative(0.4)))
                .child(
                    div()
                        .mt(px(24.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(button(0, 124.))
                        .children((1..4).map(|index| button(index, 40.))),
                ),
        )
        .child(
            div()
                .flex_none()
                .w(relative(banner::PHOTO))
                .h_full()
                .child(Skeleton::new().size_full()),
        )
}

#[derive(IntoElement, Default)]
pub struct ArtistPageSkeleton;

impl RenderOnce for ArtistPageSkeleton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let rows = (0..5).map(|index| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .h(px(52.))
                .px(px(12.))
                .child(bar(("row-number", index), 16., 14.))
                .child(bar(("row-cover", index), 40., 40.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .child(
                            Skeleton::new()
                                .id(("row-title", index))
                                .h(px(14.))
                                .w(relative(TITLE_WIDTHS[index])),
                        )
                        .child(
                            Skeleton::new()
                                .id(("row-subtitle", index))
                                .h(px(12.))
                                .w(relative(SUBTITLE_WIDTHS[index])),
                        ),
                )
                .child(bar(("row-time", index), 36., 12.))
        });
        let heading = |id, width| bar((id, 0), width, 22.).mb(px(16.));
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(hero())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(px(32.))
                    .pt(px(36.))
                    .gap(px(40.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(heading("heading-songs", 160.))
                            .child(div().flex().flex_col().gap(px(4.)).children(rows)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(heading("heading-albums", 130.))
                            .child(cards("albums-skeleton")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(heading("heading-singles", 150.))
                            .child(cards("singles-skeleton")),
                    ),
            )
    }
}
