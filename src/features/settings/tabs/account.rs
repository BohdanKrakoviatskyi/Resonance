//! `AccountTab.tsx`: the local profile and the YouTube Music and SoundCloud accounts. Liner's own account (e-mail,
//! password, devices, linked providers, deletion) has no server here and is not shown.

mod confirm_dialog;
mod mini_profile;
pub(super) mod tiles;

use gpui::{App, Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};

use self::{
    confirm_dialog::AccountConfirmDialog,
    mini_profile::mini_profile,
    tiles::{PlainPill, TileRow, roll},
};
use super::youtube::session::YoutubeSession;
use crate::{
    features::{
        library::modals::{MusicService, open_import_likes},
        settings::controls::{SettingSection, search_query},
    },
    i18n::{t, t_with},
    state::{
        Modals, Profile, Services, SoundCloudAuth, YoutubeAuth, YoutubeStatus,
        youtube_sign_in_store::SignInReason,
    },
    theme::{self, ActiveTheme as _},
    ui::{SegmentedControl, ToggleSwitch},
};

/// An account that can be connected here.
#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Youtube,
    SoundCloud,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Youtube => "YouTube Music",
            Self::SoundCloud => "SoundCloud",
        }
    }
}

/// The word under a waiting sign-in that ends it.
fn cancel_link(
    id: &'static str,
    on_click: impl Fn(&mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let hover = cx.colors().text_primary;
    div()
        .id(id)
        .cursor_pointer()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(cx.colors().text_secondary)
        .hover(move |s| s.text_color(hover).underline())
        .on_click(move |_, _, cx| on_click(cx))
        .child(t("common.cancel"))
}

/// Copies the likes of a connected account into this library.
fn likes_row(id: &'static str, provider: Provider, source: MusicService) -> TileRow {
    TileRow::new("icons/mingcute/heart-fill.svg", t("common.import_likes"))
        .description(t_with(
            "sign_in_window.from_account",
            &[("service", provider.name())],
        ))
        .control(PlainPill::new(id, t("common.import"), move |_, cx| {
            Modals::global(cx).update(cx, |modals, cx| modals.close_settings(cx));
            open_import_likes(source, cx);
        }))
}

/// Which service the app shows; nothing to choose with fewer than two accounts.
fn service_row(cx: &App) -> Option<TileRow> {
    let services = Services::global(cx).read(cx);
    let offered = services.offered(cx);
    if offered.len() < 2 {
        return None;
    }
    let control = offered.into_iter().fold(
        SegmentedControl::new("account-service", services.current(cx)),
        |control, service| control.option(service, service.name()),
    );
    Some(
        TileRow::new(
            "icons/mingcute/music2-fill.svg",
            t("sign_in_window.service_title"),
        )
        .description(t("sign_in_window.service_description"))
        .control(control.on_change(|service, _, cx| {
            let service = *service;
            Services::global(cx).update(cx, |services, cx| services.choose(service, cx));
        })),
    )
}

/// The account settings.
pub struct AccountTab {
    session: Entity<YoutubeSession>,
    /// The account the dialog asks about, kept while it closes.
    disconnecting: Provider,
    confirm_disconnect: bool,
    _subscriptions: [Subscription; 5],
}

impl AccountTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let session = cx.new(YoutubeSession::new);
        let subscriptions = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&YoutubeAuth::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&SoundCloudAuth::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&Profile::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&Services::global(cx), |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            disconnecting: Provider::Youtube,
            confirm_disconnect: false,
            _subscriptions: subscriptions,
        }
    }

    fn youtube_row(&self, window: &mut Window, cx: &mut Context<Self>) -> TileRow {
        let tab = cx.entity();
        let session = self.session.read(cx);
        let signed_in = session.signed_in();
        let auth = YoutubeAuth::global(cx).read(cx);
        let waiting = !signed_in
            && (auth.requesting
                || matches!(
                    auth.status,
                    YoutubeStatus::Window | YoutubeStatus::Pending(_)
                ));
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
            div()
                .flex()
                .gap(px(4.))
                .child(t("youtube_auth.waiting"))
                .child(cancel_link(
                    "account-youtube-cancel",
                    |cx| YoutubeAuth::global(cx).update(cx, |auth, cx| auth.dismiss(cx)),
                    cx,
                ))
                .into_any_element()
        } else {
            let text = error.map_or_else(
                || t("settings.account.methods.not_connected"),
                |key| t(&key),
            );
            roll("account-youtube-name", text, window, cx)
        };
        TileRow::new("icons/mingcute/youtube-fill.svg", Provider::Youtube.name())
            .description(description)
            .control(
                ToggleSwitch::new("account-youtube", signed_in || waiting).on_change(
                    move |_, _, cx| {
                        if signed_in {
                            tab.update(cx, |tab, cx| tab.ask(Provider::Youtube, cx));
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

    fn soundcloud_row(&self, window: &mut Window, cx: &mut Context<Self>) -> TileRow {
        let tab = cx.entity();
        let auth = SoundCloudAuth::global(cx).read(cx);
        let (waiting, expired) = (auth.is_waiting(), auth.expired);
        // an ended session is switched on again, not off
        let connected = auth.is_signed_in() && !expired;
        let description = if waiting {
            div()
                .flex()
                .gap(px(4.))
                .child(t("youtube_auth.waiting"))
                .child(cancel_link(
                    "account-soundcloud-cancel",
                    |cx| SoundCloudAuth::global(cx).update(cx, |auth, cx| auth.cancel(cx)),
                    cx,
                ))
                .into_any_element()
        } else {
            let text = match (&auth.error, auth.profile()) {
                (Some(key), _) => t(key),
                _ if expired => t("sign_in_window.expired"),
                (None, Some(profile)) => profile.username.clone().into(),
                (None, None) => t("settings.account.methods.not_connected"),
            };
            roll("account-soundcloud-name", text, window, cx)
        };
        TileRow::new("icons/player/soundcloud.svg", Provider::SoundCloud.name())
            .description(description)
            .control(
                ToggleSwitch::new("account-soundcloud", connected || waiting).on_change(
                    move |_, _, cx| {
                        if connected {
                            tab.update(cx, |tab, cx| tab.ask(Provider::SoundCloud, cx));
                            return;
                        }
                        SoundCloudAuth::global(cx).update(cx, |auth, cx| {
                            if waiting {
                                auth.cancel(cx);
                            } else {
                                auth.sign_in(cx);
                            }
                        });
                    },
                ),
            )
    }

    /// Asks before an account is disconnected.
    fn ask(&mut self, provider: Provider, cx: &mut Context<Self>) {
        self.disconnecting = provider;
        self.confirm_disconnect = true;
        cx.notify();
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.confirm_disconnect = false;
        match self.disconnecting {
            Provider::Youtube => self.session.update(cx, |session, cx| session.sign_out(cx)),
            Provider::SoundCloud => {
                SoundCloudAuth::global(cx).update(cx, |auth, cx| auth.sign_out(cx));
            }
        }
        cx.notify();
    }
}

impl Render for AccountTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let searching = !search_query().trim().is_empty();
        let mut rows = vec![self.youtube_row(window, cx)];
        if self.session.read(cx).signed_in() {
            rows.push(likes_row(
                "account-youtube-likes",
                Provider::Youtube,
                MusicService::Youtube,
            ));
        }
        rows.push(self.soundcloud_row(window, cx));
        if SoundCloudAuth::global(cx).read(cx).is_signed_in() {
            rows.push(likes_row(
                "account-soundcloud-likes",
                Provider::SoundCloud,
                MusicService::SoundCloud,
            ));
        }
        if let Some(row) = service_row(cx) {
            rows.insert(0, row);
        }
        let provider = [("provider", self.disconnecting.name())];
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
        rows.push(row);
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
                    .children(rows.into_iter().map(IntoElement::into_any_element)),
            )
            .child(
                AccountConfirmDialog::new(
                    self.confirm_disconnect,
                    t_with("settings.account.methods.disconnect_title", &provider),
                    t_with("settings.account.methods.disconnect_description", &provider),
                    t("settings.connectors.disconnect"),
                )
                .on_close(move |_, cx| {
                    closing.update(cx, |this, cx| {
                        this.confirm_disconnect = false;
                        cx.notify();
                    })
                })
                .on_confirm(move |_, cx| {
                    entity.update(cx, |this, cx| this.disconnect(cx));
                }),
            )
    }
}

#[cfg(test)]
mod tests;
