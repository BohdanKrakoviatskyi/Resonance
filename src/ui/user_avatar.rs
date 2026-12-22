//! `UserAvatar.tsx` and `entities/user/lib/userDisplayName.ts`.

use gpui::{
    App, Hsla, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, svg,
};

use crate::{
    theme::{ActiveTheme as _, radius},
    ui::CoverImage,
};

/// `displayName`, else `username`, else the part of the email before `@`.
pub fn user_display_name(
    display_name: Option<&str>,
    username: Option<&str>,
    email: Option<&str>,
) -> Option<String> {
    let filled = |value: Option<&str>| value.filter(|v| !v.is_empty()).map(str::to_owned);
    filled(display_name)
        .or_else(|| filled(username))
        .or_else(|| filled(email.and_then(|email| email.split('@').next())))
}

/// A picture, else the first letter of the name, else a person glyph.
#[derive(IntoElement)]
pub struct UserAvatar {
    name: Option<SharedString>,
    url: Option<SharedString>,
    size: Pixels,
    radius: Pixels,
    border: bool,
    background: Option<Hsla>,
}

impl UserAvatar {
    pub fn new() -> Self {
        Self {
            name: None,
            url: None,
            size: px(36.),
            radius: radius::ITEM,
            border: true,
            background: None,
        }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn url(mut self, url: Option<impl Into<SharedString>>) -> Self {
        self.url = url.map(Into::into);
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// `border-0`.
    pub fn borderless(mut self) -> Self {
        self.border = false;
        self
    }

    pub fn background(mut self, color: Hsla) -> Self {
        self.background = Some(color);
        self
    }
}

impl Default for UserAvatar {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for UserAvatar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let size = f32::from(self.size);
        let initial = self
            .name
            .as_ref()
            .and_then(|name| name.trim().chars().next())
            .map(|first| SharedString::from(first.to_uppercase().to_string()));
        let letters = colors.text_primary;
        let glyph = colors.text_secondary;
        let stand_in = move || match initial {
            Some(initial) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px((size * 0.42).floor().max(12.)))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(letters)
                .child(initial)
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path("icons/fa/fa-user.svg")
                        .size(px((size * 0.45).floor()))
                        .text_color(glyph),
                )
                .into_any_element(),
        };
        let inner = if self.border {
            (self.radius - px(1.)).max(px(0.))
        } else {
            self.radius
        };
        div()
            .flex_none()
            .size(self.size)
            .overflow_hidden()
            .rounded(self.radius)
            .bg(self.background.unwrap_or(colors.border_alpha_14))
            .when(self.border, |d| {
                d.border_1()
                    .border_color(colors.border_primary.opacity(0.5))
            })
            .child(match self.url.filter(|url| !url.is_empty()) {
                Some(url) => CoverImage::new(url)
                    .display_size(self.size)
                    .radius(inner)
                    .placeholder(colors.fill_hover)
                    .pulse()
                    .fallback(move |_, _| stand_in())
                    .into_any_element(),
                None => stand_in(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_falls_back() {
        assert_eq!(
            user_display_name(Some(""), None, Some("a@b.c")).as_deref(),
            Some("a")
        );
        assert_eq!(
            user_display_name(Some("A"), Some("b"), None).as_deref(),
            Some("A")
        );
        assert_eq!(user_display_name(None, None, None), None);
    }
}
