//! `ArtistProfileModal.tsx`: the avatar and the formatted biography.

use std::sync::LazyLock;

use gpui::{
    AnyElement, Context, FontWeight, HighlightStyle, Hsla, InteractiveElement as _,
    InteractiveText, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, UnderlineStyle, Window, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, relative, rgb, svg,
};
use regex::Regex;

use super::badge::verified_badge;
use crate::{
    i18n::t,
    theme::{ActiveTheme as _, black, radius, text},
    ui::{CoverImage, Dialog, Panel, ScrollableText},
};

static INLINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\[([^\]]+)\]\(([^)]+)\)|\*\*([^*]+)\*\*|(https?://[^\s<]+)").ok()
});
static SMUSHED: LazyLock<Vec<(Option<Regex>, &str)>> = LazyLock::new(|| {
    [
        (r"(Дискография)(Официальный)", "$1\n\n• $2"),
        (
            r"(сайт|ВКонтакте|канал|#\d|TikTok)(Официальный|Сообщество|Страница|Телеграм|YouTube|TikTok|Twitch)",
            "$1\n• $2",
        ),
    ]
    .into_iter()
    .map(|(pattern, with)| (Regex::new(pattern).ok(), with))
    .collect()
});

/// One line of a biography.
#[derive(Debug, PartialEq)]
enum Line {
    Gap,
    Heading(String),
    Item(String),
    Text(String),
}

fn lines(bio: &str) -> Vec<Line> {
    let mut formatted = bio.to_owned();
    for (pattern, with) in SMUSHED.iter() {
        if let Some(pattern) = pattern {
            formatted = pattern.replace_all(&formatted, *with).into_owned();
        }
    }
    formatted
        .split('\n')
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return Line::Gap;
            }
            for prefix in ["### ", "## ", "# "] {
                if let Some(rest) = trimmed.strip_prefix(prefix) {
                    return Line::Heading(rest.to_owned());
                }
            }
            if trimmed.len() > 4
                && let Some(bold) = trimmed
                    .strip_prefix("**")
                    .and_then(|rest| rest.strip_suffix("**"))
            {
                return Line::Heading(bold.to_owned());
            }
            match trimmed
                .strip_prefix("• ")
                .or_else(|| trimmed.strip_prefix("- "))
            {
                Some(item) => Line::Item(item.to_owned()),
                None => Line::Text(line.trim_end().to_owned()),
            }
        })
        .collect()
}

#[derive(Debug, Default)]
struct Inline {
    text: String,
    bold: Vec<std::ops::Range<usize>>,
    links: Vec<(std::ops::Range<usize>, String)>,
}

/// Markdown links, bold text and bare urls of one line.
fn inline(source: &str) -> Inline {
    let mut out = Inline::default();
    let mut last = 0;
    for found in INLINE.iter().flat_map(|regex| regex.captures_iter(source)) {
        let Some(whole) = found.get(0) else {
            continue;
        };
        out.text.push_str(&source[last..whole.start()]);
        let start = out.text.len();
        if let (Some(label), Some(url)) = (found.get(1), found.get(2)) {
            out.text.push_str(label.as_str().trim());
            let url = url.as_str().trim();
            let url = if url.starts_with('/') {
                format!("https://genius.com{url}")
            } else {
                url.to_owned()
            };
            out.links.push((start..out.text.len(), url));
        } else if let Some(bold) = found.get(3) {
            out.text.push_str(bold.as_str());
            out.bold.push(start..out.text.len());
        } else if let Some(url) = found.get(4) {
            out.text.push_str(url.as_str());
            out.links
                .push((start..out.text.len(), url.as_str().to_owned()));
        }
        last = whole.end();
    }
    out.text.push_str(&source[last..]);
    out
}

fn rich_line(index: usize, source: &str, primary: Hsla, underline: Hsla) -> AnyElement {
    let line = inline(source);
    let link = HighlightStyle {
        color: Some(primary),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: Some(underline),
            wavy: false,
        }),
        ..HighlightStyle::default()
    };
    let strong = HighlightStyle {
        color: Some(primary),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    let mut highlights: Vec<_> = line
        .links
        .iter()
        .map(|(range, _)| (range.clone(), link))
        .chain(line.bold.iter().map(|range| (range.clone(), strong)))
        .collect();
    highlights.sort_by_key(|(range, _)| range.start);
    let ranges = line.links.iter().map(|(range, _)| range.clone()).collect();
    let urls: Vec<String> = line.links.into_iter().map(|(_, url)| url).collect();
    let styled = StyledText::new(line.text).with_highlights(highlights);
    InteractiveText::new(("bio-line", index), styled)
        .on_click(ranges, move |ix, _, cx| {
            if let Some(url) = urls.get(ix) {
                cx.open_url(url);
            }
        })
        .into_any_element()
}

/// Who the dialog is about.
#[derive(Clone, Debug, Default)]
pub struct ProfileSubject {
    pub name: SharedString,
    pub verified: bool,
    pub image_url: Option<SharedString>,
    pub bio: Option<SharedString>,
}

/// The artist page's "about" dialog.
pub struct ArtistProfileModal {
    subject: Option<ProfileSubject>,
    scroll: ScrollHandle,
}

impl ArtistProfileModal {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            subject: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn open(&mut self, subject: ProfileSubject, cx: &mut Context<Self>) {
        self.subject = Some(subject);
        self.scroll = ScrollHandle::new();
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.subject = None;
        cx.notify();
    }

    fn biography(&self, bio: &str, panel: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let underline = colors.text_tertiary.opacity(0.27);
        let body = lines(bio).into_iter().enumerate().map(|(index, line)| {
            let rich = |source: &str| rich_line(index, source, colors.text_primary, underline);
            match line {
                Line::Gap => div().h(px(6.)).flex_none(),
                Line::Heading(heading) => div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .when(index > 0, |line| line.pt(px(10.)))
                    .pb(px(2.))
                    .child(rich(&heading)),
                Line::Item(item) => div()
                    .flex()
                    .items_start()
                    .gap(px(6.))
                    .pl(px(4.))
                    .py(px(1.))
                    .child(
                        div()
                            .text_color(colors.text_tertiary)
                            .text_size(text::CAPTION)
                            .child("•"),
                    )
                    .child(div().flex_1().min_w_0().child(rich(&item))),
                Line::Text(paragraph) => div().child(rich(&paragraph)),
            }
        });
        // the edge fade, only on the side that has more
        let scrolled = -f32::from(self.scroll.offset().y);
        let below = f32::from(self.scroll.max_offset().y) - scrolled;
        let fade = |angle: f32| {
            div()
                .absolute()
                .left_0()
                .w_full()
                .h(px(22.))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(panel, 0.),
                    linear_color_stop(panel.opacity(0.), 1.),
                ))
        };
        div()
            .relative()
            .child(
                div()
                    .id("artist-bio")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(14.))
                    .py(px(12.))
                    .text_size(text::BODY)
                    .line_height(relative(1.6))
                    .text_color(colors.text_secondary)
                    .children(body),
            )
            .when(scrolled > 2., |view| view.child(fade(180.).top_0()))
            .when(below > 2., |view| view.child(fade(0.).bottom_0()))
    }
}

impl Render for ArtistProfileModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let surface: Hsla = if dark { rgb(0x161618) } else { rgb(0xf5f5f7) }.into();
        let modal = cx.weak_entity();
        let dialog = Dialog::new("artist-profile")
            .open(self.subject.is_some())
            .max_width(px(440.))
            .animate_height()
            .bare()
            .backdrop(black(0.4))
            .bg(surface)
            .on_close(move |_, cx| {
                modal.update(cx, |modal, cx| modal.close(cx)).ok();
            });
        let Some(subject) = self.subject.clone() else {
            return dialog;
        };

        let avatar = match subject.image_url.clone() {
            Some(url) => div().flex_none().size(px(36.)).child(
                CoverImage::new(url)
                    .size(px(36.))
                    .radius(crate::theme::radius::PANEL)
                    .placeholder(colors.fill),
            ),
            None => div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded_full()
                .bg(colors.fill)
                .text_size(text::TITLE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_tertiary)
                .child(
                    subject
                        .name
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                ),
        };
        let close = div()
            .id("artist-profile-close")
            .group("artist-profile-close")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(30.))
            .mr(px(-6.))
            .rounded(crate::theme::radius::CONTROL)
            .cursor_pointer()
            .hover(|style| style.bg(colors.fill))
            .child(
                svg()
                    .path("icons/mingcute/close-line.svg")
                    .size(px(17.))
                    .text_color(colors.text_tertiary)
                    .group_hover("artist-profile-close", |icon| {
                        icon.text_color(colors.text_primary)
                    }),
            )
            .on_click(cx.listener(|modal, _, _, cx| modal.close(cx)));
        let header = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(avatar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .child(
                        ScrollableText::new("artist-profile-name", subject.name.clone())
                            .fade_color(surface)
                            .text_size(text::HEADING)
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(21.6)),
                    )
                    .when(subject.verified, |name| name.child(verified_badge(18.))),
            )
            .child(close);
        // the fill over the dialog's surface, for the edge fade
        let panel = surface.blend(colors.fill);
        let body = match &subject.bio {
            Some(bio) => Panel::fill()
                .overflow_hidden()
                .child(self.biography(bio, panel, cx)),
            None => Panel::fill()
                .flex()
                .h(px(88.))
                .items_center()
                .justify_center()
                .px(px(14.))
                .rounded(radius::ITEM)
                .text_size(text::BODY)
                .text_color(colors.text_tertiary)
                .child(t("artist.no_biography")),
        };
        dialog.child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .px(px(20.))
                .pb(px(20.))
                .child(header)
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_a_biography() {
        assert_eq!(
            lines("**Title**\n\n- one\ntext"),
            [
                Line::Heading("Title".into()),
                Line::Gap,
                Line::Item("one".into()),
                Line::Text("text".into()),
            ]
        );
        let line = inline("see [the **site**](/a) and https://x.y **now**");
        assert_eq!(line.text, "see the **site** and https://x.y now");
        assert_eq!(line.links[0].1, "https://genius.com/a");
        assert_eq!(line.links[1].1, "https://x.y");
        assert_eq!(&line.text[line.bold[0].clone()], "now");
    }
}
