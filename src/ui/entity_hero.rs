//! `EntityHero.tsx`: cover, name, facts and actions at the top of a page.

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, Pixels, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, font, text},
    ui::ScrollableText,
};

/// The name of a page, as large as its length allows, in at most two lines.
pub fn page_title(title: impl Into<SharedString>, cx: &App) -> Div {
    let title = title.into();
    let size = match title.chars().count() {
        0..=14 => 72.,
        15..=26 => 56.,
        _ => 42.,
    };
    div()
        .min_w_0()
        .font_family(font::DISPLAY)
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_size(px(size))
        .line_height(relative(1.))
        .pb(px(size * 0.14))
        .text_color(cx.colors().text_primary)
        .line_clamp(2)
        .text_ellipsis()
        .child(title)
}

/// Paper and marks of a QR code: the lighter ink below the darker one, so that a phone reads it.
pub fn qr_inks(cx: &App) -> (gpui::Hsla, gpui::Hsla) {
    let colors = cx.colors();
    if cx.theme().is_dark {
        (colors.text_primary, colors.bg_canvas)
    } else {
        (colors.bg_canvas, colors.text_primary)
    }
}

/// A static one-line subtitle (`HERO_SUBTITLE_CLASS`).
pub fn hero_subtitle_line(subtitle: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .text_size(px(18.))
        .font_weight(FontWeight::NORMAL)
        .line_height(relative(1.3))
        .text_color(cx.colors().text_secondary)
        .truncate()
        .child(subtitle.into())
}

/// The subtitle that scrolls on hover when it does not fit (`HeroSubtitle`).
#[derive(IntoElement)]
pub struct HeroSubtitle {
    id: ElementId,
    text: SharedString,
}

impl HeroSubtitle {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

impl RenderOnce for HeroSubtitle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        ScrollableText::new(self.id, self.text)
            .text_size(px(18.))
            .font_weight(FontWeight::NORMAL)
            .line_height(relative(1.3))
            .text_color(cx.colors().text_secondary)
            .no_fade()
    }
}

/// One line of facts joined by "·".
#[derive(IntoElement, Default)]
pub struct HeroMeta {
    items: Vec<AnyElement>,
}

impl HeroMeta {
    pub fn new() -> Self {
        Self::default()
    }

    /// Empty text is skipped.
    pub fn text(mut self, value: impl Into<SharedString>) -> Self {
        let value = value.into();
        if !value.is_empty() {
            self.items.push(value.into_any_element());
        }
        self
    }

    pub fn item(mut self, element: impl IntoElement) -> Self {
        self.items.push(element.into_any_element());
        self
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl RenderOnce for HeroMeta {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut line = div()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .text_size(text::TITLE)
            .font_weight(FontWeight::NORMAL)
            .line_height(relative(1.3))
            .text_color(cx.colors().text_secondary);
        for (index, item) in self.items.into_iter().enumerate() {
            if index > 0 {
                line = line.child(div().px(px(6.)).child("·"));
            }
            line = line.child(item);
        }
        line
    }
}

/// Side of the cover beside a page's name.
pub const HERO_COVER: Pixels = px(208.);

/// Layout of a button under a page's name.
pub fn hero_button<E: Styled>(element: E) -> E {
    element
        .h(px(40.))
        .rounded(crate::theme::radius::CONTROL)
        .border_0()
        .text_size(text::LABEL)
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
}

/// Fill and hover fill of the quiet buttons beside the main one.
pub fn hero_fill_colors(cx: &App) -> (Hsla, Hsla) {
    (cx.colors().fill, cx.colors().fill_hover)
}

/// Applies the quiet fill to an element that has no hover style of its own.
pub fn hero_fill_button<E: Styled + InteractiveElement>(element: E, cx: &App) -> E {
    let (rest, hover) = hero_fill_colors(cx);
    element.bg(rest).hover(move |style| style.bg(hover))
}

/// The cover on the left; name, subtitle, facts and actions on the right.
#[derive(IntoElement, Default)]
pub struct EntityHero {
    cover: Option<AnyElement>,
    cover_background: Option<Hsla>,
    title: Option<AnyElement>,
    subtitle: Option<AnyElement>,
    meta: Option<AnyElement>,
    actions: Vec<AnyElement>,
    trailing: Vec<AnyElement>,
}

impl EntityHero {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shown in a box of [`HERO_COVER`].
    pub fn cover(mut self, cover: impl IntoElement) -> Self {
        self.cover = Some(cover.into_any_element());
        self
    }

    pub fn cover_background(mut self, color: Hsla) -> Self {
        self.cover_background = Some(color);
        self
    }

    /// Usually [`page_title`].
    pub fn title(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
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

pub(crate) fn action_row(actions: Vec<AnyElement>, trailing: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(div().flex().items_center().gap(px(8.)).children(actions))
        .child(div().flex().items_center().gap(px(12.)).children(trailing))
}

impl RenderOnce for EntityHero {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let has_actions = !self.actions.is_empty() || !self.trailing.is_empty();
        let header = div()
            .flex()
            .w_full()
            .min_w_0()
            .items_end()
            .gap(px(28.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(HERO_COVER)
                    .overflow_hidden()
                    .rounded(crate::theme::radius::CONTROL)
                    .bg(self.cover_background.unwrap_or(cx.colors().border_alpha_14))
                    .children(self.cover),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().min_w_0().children(self.title))
                    .when_some(self.subtitle, |column, subtitle| {
                        column.child(div().mt(px(10.)).min_w_0().child(subtitle))
                    })
                    .when_some(self.meta, |column, meta| {
                        column.child(div().mt(px(6.)).child(meta))
                    }),
            );
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .child(header)
            .when(has_actions, |hero| {
                hero.child(action_row(self.actions, self.trailing).mt(px(24.)))
            })
    }
}
