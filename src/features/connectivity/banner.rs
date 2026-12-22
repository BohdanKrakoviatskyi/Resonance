//! Port of `ConnectionIssueModal.tsx`, with the recovery toasts of `connectionController.ts`.
//! The original has no banner: the issue shows as this dialog and as the sidebar's badge.
//!
//! Only `offline` and `youtube_blocked` can happen without Liner's server, so the news links, the
//! remote note and the outage hint of the server issues are not here.

use gpui::{Context, FontWeight, IntoElement, Render, Subscription, Window, div, prelude::*, px};

use crate::{
    i18n,
    state::{Connectivity, connectivity_store::ConnectionIssue},
    theme::{self, ActiveTheme as _},
    ui::{self, Dialog, DialogActions, DialogButton, ToastOptions, ToastVariant},
};

const DISCORD_URL: &str = "https://discord.gg/liner";
const TOAST_ID: &str = "connection-status";

fn copy(issue: ConnectionIssue) -> (&'static str, &'static str) {
    match issue {
        ConnectionIssue::Offline => (
            "offline.issue_offline_title",
            "connectivity.issue_offline_desc",
        ),
        // the original's blocked text promises Liner's servers; this one does not
        ConnectionIssue::YoutubeBlocked => (
            "offline.issue_youtube_unreachable_title",
            "offline.issue_youtube_unreachable_desc",
        ),
    }
}

/// The connection dialog; the shell mounts it once.
pub struct ConnectivityBanner {
    shown: ConnectionIssue,
    previous: Option<ConnectionIssue>,
    /// "Try again" was pressed and its probe is running.
    retrying: bool,
    _subscription: Subscription,
}

impl ConnectivityBanner {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Connectivity::global(cx);
        let subscription = cx.observe(&store, |this, _, cx| this.sync(cx));
        let active = store.read(cx).active_issue;
        Self {
            shown: active.unwrap_or(ConnectionIssue::Offline),
            previous: active,
            retrying: false,
            _subscription: subscription,
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let store = Connectivity::global(cx).read(cx);
        let (active, checking) = (store.active_issue, store.checking);
        if let Some(issue) = active {
            self.shown = issue;
        }
        if let (Some(previous), None) = (self.previous, active) {
            announce_back(previous, cx);
        }
        self.previous = active;
        self.retrying &= checking;
        cx.notify();
    }
}

fn announce_back(previous: ConnectionIssue, cx: &mut Context<ConnectivityBanner>) {
    let (title, description) = match previous {
        ConnectionIssue::YoutubeBlocked => {
            ("offline.youtube_back_title", "offline.youtube_back_desc")
        }
        ConnectionIssue::Offline => ("offline.back_online_title", "offline.back_online_desc"),
    };
    ui::show(
        cx,
        i18n::t(title),
        ToastVariant::Success,
        ToastOptions::default()
            .id(TOAST_ID)
            .description(i18n::t(description)),
    );
}

impl Render for ConnectivityBanner {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = Connectivity::global(cx);
        let open = {
            let store = store.read(cx);
            store.modal_open && store.active_issue.is_some()
        };
        let colors = cx.colors();
        let dark = cx.theme().is_dark;
        let blocked = self.shown == ConnectionIssue::YoutubeBlocked;
        let (title, description) = copy(self.shown);

        let primary = |button: DialogButton| {
            let button = button.primary().flex_auto().min_w_0().px(px(10.));
            if dark {
                button.bg(theme::white(1.)).text_color(theme::black(1.))
            } else {
                button
            }
        };
        let row_button = |button: DialogButton| button.flex_auto().min_w_0().px(px(10.));

        let retry = DialogButton::new("connection-retry")
            .label(i18n::t("offline.try_again"))
            .loading(self.retrying)
            .on_click(cx.listener(|this, _, _, cx| {
                this.retrying = true;
                Connectivity::global(cx).update(cx, |store, cx| store.check(cx));
                cx.notify();
            }));
        let dismiss = DialogButton::new("connection-dismiss")
            .label(i18n::t("connectivity.dismiss"))
            .on_click(|_, _, cx| {
                Connectivity::global(cx).update(cx, |store, cx| store.close_modal(cx));
            });

        let mut actions = DialogActions::new().mt(px(20.)).flex_nowrap();
        if blocked {
            actions = actions.child(primary(
                DialogButton::new("connection-discord")
                    .icon("icons/mingcute/discord-fill.svg")
                    .label(i18n::t("connectivity.open_discord_ticket"))
                    .on_click(|_, _, cx| cx.open_url(DISCORD_URL)),
            ));
        }
        actions = actions
            .child(if blocked {
                row_button(retry)
            } else {
                primary(retry)
            })
            .child(if blocked {
                row_button(dismiss)
                    .bg(colors.fill_subtle)
                    .text_color(colors.text_secondary)
            } else {
                row_button(dismiss)
            });

        Dialog::new("connection-issue")
            .open(open)
            .max_width(px(480.))
            .priority(260)
            .on_close(|_, cx| {
                Connectivity::global(cx).update(cx, |store, cx| store.close_modal(cx));
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .line_height(px(21.25))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text_primary)
                                    .child(i18n::t(title)),
                            )
                            .child(
                                div()
                                    .text_size(theme::text::BODY)
                                    .line_height(px(18.85))
                                    .text_color(colors.text_tertiary)
                                    .child(i18n::t(description)),
                            ),
                    )
                    .child(actions),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        Window, div, px,
    };

    use super::ConnectivityBanner;
    use crate::{
        features::{connectivity::SidebarStatusBadge, updater::UpdateDialog},
        snapshot::Snapshot,
        state::{
            Connectivity, Updater,
            connectivity_store::ConnectionIssue,
            updater_store::{UpdateInfo, UpdaterStatus},
        },
        theme::ThemeMode,
    };

    struct Notices(Entity<ConnectivityBanner>, Entity<UpdateDialog>);

    impl Render for Notices {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(div().w(px(56.)).pt(px(8.)).child(SidebarStatusBadge::new()))
                .child(self.0.clone())
                .child(self.1.clone())
        }
    }

    fn open(mode: ThemeMode) -> Snapshot {
        let mut shot = Snapshot::open(640., 380., mode, |window, cx| {
            let banner = cx.new(|cx| ConnectivityBanner::new(window, cx));
            let update = cx.new(|cx| UpdateDialog::new(window, cx));
            cx.new(|_| Notices(banner, update))
        });
        // let the start-up probe answer before overriding it
        shot.settle(Duration::from_secs(3));
        shot
    }

    fn set_issue(shot: &mut Snapshot, issue: ConnectionIssue) {
        shot.update(|_, cx| {
            Connectivity::global(cx).update(cx, |store, cx| {
                store.active_issue = Some(issue);
                store.modal_open = true;
                cx.notify();
            })
        });
        shot.settle(Duration::from_millis(400));
    }

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_notices() {
        for (mode, suffix) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
            let mut shot = open(mode);
            set_issue(&mut shot, ConnectionIssue::YoutubeBlocked);
            shot.save(&format!("connection-blocked-{suffix}"));
            set_issue(&mut shot, ConnectionIssue::Offline);
            shot.save(&format!("connection-offline-{suffix}"));
            shot.update(|_, cx| {
                Connectivity::global(cx).update(cx, |store, cx| store.close_modal(cx));
                Updater::global(cx).update(cx, |updater, cx| {
                    updater.status = UpdaterStatus::Available;
                    updater.update_info = Some(UpdateInfo {
                        version: "1.4.0".into(),
                        release_notes: None,
                    });
                    updater.is_dialog_open = true;
                    cx.notify();
                });
            });
            shot.settle(Duration::from_millis(400));
            shot.save(&format!("update-{suffix}"));
        }
    }
}
