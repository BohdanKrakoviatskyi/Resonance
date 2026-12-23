//! `CollectionPageSkeleton.tsx`: the banner with what the preview knows, and ten rows.

use gpui::{
    App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::{
    router::{CollectionKind, Preview},
    theme::{ActiveTheme as _, radius},
    ui::{CoverBannerSkeleton, CoverImage, Skeleton},
};

const TITLE_WIDTHS: [f32; 8] = [0.38, 0.48, 0.32, 0.44, 0.54, 0.36, 0.46, 0.40];
const ARTIST_WIDTHS: [f32; 8] = [0.22, 0.28, 0.18, 0.24, 0.30, 0.20, 0.26, 0.22];

#[derive(IntoElement)]
pub struct CollectionPageSkeleton {
    kind: CollectionKind,
    preview: Preview,
}

impl CollectionPageSkeleton {
    pub fn new(kind: CollectionKind, preview: Preview) -> Self {
        Self { kind, preview }
    }
}

fn block(width: gpui::Pixels, height: f32) -> Skeleton {
    Skeleton::new()
        .flex_none()
        .w(width)
        .h(px(height))
        .rounded(crate::theme::radius::XS)
}

fn row(index: usize, album: bool) -> impl IntoElement {
    let lead = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(48.))
        .map(|lead| {
            if album {
                lead.child(
                    Skeleton::new()
                        .id(("lead", index))
                        .w(px(18.))
                        .h(px(14.))
                        .rounded(crate::theme::radius::XS),
                )
            } else {
                lead.child(
                    Skeleton::new()
                        .id(("lead", index))
                        .size_full()
                        .rounded(radius::CONTROL),
                )
            }
        });
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(64.))
        .p(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .flex_1()
                .min_w_0()
                .child(lead)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .child(
                            Skeleton::new()
                                .id(("title", index))
                                .h(px(15.))
                                .w(relative(TITLE_WIDTHS[index % 8]))
                                .rounded(crate::theme::radius::XS),
                        )
                        .child(
                            Skeleton::new()
                                .id(("artist", index))
                                .h(px(13.))
                                .w(relative(ARTIST_WIDTHS[index % 8]))
                                .rounded(crate::theme::radius::XS),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .pr(px(8.))
                .child(block(px(36.), 13.).id(("time", index)))
                .child(
                    block(px(32.), 32.)
                        .id(("more", index))
                        .rounded(radius::CONTROL),
                ),
        )
}

impl RenderOnce for CollectionPageSkeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let album = self.kind == CollectionKind::Album;
        let cover = self.preview.cover_url.clone();
        let banner = CoverBannerSkeleton::new("collection-banner-skeleton")
            .color_source(cover.clone())
            .title(self.preview.title)
            .subtitle(self.preview.subtitle)
            .when_some(cover, |banner, url| {
                banner.artwork(
                    CoverImage::new(url)
                        .display_size(px(140.))
                        .radius(crate::theme::radius::CONTROL),
                )
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(20.))
            .overflow_hidden()
            .child(div().flex_none().child(banner))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .mx(px(24.))
                    .mb(px(8.))
                    .rounded(crate::theme::radius::XL2)
                    .bg(cx.colors().border_alpha_14)
                    .flex()
                    .flex_col()
                    .children((0..10).map(|index| row(index, album))),
            )
    }
}
