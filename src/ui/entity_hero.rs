//! `EntityHero.tsx`: cover, name, facts and actions at the top of a page.

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::FluentBuilder as _, px,
    relative,
};

use crate::{
    theme::{ActiveTheme as _, black, font, text, white},
    ui::ScrollableText,
};

/// The 30px page name (`HERO_TITLE_CLASS`).
pub fn hero_title(title: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .font_family(font::DISPLAY)
        .font_weight(FontWeight::BOLD)
        .text_size(px(44.))
        .line_height(relative(1.))
        .text_color(cx.colors().text_primary)
        .truncate()
        .child(title.into())
}

/// A static one-line subtitle (`HERO_SUBTITLE_CLASS`).
pub fn hero_subtitle_line(subtitle: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .text_size(text::HEADING)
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
            .text_size(text::HEADING)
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
            .text_size(text::LABEL)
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

/// Layout of a hero button (`HERO_BUTTON_CLASS`).
pub fn hero_button<E: Styled>(element: E) -> E {
    element
        .h(px(36.))
        .rounded(crate::theme::radius::CONTROL)
        .border_0()
        .text_size(text::LABEL)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
}

/// Fill and hover fill of the glass hero buttons (`HERO_GLASS_BUTTON_CLASS`).
pub fn hero_glass_colors(cx: &App) -> (Hsla, Hsla) {
    if cx.theme().is_dark {
        (white(0.1), white(0.16))
    } else {
        (black(0.05), black(0.09))
    }
}

/// Applies the glass fill to an element that has no hover style of its own.
pub fn hero_glass_button<E: Styled + InteractiveElement>(element: E, cx: &App) -> E {
    let (rest, hover) = hero_glass_colors(cx);
    element.bg(rest).hover(move |style| style.bg(hover))
}

/// The glass surface of hero tiles (`HERO_GLASS_CLASS`).
pub fn hero_glass(cx: &App) -> Hsla {
    if cx.theme().is_dark {
        white(0.09)
    } else {
        black(0.05)
    }
}

/// 140px cover on the left; name, subtitle, facts and actions on the right.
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

    /// Shown in the 140px box; round images with radius 10 yourself.
    pub fn cover(mut self, cover: impl IntoElement) -> Self {
        self.cover = Some(cover.into_any_element());
        self
    }

    pub fn cover_background(mut self, color: Hsla) -> Self {
        self.cover_background = Some(color);
        self
    }

    /// Usually [`hero_title`].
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
        div()
            .flex()
            .w_full()
            .min_w_0()
            .gap(px(22.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(140.))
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
                    // puts the cap height of the name level with the top of the cover
                    .child(div().mt(px(-3.)).min_w_0().children(self.title))
                    .when_some(self.subtitle, |column, subtitle| {
                        column.child(div().mt(px(4.)).min_w_0().child(subtitle))
                    })
                    .when_some(self.meta, |column, meta| {
                        column.child(div().mt(px(10.)).child(meta))
                    })
                    .when(has_actions, |column| {
                        column.child(
                            action_row(self.actions, self.trailing)
                                .mt_auto()
                                .pt(px(16.)),
                        )
                    }),
            )
    }
}
