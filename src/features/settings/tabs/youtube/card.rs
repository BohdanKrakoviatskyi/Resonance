//! `YoutubeAccountCard.tsx` and `YoutubeAccountSwitcher.tsx`.

use gpui::{
    AnyElement, App, Entity, IntoElement, SharedString, Transformation, div, prelude::*, px,
    radians, svg,
};

use super::session::{Accounts, YoutubeSession};
use crate::{
    i18n::t,
    state::{YoutubeAuth, youtube_sign_in_store::SignInReason},
    theme::ActiveTheme as _,
    ui::{
        AccountCard, ConfirmPill, CoverImage, DropdownMenu, MenuIcon, MenuItem, account_card_action,
    },
};

const ICON: &str = "icons/mingcute/youtube-fill.svg";

fn chevron(open: bool, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    let hover = colors.fill;
    div()
        .id("youtube-account-switcher")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(22.))
        .rounded_full()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(
            svg()
                .path("icons/mingcute/down-line.svg")
                .size(px(16.))
                .text_color(colors.text_secondary)
                .with_transformation(Transformation::rotate(radians(if open {
                    std::f32::consts::PI
                } else {
                    0.
                }))),
        )
}

/// The chooser between the accounts of one Google sign-in.
#[derive(IntoElement)]
struct Switcher {
    session: Entity<YoutubeSession>,
}

impl gpui::RenderOnce for Switcher {
    fn render(self, window: &mut gpui::Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state("youtube-switcher", cx, |_, _| false);
        let is_open = *open.read(cx);
        let accounts = match &self.session.read(cx).accounts {
            Accounts::Loaded(accounts) => accounts.clone(),
            _ => Default::default(),
        };
        let items = accounts.iter().enumerate().map(|(ix, account)| {
            let session = self.session.clone();
            let page_id = account.page_id.clone();
            let selected = account.is_selected;
            let avatar = match &account.avatar_url {
                Some(url) => MenuIcon::Image(SharedString::from(url.clone())),
                None => MenuIcon::Svg("icons/mingcute/user1-line.svg".into()),
            };
            MenuItem::new(format!("account-{ix}"), account.name.clone())
                .leading(Some(avatar))
                .active(selected)
                .on_click(move |_, cx| {
                    if !selected {
                        session.update(cx, |session, cx| session.select(page_id.clone(), cx));
                    }
                })
        });
        DropdownMenu::new("youtube-accounts")
            .trigger(chevron(is_open, cx))
            .open(is_open)
            .on_open_change(move |next, _, cx| {
                open.update(cx, |open, cx| {
                    *open = next;
                    cx.notify();
                })
            })
            .items(items)
    }
}

fn action_pill(
    id: &'static str,
    label: SharedString,
    on_click: impl Fn(&mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let colors = cx.colors();
    let hover = colors.btn_primary_bg.opacity(0.9);
    account_card_action(div().id(id))
        .flex()
        .items_center()
        .bg(colors.btn_primary_bg)
        .text_color(colors.btn_primary_text)
        .hover(move |s| s.bg(hover))
        .on_click(move |_, _, cx| on_click(cx))
        .child(label)
        .into_any_element()
}

/// Who is signed in, with sign in, sign out and the account chooser.
pub fn account_card(session: &Entity<YoutubeSession>, cx: &App) -> AnyElement {
    let state = session.read(cx);
    if !state.signed_in() {
        return AccountCard::new(ICON, t("settings.youtube.signed_out_title"))
            .subtitle(t("settings.youtube.signed_out_description"))
            .action(action_pill(
                "youtube-sign-in",
                t("settings.youtube.sign_in"),
                |cx| {
                    YoutubeAuth::global(cx)
                        .update(cx, |auth, cx| auth.show(SignInReason::Manual, cx))
                },
                cx,
            ))
            .into_any_element();
    }
    let signing_out = session.clone();
    let sign_out = ConfirmPill::new(
        "youtube-sign-out",
        t("settings.youtube.sign_out"),
        t("settings.youtube.sign_out"),
        t("common.confirm"),
    )
    .on_confirm(move |_, cx| signing_out.update(cx, |session, cx| session.sign_out(cx)));
    if let Accounts::Failed(error) = &state.accounts {
        let retry = session.clone();
        return div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                AccountCard::new(ICON, t("youtube_auth.connected"))
                    .subtitle(t(error))
                    .action(sign_out),
            )
            .child(div().flex().child(action_pill(
                "youtube-retry",
                t("youtube_auth.retry"),
                move |cx| retry.update(cx, |session, cx| session.load(cx)),
                cx,
            )))
            .into_any_element();
    }
    let account = state.account();
    let name = account
        .map(|account| account.name.clone())
        .unwrap_or_default();
    let detail = account
        .and_then(|account| account.email.clone().or_else(|| account.handle.clone()))
        .unwrap_or_default();
    let mut card = AccountCard::new(ICON, name)
        .subtitle(detail)
        .loading(account.is_none())
        .action(sign_out);
    if let Some(url) = account.and_then(|account| account.avatar_url.clone()) {
        card = card.media(
            CoverImage::new(url)
                .size(px(40.))
                .radius(crate::theme::radius::CONTROL),
        );
    }
    if matches!(&state.accounts, Accounts::Loaded(accounts) if accounts.len() > 1) {
        card = card.title_accessory(Switcher {
            session: session.clone(),
        });
    }
    card.into_any_element()
}
