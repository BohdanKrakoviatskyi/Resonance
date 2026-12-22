//! `ArtistAboutText.tsx`: two lines of the biography under the name.

use std::sync::LazyLock;

use gpui::{
    App, ClickEvent, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    relative,
};
use regex::Regex;

use crate::{
    i18n::t,
    theme::{ActiveTheme as _, text},
};

static SMUSHED: LazyLock<Vec<(Option<Regex>, &str)>> = LazyLock::new(|| {
    [
        (r"(Дискография)(Официальный)", "$1\n\n$2"),
        (
            r"(сайт|ВКонтакте|канал|#\d|TikTok)(Официальный|Сообщество|Страница|Телеграм|YouTube|TikTok|Twitch)",
            "$1, $2",
        ),
        (r"\[([^\]]+)\]\([^)]+\)", "$1"),
        (r"\*\*([^*]+)\*\*", "$1"),
        (r"\*([^*]+)\*", "$1"),
        (r"(?m)^•\s*", ""),
    ]
    .into_iter()
    .map(|(pattern, with)| (Regex::new(pattern).ok(), with))
    .collect()
});

/// The biography without its markup.
pub fn strip_markdown(text: &str) -> String {
    let mut out = text.to_owned();
    for (pattern, with) in SMUSHED.iter() {
        if let Some(pattern) = pattern {
            out = pattern.replace_all(&out, *with).into_owned();
        }
    }
    out.trim().to_owned()
}

pub fn about_text(
    description: &str,
    on_show_all: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Div {
    let colors = cx.colors().clone();
    div()
        .mt(px(6.))
        .flex()
        .flex_col()
        .items_start()
        .max_w(px(560.))
        .gap(px(2.))
        .child(
            div()
                .w_full()
                .line_clamp(2)
                .text_ellipsis()
                .text_size(text::BODY)
                .line_height(relative(1.5))
                .text_color(colors.text_secondary)
                // as `white-space: normal` shows it
                .child(
                    strip_markdown(description)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
        )
        .when(description.chars().count() > 120, |about| {
            about.child(
                div()
                    .id("artist-about-more")
                    .cursor_pointer()
                    .text_size(text::CAPTION)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.text_tertiary)
                    .hover(move |style| style.text_color(colors.text_primary))
                    .child(t("artist.show_all"))
                    .on_click(on_show_all),
            )
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn strips() {
        assert_eq!(
            super::strip_markdown("**Bold** and [link](/x) *it*\n• item"),
            "Bold and link it\nitem"
        );
    }
}
