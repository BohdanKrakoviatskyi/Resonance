//! Port of `YoutubeSignInNotice.tsx` and `announceConnected.ts`: the floating sign-in card.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, App, ClipboardItem, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, anchored, deferred, div, point,
    prelude::FluentBuilder as _, px,
};

use super::{
    activation_panel::{activation_panel, window_panel},
    logo_pattern::{PatternCache, logo_pattern},
};
use crate::{
    i18n,
    innertube::{account::AccountInfo, auth::DeviceCode},
    player::Player,
    state::{YoutubeAuth, YoutubeStatus, youtube_sign_in_store::YoutubeAuthEvent},
    theme::{self, ActiveTheme as _},
    ui::{self, CoverImage, ToastOptions, ToastVariant},
    util::ease::cubic_bezier,
};

const CARD_WIDTH: f32 = 600.;
const CARD_TOP: f32 = 44.;
const CARD_RADIUS: f32 = 26.;
/// Above dialogs, under menus and toasts.
const PRIORITY: usize = 300;
const COPIED_FOR: Duration = Duration::from_millis(1600);

pub struct YoutubeAuthDialog {
    /// Kept so the card still shows its code after an error.
    code: Option<DeviceCode>,
    copied: Option<Task<()>>,
    pattern: Rc<RefCell<PatternCache>>,
    /// Counts openings, to replay the entrance.
    opening: usize,
    was_open: bool,
    _subscriptions: [Subscription; 3],
}

fn connected_description(account: &AccountInfo) -> Option<SharedString> {
    let parts: Vec<&str> = std::iter::once(account.name.as_str())
        .chain(account.email.as_deref())
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · ").into())
}

impl YoutubeAuthDialog {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let youtube = YoutubeAuth::global(cx);
        let player = Player::global(cx);
        let subscriptions = [
            cx.observe(&youtube, |this, youtube, cx| {
                this.sync(youtube.read(cx).open, &youtube.read(cx).status.clone());
                cx.notify();
            }),
            cx.subscribe(&youtube, |_, youtube, event, cx| {
                if matches!(event, YoutubeAuthEvent::Connected(_)) {
                    let description = match &youtube.read(cx).status {
                        YoutubeStatus::SignedIn(account) => connected_description(account),
                        _ => None,
                    };
                    let mut options = ToastOptions::default();
                    if let Some(description) = description {
                        options = options.description(description);
                    }
                    ui::show_toast(
                        cx,
                        i18n::t("youtube_auth.connected"),
                        ToastVariant::Checkmark,
                        options,
                    );
                }
            }),
            // the badge shows the cover of the track that waits
            cx.observe(&player, |this, _, cx| {
                if this.was_open {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            code: None,
            copied: None,
            pattern: Rc::default(),
            opening: 0,
            was_open: false,
            _subscriptions: subscriptions,
        };
        let state = youtube.read(cx);
        let (open, status) = (state.open, state.status.clone());
        this.sync(open, &status);
        this
    }

    fn sync(&mut self, open: bool, status: &YoutubeStatus) {
        if open && !self.was_open {
            self.opening += 1;
        }
        self.was_open = open;
        match status {
            YoutubeStatus::Pending(code) => {
                if self
                    .code
                    .as_ref()
                    .is_none_or(|old| old.user_code != code.user_code)
                {
                    self.code = Some(code.clone());
                    self.copied = None;
                }
            }
            _ if !open => {
                self.code = None;
                self.copied = None;
            }
            _ => {}
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(code) = &self.code else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(code.user_code.clone()));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

/// `size-[60px]` artwork of the current track with a "!" badge.
fn track_badge(cx: &App) -> impl IntoElement {
    let cover = Player::global(cx)
        .read(cx)
        .current_track()
        .map(|track| track.cover_url().to_owned())
        .filter(|url| !url.is_empty());
    div()
        .relative()
        .size(px(60.))
        .flex_none()
        .child(
            div()
                .size_full()
                .rounded(px(12.))
                .bg(cx.colors().fill)
                .children(cover.map(|url| CoverImage::new(url).size(px(60.)).radius(px(12.)))),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-5.))
                .right(px(-5.))
                .flex()
                .size(px(22.))
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(theme::white(1.))
                .text_size(theme::text::BODY)
                .line_height(theme::text::BODY)
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(theme::black(1.))
                .child("!"),
        )
}

fn card_button(id: &'static str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(px(40.))
        .px(px(18.))
        .rounded(px(12.))
        .text_size(px(14.5))
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

impl Render for YoutubeAuthDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let youtube = YoutubeAuth::global(cx).read(cx);
        if !youtube.open {
            return div();
        }
        let failed = youtube.error.is_some() && !youtube.requesting;
        let waiting = youtube.requesting
            || matches!(
                youtube.status,
                YoutubeStatus::Window | YoutubeStatus::Pending(_)
            );
        let by_code = youtube.by_code;
        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let viewport = f32::from(window.viewport_size().width);
        let width = CARD_WIDTH.min(viewport - 24.).max(0.);

        let primary_hover = colors.text_primary.opacity(0.9);
        let primary = card_button(
            "youtube-retry",
            i18n::t(if failed {
                "youtube_auth.retry"
            } else if waiting {
                "youtube_auth.waiting"
            } else {
                "settings.youtube.sign_in"
            }),
        )
        .bg(colors.text_primary.opacity(0.75))
        .text_color(colors.bg_primary.opacity(0.8))
        .when(failed || !waiting, |button| {
            button
                .cursor_pointer()
                .hover(move |s| s.bg(primary_hover))
                .on_click(|_, _, cx| {
                    YoutubeAuth::global(cx).update(cx, |auth, cx| auth.retry(cx));
                })
        });
        let (quiet, quiet_hover) = if dark {
            (theme::white(0.1), theme::white(0.15))
        } else {
            (theme::black(0.06), theme::black(0.1))
        };
        let not_now = card_button("youtube-not-now", i18n::t("youtube_auth.not_now"))
            .bg(quiet)
            .text_color(colors.text_primary)
            .cursor_pointer()
            .hover(move |s| s.bg(quiet_hover))
            .on_click(|_, _, cx| {
                YoutubeAuth::global(cx).update(cx, |auth, cx| auth.dismiss(cx));
            });

        let text = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(track_badge(cx))
            .child(
                div()
                    .mt(px(14.))
                    .text_size(theme::text::HEADING)
                    .line_height(px(22.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::t("youtube_auth.title")),
            )
            .child(
                div()
                    .mt(px(8.))
                    .text_size(theme::text::LABEL)
                    .line_height(px(20.3))
                    .text_color(colors.text_secondary)
                    .child(i18n::t("youtube_auth.description")),
            )
            .child(
                div()
                    .mt(px(16.))
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(primary)
                    .child(not_now),
            );

        let panel = if by_code {
            activation_panel(
                self.code.as_ref(),
                self.copied.is_some(),
                cx.listener(|this, _, _, cx| this.copy(cx)),
                cx,
            )
            .into_any_element()
        } else {
            window_panel(cx).into_any_element()
        };

        let card = div()
            .id("youtube-sign-in")
            .occlude()
            .relative()
            .flex()
            .gap(px(20.))
            .w(px(width))
            .p(px(18.))
            .rounded(px(CARD_RADIUS))
            // no backdrop blur: the same surface nearly opaque
            .bg(colors.bg_elevated.opacity(0.97))
            .shadow(theme::dialog_shadow())
            .text_color(colors.text_primary)
            .child(div().absolute().inset_0().child(logo_pattern(
                &self.pattern,
                CARD_RADIUS,
                colors.text_primary,
            )))
            .child(text)
            .child(panel);

        let ease = cubic_bezier(0.22, 1., 0.36, 1.);
        let entering = div().child(card).with_animation(
            ("youtube-sign-in-enter", self.opening),
            Animation::new(Duration::from_millis(320)).with_easing(ease),
            |layer, delta| layer.opacity(delta).mt(px(-16. * (1. - delta))),
        );

        div().child(
            deferred(
                anchored()
                    .position(point(px((viewport - width) / 2.), px(CARD_TOP)))
                    .child(entering),
            )
            .with_priority(PRIORITY),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gpui::AppContext as _;

    use super::*;
    use crate::theme::ThemeMode;

    fn invented_code() -> DeviceCode {
        DeviceCode {
            user_code: "QWTR-ZXCV".into(),
            verification_url: "https://www.google.com/device".into(),
            device_code: "invented".into(),
            interval: 5,
            expires_in: 1800,
            issued_at: Instant::now(),
        }
    }

    /// The store is filled by hand: nothing here talks to YouTube.
    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_youtube_sign_in() {
        for (mode, suffix) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
            let mut shot = crate::snapshot::Snapshot::open(900., 420., mode, |window, cx| {
                cx.new(|cx| YoutubeAuthDialog::new(window, cx))
            });
            let store = shot.update(|_, cx| YoutubeAuth::global(cx));
            let set = |shot: &mut crate::snapshot::Snapshot,
                       status: YoutubeStatus,
                       requesting: bool,
                       error: Option<&'static str>,
                       name: &str| {
                shot.update(|_, cx| {
                    store.update(cx, |auth, cx| {
                        auth.open = true;
                        auth.by_code = !matches!(status, YoutubeStatus::Window);
                        auth.requesting = requesting;
                        auth.error = error.map(Into::into);
                        auth.status = status;
                        cx.notify();
                    })
                });
                shot.settle(Duration::from_millis(900));
                shot.save(&format!("{name}-{suffix}"));
            };
            set(
                &mut shot,
                YoutubeStatus::Window,
                false,
                None,
                "youtube-window",
            );
            set(
                &mut shot,
                YoutubeStatus::SignedOut,
                true,
                None,
                "youtube-requesting",
            );
            set(
                &mut shot,
                YoutubeStatus::Pending(invented_code()),
                false,
                None,
                "youtube-waiting",
            );
            set(
                &mut shot,
                YoutubeStatus::SignedOut,
                false,
                Some("playlist.load_failed_desc"),
                "youtube-error",
            );
        }
    }
}
