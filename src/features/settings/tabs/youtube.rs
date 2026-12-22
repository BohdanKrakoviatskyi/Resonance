//! `YoutubeTab.tsx`: the account card, playback and library permissions.

mod card;
pub(super) mod session;

use gpui::{Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};

use self::{card::account_card, session::YoutubeSession};
use crate::{
    features::settings::controls::{SettingRow, SettingSection, search_query},
    i18n::t,
    state::{YoutubeAuth, youtube_sign_in_store::YoutubePreferences},
    ui::ToggleSwitch,
};

/// The YouTube settings.
pub struct YoutubeTab {
    session: Entity<YoutubeSession>,
    _subscriptions: [Subscription; 2],
}

/// A permission switch writing one field of the stored preferences.
fn permission(
    id: &'static str,
    checked: bool,
    change: fn(&mut YoutubePreferences, bool),
) -> ToggleSwitch {
    ToggleSwitch::new(id, checked).on_change(move |on, _, cx| {
        YoutubeAuth::global(cx).update(cx, |auth, cx| {
            let mut preferences = auth.preferences();
            change(&mut preferences, on);
            auth.set_preferences(preferences, cx);
        })
    })
}

impl YoutubeTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let session = cx.new(YoutubeSession::new);
        let subscriptions = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&YoutubeAuth::global(cx), |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for YoutubeTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preferences = YoutubeAuth::global(cx).read(cx).preferences();
        let searching = !search_query().trim().is_empty();
        let playback = SettingSection::new()
            .label(t("settings.youtube.section_playback"))
            .row(
                SettingRow::keyed(
                    "settings.youtube.account_playback.title",
                    "settings.youtube.account_playback.description",
                )
                .icon("icons/mingcute/play-circle-fill.svg")
                .control(permission(
                    "youtube-account-playback",
                    preferences.account_playback,
                    |preferences, on| preferences.account_playback = on,
                )),
            )
            .row(
                SettingRow::keyed(
                    "settings.youtube.prompt_sign_in.title",
                    "settings.youtube.prompt_sign_in.description",
                )
                .icon("icons/mingcute/user-question-fill.svg")
                .control(permission(
                    "youtube-prompt-sign-in",
                    preferences.prompt_sign_in,
                    |preferences, on| preferences.prompt_sign_in = on,
                )),
            )
            .row(
                SettingRow::keyed(
                    "settings.youtube.sync_library.title",
                    "settings.youtube.sync_library.description",
                )
                .icon("icons/mingcute/playlist2-fill.svg")
                .control(permission(
                    "youtube-sync-library",
                    preferences.sync_library,
                    |preferences, on| preferences.sync_library = on,
                )),
            );
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(28.))
            .children((!searching).then(|| account_card(&self.session, cx)))
            .child(playback)
    }
}

#[cfg(test)]
mod tests;
