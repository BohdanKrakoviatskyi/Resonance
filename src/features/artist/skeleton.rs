//! `ArtistPageSkeleton.tsx`.

use gpui::{
    App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div, linear_color_stop,
    linear_gradient, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, radius},
    ui::Skeleton,
};

const TITLE_WIDTHS: [f32; 5] = [0.38, 0.46, 0.32, 0.42, 0.35];
const SUBTITLE_WIDTHS: [f32; 5] = [0.20, 0.26, 0.18, 0.24, 0.22];
const CARD_WIDTHS: [f32; 6] = [0.78, 0.88, 0.68, 0.82, 0.72, 0.85];

fn bar(id: (&'static str, usize), width: f32, height: f32, corner: f32) -> Skeleton {
    Skeleton::new()
        .id(id)
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(corner))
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
                .child(bar((row, index), 180., 180., 8.))
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(bar((row, index + 6), 180. * CARD_WIDTHS[index], 14., 4.))
                        .child(bar((row, index + 12), 46., 12., 4.)),
                )
        }))
}

fn hero(cx: &App) -> impl IntoElement {
    let page = cx.colors().bg_primary;
    let button = |index, width| bar(("artist-button", index), width, 32., 9.);
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .justify_end()
        .min_h(px(340.))
        .w_full()
        .overflow_hidden()
        .child(Skeleton::new().absolute().inset_0())
        // the fade of `mask-image`
        .child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .h(relative(0.65))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(page.opacity(0.), 0.),
                    linear_color_stop(page, 1.),
                )),
        )
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .px(px(24.))
                .pb(px(20.))
                .child(
                    Skeleton::new()
                        .h(px(44.))
                        .w(relative(0.3))
                        .rounded(radius::CONTROL),
                )
                .child(
                    Skeleton::new()
                        .mt(px(10.))
                        .h(px(18.))
                        .w(relative(0.16))
                        .rounded(crate::theme::radius::CONTROL),
                )
                .child(
                    div()
                        .mt(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(button(0, 112.))
                        .children((1..4).map(|index| button(index, 52.))),
                ),
        )
}

#[derive(IntoElement, Default)]
pub struct ArtistPageSkeleton;

impl RenderOnce for ArtistPageSkeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let rows = (0..5).map(|index| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .h(px(52.))
                .px(px(12.))
                .child(bar(("row-number", index), 16., 14., 3.))
                .child(bar(("row-cover", index), 40., 40., 12.))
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
                                .w(relative(TITLE_WIDTHS[index]))
                                .rounded(crate::theme::radius::XS),
                        )
                        .child(
                            Skeleton::new()
                                .id(("row-subtitle", index))
                                .h(px(12.))
                                .w(relative(SUBTITLE_WIDTHS[index]))
                                .rounded(crate::theme::radius::XS),
                        ),
                )
                .child(bar(("row-time", index), 36., 12., 4.))
        });
        let heading = |id, width| bar((id, 0), width, 22., 5.).mb(px(16.));
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(hero(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(px(24.))
                    .pt(px(28.))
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
