//! `AccountTab.tsx`: the local profile and the YouTube sign-in. Liner's own account (e-mail,
//! password, devices, linked providers, deletion) has no server here and is not shown.

mod confirm_dialog;
mod mini_profile;
pub(super) mod tiles;

use gpui::{Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};

use self::{
    confirm_dialog::AccountConfirmDialog,
    mini_profile::mini_profile,
    tiles::{PlainPill, TileRow, roll},
};
use super::youtube::session::YoutubeSession;
use crate::{
    features::settings::controls::{SettingSection, search_query},
    i18n::{t, t_with},
    state::{Modals, Profile, YoutubeAuth, YoutubeStatus, youtube_sign_in_store::SignInReason},
    theme::{self, ActiveTheme as _},
    ui::ToggleSwitch,
};

const PROVIDER: &str = "YouTube";

/// The account settings.
pub struct AccountTab {
    session: Entity<YoutubeSession>,
    confirm_disconnect: bool,
    _subscriptions: [Subscription; 3],
}

impl AccountTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let session = cx.new(YoutubeSession::new);
        let subscriptions = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&YoutubeAuth::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&Profile::global(cx), |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            confirm_disconnect: false,
            _subscriptions: subscriptions,
        }
    }

    fn youtube_row(&self, window: &mut Window, cx: &mut Context<Self>) -> TileRow {
        let tab = cx.entity();
        let session = self.session.read(cx);
        let signed_in = session.signed_in();
        let auth = YoutubeAuth::global(cx).read(cx);
        let waiting =
            !signed_in && (auth.requesting || matches!(auth.status, YoutubeStatus::Pending(_)));
        let error = auth.error.clone();
        let description = if signed_in {
            let name = session
                .account()
                .map(|account| match &account.handle {
                    Some(handle) => format!("{} · {handle}", account.name).into(),
                    None => account.name.clone().into(),
                })
                .unwrap_or_else(|| t("youtube_auth.connected"));
            roll("account-youtube-name", name, window, cx)
        } else if waiting {
            let hover = cx.colors().text_primary;
            div()
                .flex()
                .gap(px(4.))
                .child(t("youtube_auth.waiting"))
                .child(
                    div()
                        .id("account-youtube-cancel")
                        .cursor_pointer()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(cx.colors().text_secondary)
                        .hover(move |s| s.text_color(hover).underline())
                        .on_click(|_, _, cx| {
                            YoutubeAuth::global(cx).update(cx, |auth, cx| auth.dismiss(cx))
                        })
                        .child(t("common.cancel")),
                )
                .into_any_element()
        } else {
            let text = error.map_or_else(
                || t("settings.account.methods.not_connected"),
                |key| t(&key),
            );
            roll("account-youtube-name", text, window, cx)
        };
        TileRow::new("icons/mingcute/youtube-fill.svg", PROVIDER)
            .description(description)
            .control(
                ToggleSwitch::new("account-youtube", signed_in || waiting).on_change(
                    move |_, _, cx| {
                        if signed_in {
                            tab.update(cx, |tab, cx| {
                                tab.confirm_disconnect = true;
                                cx.notify();
                            });
                        } else {
                            YoutubeAuth::global(cx).update(cx, |auth, cx| {
                                if waiting {
                                    auth.dismiss(cx);
                                } else {
                                    auth.show(SignInReason::Manual, cx);
                                }
                            });
                        }
                    },
                ),
            )
    }
}

impl Render for AccountTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let searching = !search_query().trim().is_empty();
        let youtube = self.youtube_row(window, cx);
        let profile = Profile::global(cx).read(cx);
        let handle = (!profile.username.is_empty()).then(|| format!("@{}", profile.username));
        let mut row = TileRow::new("icons/mingcute/user1-line.svg", t("settings.profile.title"))
            .control(PlainPill::new(
                "account-edit-profile",
                t("settings.profile.edit_profile"),
                |_, cx| {
                    Modals::global(cx).update(cx, |modals, cx| {
                        modals.close_settings(cx);
                        modals.set_profile_open(true, cx);
                    })
                },
            ));
        if let Some(handle) = handle {
            row = row.description(div().truncate().child(handle));
        }
        let entity = cx.entity();
        let closing = entity.clone();
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(22.))
            .font_family(theme::font::SANS)
            .children((!searching).then(|| mini_profile(&self.session, window, cx)))
            .child(
                SettingSection::new()
                    .label(t("settings.account.sign_in_title"))
                    .children([youtube.into_any_element(), row.into_any_element()]),
            )
            .child(
                AccountConfirmDialog::new(
                    self.confirm_disconnect,
                    t_with(
                        "settings.account.methods.disconnect_title",
                        &[("provider", PROVIDER)],
                    ),
                    t_with(
                        "settings.account.methods.disconnect_description",
                        &[("provider", PROVIDER)],
                    ),
                    t("settings.connectors.disconnect"),
                )
                .on_close(move |_, cx| {
                    closing.update(cx, |this, cx| {
                        this.confirm_disconnect = false;
                        cx.notify();
                    })
                })
                .on_confirm(move |_, cx| {
                    entity.update(cx, |this, cx| {
                        this.confirm_disconnect = false;
                        this.session.update(cx, |session, cx| session.sign_out(cx));
                        cx.notify();
                    })
                }),
            )
    }
}

#[cfg(test)]
mod tests;
