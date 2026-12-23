//! `EntityHeroSkeleton.tsx`.

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, radius},
    ui::{HERO_COVER, Skeleton, hero_subtitle_line, page_title},
};

/// [`crate::ui::EntityHero`] while the page loads; a preview fills in what is known.
#[derive(IntoElement, Default)]
pub struct EntityHeroSkeleton {
    cover: Option<AnyElement>,
    title: Option<SharedString>,
    subtitle: Option<SharedString>,
}

impl EntityHeroSkeleton {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cover(mut self, cover: impl IntoElement) -> Self {
        self.cover = Some(cover.into_any_element());
        self
    }

    pub fn title(mut self, title: Option<SharedString>) -> Self {
        self.title = title;
        self
    }

    pub fn subtitle(mut self, subtitle: Option<SharedString>) -> Self {
        self.subtitle = subtitle;
        self
    }
}

pub(crate) fn button_block(width: f32) -> Skeleton {
    Skeleton::new()
        .id(("hero-button", width as u64))
        .h(px(40.))
        .w(px(width))
        .rounded(crate::theme::radius::CONTROL)
}

impl RenderOnce for EntityHeroSkeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let subtitle = self.title.as_ref().and(self.subtitle);
        let title = match self.title {
            Some(title) => page_title(title, cx).into_any_element(),
            None => Skeleton::new()
                .h(px(64.))
                .w(relative(0.4))
                .rounded(radius::CONTROL)
                .into_any_element(),
        };
        let subtitle = match subtitle {
            Some(subtitle) => hero_subtitle_line(subtitle, cx)
                .mt(px(4.))
                .into_any_element(),
            None => Skeleton::new()
                .mt(px(8.))
                .h(px(18.))
                .w(relative(0.2))
                .rounded(crate::theme::radius::CONTROL)
                .into_any_element(),
        };
        let buttons = |widths: [f32; 3], count: usize| {
            div().flex().items_center().gap(px(8.)).children(
                widths
                    .into_iter()
                    .take(count)
                    .enumerate()
                    .map(|(index, width)| {
                        div().child(button_block(width).id(("hero-action", index)))
                    }),
            )
        };
        div()
            .flex()
            .w_full()
            .items_end()
            .gap(px(28.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(HERO_COVER)
                    .overflow_hidden()
                    .rounded(crate::theme::radius::CONTROL)
                    .bg(cx.colors().border_alpha_14)
                    .child(self.cover.unwrap_or_else(|| {
                        Skeleton::new()
                            .size_full()
                            .rounded(crate::theme::radius::CONTROL)
                            .into_any_element()
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(title)
                    .child(subtitle)
                    .child(
                        Skeleton::new()
                            .mt(px(10.))
                            .h(px(14.))
                            .w(px(180.))
                            .rounded(crate::theme::radius::CONTROL),
                    )
                    .child(
                        div()
                            .mt_auto()
                            .pt(px(16.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(buttons([120., 52., 0.], 2))
                            .child(
                                div().flex().items_center().gap(px(8.)).children(
                                    [52., 205., 52.].into_iter().enumerate().map(
                                        |(index, width)| {
                                            div().child(
                                                button_block(width).id(("hero-trailing", index)),
                                            )
                                        },
                                    ),
                                ),
                            ),
                    ),
            )
    }
}
