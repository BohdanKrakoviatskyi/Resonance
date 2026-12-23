//! `CoverBanner.tsx`: the album and playlist hero, and its skeleton. It stands on the bare
//! ground: the cover is the only other color.

use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, layout, radius, text},
    ui::{HERO_COVER, Skeleton, action_row, button_block, hero_subtitle_line, page_title},
};

fn artwork_box(artwork: AnyElement, cx: &App) -> Div {
    div()
        .relative()
        .flex_none()
        .size(HERO_COVER)
        .overflow_hidden()
        .bg(cx.colors().fill)
        .child(artwork)
}

/// The cover, the name and the actions of an album or playlist page.
#[derive(IntoElement)]
pub struct CoverBanner {
    artwork: Option<AnyElement>,
    title: Option<AnyElement>,
    byline: Option<AnyElement>,
    subtitle: Option<AnyElement>,
    meta: Option<AnyElement>,
    actions: Vec<AnyElement>,
    trailing: Vec<AnyElement>,
}

impl CoverBanner {
    pub fn new() -> Self {
        Self {
            artwork: None,
            title: None,
            byline: None,
            subtitle: None,
            meta: None,
            actions: Vec::new(),
            trailing: Vec::new(),
        }
    }

    /// Shown in a box of [`HERO_COVER`].
    pub fn artwork(mut self, artwork: impl IntoElement) -> Self {
        self.artwork = Some(artwork.into_any_element());
        self
    }

    /// Usually [`page_title`].
    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    pub fn byline(mut self, byline: impl IntoElement) -> Self {
        self.byline = Some(byline.into_any_element());
        self
    }

    pub fn subtitle(mut self, subtitle: impl IntoElement) -> Self {
        self.subtitle = Some(subtitle.into_any_element());
        self
    }

    pub fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta = Some(meta.into_any_element());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn trailing(mut self, action: impl IntoElement) -> Self {
        self.trailing.push(action.into_any_element());
        self
    }
}

fn banner_content() -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .w_full()
        .px(layout::PAGE_EDGE)
        .pt(px(28.))
        .pb(px(24.))
}

impl RenderOnce for CoverBanner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let has_actions = !self.actions.is_empty() || !self.trailing.is_empty();
        let both = self.subtitle.is_some() && self.meta.is_some();
        let facts = (self.subtitle.is_some() || self.meta.is_some()).then(|| {
            div()
                .mt(px(12.))
                .flex()
                .min_w_0()
                .items_center()
                .gap_x(px(6.))
                .children(
                    self.subtitle
                        .map(|s| div().min_w_0().flex_shrink(1.).child(s)),
                )
                .when(both, |row| {
                    row.child(
                        div()
                            .flex_none()
                            .text_size(text::LABEL)
                            .text_color(cx.colors().text_secondary)
                            .child("·"),
                    )
                })
                .children(self.meta.map(|m| div().flex_none().child(m)))
        });
        let header = div()
            .flex()
            .min_w_0()
            .items_end()
            .gap(px(28.))
            .children(self.artwork.map(|artwork| artwork_box(artwork, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().min_w_0().children(self.title))
                    .children(self.byline.map(|b| div().mt(px(6.)).min_w_0().child(b)))
                    .children(facts),
            );
        let content = banner_content().child(header).when(has_actions, |content| {
            content.child(action_row(self.actions, self.trailing).mt(px(24.)))
        });
        content
    }
}

/// [`CoverBanner`] while the page loads; a preview fills in what is known.
#[derive(IntoElement)]
pub struct CoverBannerSkeleton {
    artwork: Option<AnyElement>,
    title: Option<SharedString>,
    subtitle: Option<SharedString>,
}

impl CoverBannerSkeleton {
    pub fn new() -> Self {
        Self {
            artwork: None,
            title: None,
            subtitle: None,
        }
    }

    pub fn artwork(mut self, artwork: impl IntoElement) -> Self {
        self.artwork = Some(artwork.into_any_element());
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

impl RenderOnce for CoverBannerSkeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let artwork = self.artwork.unwrap_or_else(|| {
            Skeleton::new()
                .size_full()
                .rounded(crate::theme::radius::CONTROL)
                .into_any_element()
        });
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
                .flex_shrink(1.)
                .into_any_element(),
            None => Skeleton::new()
                .flex_none()
                .h(px(18.))
                .w(px(120.))
                .rounded(crate::theme::radius::CONTROL)
                .into_any_element(),
        };
        let buttons = |name: &'static str, widths: &[f32]| {
            div().flex().items_center().gap(px(8.)).children(
                widths
                    .iter()
                    .enumerate()
                    .map(|(index, width)| div().child(button_block(*width).id((name, index)))),
            )
        };
        let content = banner_content()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_end()
                    .gap(px(28.))
                    .child(artwork_box(artwork, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(title)
                            .child(
                                div()
                                    .mt(px(12.))
                                    .flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_x(px(10.))
                                    .child(subtitle)
                                    .child(
                                        Skeleton::new()
                                            .flex_none()
                                            .h(px(14.))
                                            .w(px(160.))
                                            .rounded(crate::theme::radius::CONTROL),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(24.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(buttons("banner-action", &[120., 52.]))
                    .child(buttons("banner-trailing", &[205., 140., 52.])),
            );
        content
    }
}
