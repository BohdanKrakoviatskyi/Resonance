//! Whose liked songs the page shows: an account's or the player's own.

use gpui::{
    App, Context, IntoElement, ParentElement as _, SharedString, Styled as _, div,
    prelude::FluentBuilder as _, px,
};
use serde::{Deserialize, Serialize};

use super::PlaylistPage;
use crate::{
    features::library::modals::sign_in_to,
    i18n::t,
    innertube::Error,
    state::{AccountLikes, Library, LikesSource},
    storage,
    theme::ActiveTheme as _,
    ui::{Button, Spinner, hero_button, hero_glass_colors},
};

const CHOICE_KEY: &str = "liner_likes_tab";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum LikesTab {
    SoundCloud,
    Youtube,
    /// Liked in the player itself.
    Player,
}

impl LikesTab {
    pub fn stored() -> Option<Self> {
        storage::load(CHOICE_KEY)
    }

    pub fn source(self) -> Option<LikesSource> {
        match self {
            Self::SoundCloud => Some(LikesSource::SoundCloud),
            Self::Youtube => Some(LikesSource::Youtube),
            Self::Player => None,
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::SoundCloud => "SoundCloud".into(),
            Self::Youtube => "YouTube Music".into(),
            Self::Player => t("playlist.likes_player"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::SoundCloud => "icons/player/soundcloud.svg",
            Self::Youtube => "icons/mingcute/youtube-fill.svg",
            Self::Player => "icons/mingcute/heart-fill.svg",
        }
    }

    /// The tabs worth showing: signed-in accounts, and the player's own likes when there are any
    /// or nobody is signed in.
    pub fn offered(cx: &App) -> Vec<Self> {
        let own = !Library::global(cx).read(cx).liked().is_empty();
        let signed_in = |source: LikesSource| source.account(cx).is_some();
        choose_from(
            signed_in(LikesSource::SoundCloud),
            signed_in(LikesSource::Youtube),
            own,
        )
    }
}

fn choose_from(soundcloud: bool, youtube: bool, own: bool) -> Vec<LikesTab> {
    let mut tabs = Vec::new();
    if soundcloud {
        tabs.push(LikesTab::SoundCloud);
    }
    if youtube {
        tabs.push(LikesTab::Youtube);
    }
    if own || tabs.is_empty() {
        tabs.push(LikesTab::Player);
    }
    tabs
}

impl PlaylistPage {
    /// Picks the shown tab again after an account came or went, and has its likes read.
    pub(super) fn settle_likes(&mut self, cx: &mut Context<Self>) {
        if !self.is_likes() {
            return;
        }
        let offered = LikesTab::offered(cx);
        self.likes = self
            .chosen_likes
            .filter(|tab| offered.contains(tab))
            .or(offered.first().copied())
            .unwrap_or(LikesTab::Player);
        if let Some(source) = self.likes.source() {
            AccountLikes::global(cx).update(cx, |likes, cx| likes.ensure(source, cx));
        }
    }

    pub(super) fn choose_likes(&mut self, tab: LikesTab, cx: &mut Context<Self>) {
        storage::save(CHOICE_KEY, &tab);
        self.chosen_likes = Some(tab);
        self.clear_search(cx);
        self.sort = super::TrackSort::Default;
        self.scroll.set_offset(gpui::Point::default());
        self.refresh(cx);
    }

    /// Nothing when there is only one place to choose.
    pub(super) fn likes_tabs(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let offered = self.is_likes().then(|| LikesTab::offered(cx))?;
        if offered.len() < 2 {
            return None;
        }
        let (rest, hover) = hero_glass_colors(cx);
        let primary = cx.colors().text_primary;
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .px(px(24.))
                .pb(px(14.))
                .children(offered.into_iter().map(|tab| {
                    hero_button(Button::new(("likes-tab", tab as usize)))
                        .px(px(16.))
                        .icon(tab.icon())
                        .label(tab.label())
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_likes(tab, cx)))
                        .when(tab != self.likes, |button| {
                            button
                                .secondary()
                                .bg(rest)
                                .hover_bg(hover)
                                .text_color(primary)
                        })
                })),
        )
    }

    /// What stands in for an account's empty list: a spinner, or why it could not be read.
    pub(super) fn likes_notice(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let source = self.is_likes().then(|| self.likes.source())??;
        let likes = AccountLikes::global(cx);
        let likes = likes.read(cx).of(source);
        let column = div().flex().flex_col().items_center().gap(px(12.));
        if likes.is_loading() {
            return Some(column.child(Spinner::new().size(px(28.))));
        }
        let error = likes.error.clone();
        let colors = cx.colors();
        let Some(error) = error else {
            return Some(
                column.child(
                    div()
                        .text_color(colors.text_secondary)
                        .child(t("playlist.likes_empty")),
                ),
            );
        };
        let ended = matches!(
            error,
            Error::SignInRequired | Error::SoundCloudSignInRequired
        );
        Some(
            column
                .child(
                    div()
                        .text_color(colors.text_primary)
                        .child(t("playlist.likes_load_failed")),
                )
                .child(
                    div()
                        .text_color(colors.text_tertiary)
                        .child(t(error.message_key())),
                )
                .child(
                    Button::new("likes-retry")
                        .secondary()
                        .label(if ended {
                            t("settings.youtube.sign_in")
                        } else {
                            t("connectivity.retry")
                        })
                        .on_click(move |_, _, cx| {
                            if ended {
                                sign_in_to(source, cx);
                            }
                            AccountLikes::global(cx).update(cx, |likes, cx| {
                                if !ended {
                                    likes.reload(source, cx);
                                }
                            });
                        })
                        .into_any_element(),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{LikesTab::*, choose_from};

    #[test]
    fn offers_only_signed_in_accounts() {
        assert_eq!(choose_from(false, false, false), [Player]);
        assert_eq!(choose_from(true, false, false), [SoundCloud]);
        assert_eq!(choose_from(false, true, true), [Youtube, Player]);
        assert_eq!(choose_from(true, true, false), [SoundCloud, Youtube]);
    }
}
