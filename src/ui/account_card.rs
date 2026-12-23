//! `AccountCard.tsx`: picture, name, note and one action.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled,
    Window, div, prelude::FluentBuilder as _, px, svg,
};

use crate::{
    theme::{ActiveTheme as _, radius, text},
    ui::pulse,
};

/// Layout of the pill button on the right (`accountCardActionClassName`).
pub fn account_card_action<E: Styled>(element: E) -> E {
    element
        .h(px(30.))
        .flex_none()
        .rounded(crate::theme::radius::CONTROL)
        .border_0()
        .px(px(14.))
        .text_size(text::BODY)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
}

#[derive(IntoElement)]
pub struct AccountCard {
    media: Option<AnyElement>,
    placeholder_icon: SharedString,
    title: SharedString,
    title_accessory: Option<AnyElement>,
    subtitle: Option<SharedString>,
    loading: bool,
    action: Option<AnyElement>,
}

impl AccountCard {
    /// `placeholder_icon` is an asset path, drawn when there is no `media`.
    pub fn new(placeholder_icon: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            media: None,
            placeholder_icon: placeholder_icon.into(),
            title: title.into(),
            title_accessory: None,
            subtitle: None,
            loading: false,
            action: None,
        }
    }

    /// The 40px picture; round images with radius 8 yourself.
    pub fn media(mut self, media: impl IntoElement) -> Self {
        self.media = Some(media.into_any_element());
        self
    }

    pub fn title_accessory(mut self, element: impl IntoElement) -> Self {
        self.title_accessory = Some(element.into_any_element());
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for AccountCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let loading = self.loading;
        let media = self.media.unwrap_or_else(|| {
            let stand_in = div().size_full().flex().items_center().justify_center();
            if loading {
                pulse("account-media", stand_in).into_any_element()
            } else {
                stand_in
                    .child(
                        svg()
                            .path(self.placeholder_icon.clone())
                            .size(px(18.))
                            .text_color(colors.text_tertiary),
                    )
                    .into_any_element()
            }
        });
        let body = div().flex().flex_col().flex_1().min_w_0().gap(px(2.));
        let body = if loading {
            body.child(pulse(
                "account-title",
                div()
                    .h(px(12.))
                    .w(px(110.))
                    .rounded_full()
                    .bg(colors.fill_hover),
            ))
            .child(pulse(
                "account-subtitle",
                div().h(px(10.)).w(px(160.)).rounded_full().bg(colors.fill),
            ))
        } else {
            body.child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(text::LABEL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_primary)
                            .child(self.title),
                    )
                    .children(self.title_accessory),
            )
            .when_some(self.subtitle, |body, subtitle| {
                body.child(
                    div()
                        .truncate()
                        .text_size(text::CAPTION)
                        .text_color(colors.text_tertiary)
                        .child(subtitle),
                )
            })
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(radius::ITEM)
            .bg(colors.fill)
            .py(px(10.))
            .pl(px(10.))
            .pr(px(12.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(px(40.))
                    .overflow_hidden()
                    .rounded(radius::CONTROL)
                    .bg(colors.fill)
                    .child(media),
            )
            .child(body)
            .children(self.action)
    }
}
