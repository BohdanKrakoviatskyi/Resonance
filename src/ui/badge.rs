//! `entities/badge`: Discord-style profile badges (`LinerBadge.tsx`, `badges.css`, `model/*`).

use gpui::{
    App, AppContext as _, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, img, prelude::FluentBuilder as _, px,
};

use crate::theme::{ActiveTheme as _, black, font, text, white};

/// A role badge of a profile (`ProfileBadge`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileBadge {
    pub id: SharedString,
    pub name: SharedString,
}

/// The badge drawing of a role (`badgeKindOf`); unknown roles get `role`.
pub fn badge_kind_of(role_id: &str) -> &'static str {
    match role_id {
        "1560561961870163998" => "owner",
        "1560628322482917447" => "team",
        "1561775877165944954" => "designer",
        "1560561964541939752" => "moderator",
        "1560932561130102854" => "contributor",
        "1570062178797752413" => "creator",
        "1568231018966548521" => "patron",
        "1560792864647155732" => "booster",
        "1562543285069680691" => "beta",
        _ => "role",
    }
}

/// What a fitted strip lines up with next to a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeAlign {
    Cap,
    X,
}

/// `badgeAlignOf`: capitals when the name has anything that tall.
pub fn badge_align_of(name: &str) -> BadgeAlign {
    let tall = name.chars().any(|ch| {
        let caseless_letter = ch.is_alphabetic() && !ch.is_lowercase() && !ch.is_uppercase();
        ch.is_uppercase()
            || ch.is_numeric()
            || "bdfhkltб".contains(ch)
            || caseless_letter
            || ('\u{1F000}'..='\u{1FAFF}').contains(&ch)
    });
    if tall || name.is_empty() {
        BadgeAlign::Cap
    } else {
        BadgeAlign::X
    }
}

pub(crate) struct TextTooltip(pub(crate) SharedString);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        div()
            .flex()
            .items_center()
            .h(px(30.))
            .px(px(12.))
            .rounded(crate::theme::radius::XS)
            .border_1()
            .border_color(colors.border_primary)
            .bg(colors.bg_elevated)
            .font_family(font::SANS)
            .text_size(text::BODY)
            .text_color(colors.text_primary)
            .whitespace_nowrap()
            .child(self.0.clone())
    }
}

/// One badge glyph with its name as a tooltip.
#[derive(IntoElement)]
pub struct LinerBadge {
    badge: ProfileBadge,
    size: Pixels,
}

impl LinerBadge {
    pub fn new(badge: ProfileBadge) -> Self {
        Self {
            badge,
            size: px(22.),
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for LinerBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let suffix = if cx.theme().is_dark { "" } else { "-light" };
        let path = format!("icons/badge/{}{suffix}.svg", badge_kind_of(&self.badge.id));
        let name = self.badge.name;
        div()
            .id(ElementId::from(SharedString::from(format!(
                "badge-{}",
                self.badge.id
            ))))
            .flex_none()
            .size(self.size)
            .tooltip(move |_, cx| cx.new(|_| TextTooltip(name.clone())).into())
            .child(img(SharedString::from(path)).size(self.size))
    }
}

/// The strip holding a profile's badges; nothing when there are none.
#[derive(IntoElement)]
pub struct LinerBadges {
    badges: Vec<ProfileBadge>,
    size: Option<Pixels>,
    fit: Option<Pixels>,
}

impl LinerBadges {
    pub fn new(badges: Vec<ProfileBadge>) -> Self {
        Self {
            badges,
            size: None,
            fit: None,
        }
    }

    /// Side of each badge.
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = Some(size);
        self
    }

    /// Fits the strip to the capitals of text of this font size.
    pub fn fit(mut self, font_size: Pixels) -> Self {
        self.fit = Some(font_size);
        self
    }
}

impl RenderOnce for LinerBadges {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tile = if cx.theme().is_dark {
            white(0.07)
        } else {
            black(0.05)
        };
        // the cap height of the bundled Sofia Sans
        let cap = self.fit.map(|size| size * 0.7);
        let badge_size = cap.map(|cap| cap * 0.84).or(self.size);
        div()
            .when(!self.badges.is_empty(), |strip| {
                strip
                    .flex_none()
                    .flex()
                    .items_center()
                    .bg(tile)
                    .map(|strip| match cap {
                        Some(cap) => strip
                            .h(cap * 1.14)
                            .gap(cap * 0.22)
                            .px(cap * 0.2)
                            .rounded(cap * 0.32),
                        None => strip
                            .gap(px(5.))
                            .px(px(6.))
                            .py(px(3.))
                            .rounded(crate::theme::radius::CONTROL),
                    })
            })
            .children(self.badges.into_iter().map(|badge| {
                let element = LinerBadge::new(badge);
                match badge_size {
                    Some(size) => element.size(size),
                    None => element,
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_like_the_original() {
        assert_eq!(badge_align_of("veyonn"), BadgeAlign::X);
        assert_eq!(badge_align_of("Veyonn"), BadgeAlign::Cap);
        assert_eq!(badge_align_of("abc"), BadgeAlign::Cap);
        assert_eq!(badge_align_of("東京"), BadgeAlign::Cap);
        assert_eq!(badge_align_of(""), BadgeAlign::Cap);
    }
}
