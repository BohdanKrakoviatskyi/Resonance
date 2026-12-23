//! `ShareModal.tsx`, with the link, its preview card and QR code.

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px, svg,
};

use crate::{
    features::friends::{FriendsShell, PersonList, SendRow, matches_query},
    i18n::t,
    state::{
        Friends, Modals,
        modal_store::Modal,
        share_store::{ShareKind, SharedItem, share_url},
    },
    theme::{ActiveTheme as _, radius, text},
    ui::{CoverImage, QrCode, TextInput, TextInputEvent, ToastOptions, ToastVariant, show_toast},
    util::cover,
};

/// The share dialog: shows while `Modals.open` is `Share`.
pub struct ShareModal {
    search: Entity<TextInput>,
    item: Option<SharedItem>,
    open: bool,
    _subscriptions: [Subscription; 3],
}

impl ShareModal {
    /// A closed dialog.
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = PersonList::search_input(cx);
        let subscriptions = [
            cx.observe(&Modals::global(cx), |this, modals, cx| {
                let item = match &modals.read(cx).open {
                    Some(Modal::Share(item)) => Some(item.clone()),
                    _ => None,
                };
                this.open = item.is_some();
                // the last item stays while closed, as in the original
                if let Some(item) = item
                    && this.item.as_ref() != Some(&item)
                {
                    this.item = Some(item);
                    this.search.update(cx, |input, cx| input.set_text("", cx));
                }
                cx.notify();
            }),
            cx.observe(&Friends::global(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify()),
        ];
        Self {
            search,
            item: None,
            open: false,
            _subscriptions: subscriptions,
        }
    }

    fn recipients(&self, cx: &App) -> AnyElement {
        let query = self.search.read(cx).text().to_owned();
        let store = Friends::global(cx);
        let friends = &store.read(cx).friends;
        let rows = friends
            .iter()
            .filter(|entry| matches_query(&entry.user, &query))
            .map(|entry| SendRow::render(entry, cx))
            .collect();
        PersonList::render(
            friends.len(),
            &self.search,
            rows,
            t("friends.empty_friends_title"),
            t("share.empty_text"),
            cx,
        )
    }
}

/// Puts the link on the clipboard and says so.
fn copy_link(url: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(url));
    show_toast(
        cx,
        t("common.link_copied"),
        ToastVariant::Checkmark,
        ToastOptions::default().id("share-link-copied"),
    );
}

fn kind_key(kind: ShareKind) -> &'static str {
    match kind {
        ShareKind::Artist => "share.kind_artist",
        ShareKind::Album => "share.kind_album",
        ShareKind::Playlist => "share.kind_playlist",
        ShareKind::Track => "share.kind_track",
        ShareKind::Profile => "share.kind_profile",
    }
}

fn preview_card(item: &SharedItem, cx: &App) -> AnyElement {
    let colors = cx.colors();
    let round = matches!(item.kind, ShareKind::Artist | ShareKind::Profile);
    let corner = if round { radius::FULL } else { radius::CONTROL };
    let kind = t(kind_key(item.kind));
    let detail: SharedString = match &item.subtitle {
        Some(subtitle) => format!("{kind} · {subtitle}").into(),
        None => kind,
    };
    div()
        .mt(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .p(px(8.))
        .rounded(radius::ITEM)
        .bg(colors.fill_subtle)
        .child(
            div().flex_none().size(px(56.)).child(
                CoverImage::new(cover::sized(
                    item.artwork_url.as_deref().unwrap_or_default(),
                    112,
                ))
                .size(px(56.))
                .radius(corner)
                .fallback(move |_, cx| {
                    let colors = cx.colors();
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(corner)
                        .bg(colors.fill)
                        .child(
                            svg()
                                .path("icons/mingcute/music2-line.svg")
                                .size(px(22.))
                                .text_color(colors.text_tertiary),
                        )
                        .into_any_element()
                }),
            ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(text::TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(item.title.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_tertiary)
                        .child(detail),
                ),
        )
        .into_any_element()
}

fn link_block(url: String, cx: &App) -> AnyElement {
    let colors = cx.colors();
    let copied = url.clone();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .mt(px(10.))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(40.))
                .pl(px(12.))
                .pr(px(4.))
                .rounded(radius::ITEM)
                .bg(colors.fill)
                .child(
                    svg()
                        .path("icons/mingcute/link-line.svg")
                        .flex_none()
                        .size(px(15.))
                        .text_color(colors.text_tertiary),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_secondary)
                        .child(url.clone()),
                )
                .child(
                    div()
                        .id("copy-link")
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .h(px(32.))
                        .px(px(12.))
                        .rounded(crate::theme::radius::CONTROL)
                        .cursor_pointer()
                        .bg(colors.btn_primary_bg)
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.btn_primary_text)
                        .hover(|s| s.opacity(0.9))
                        .on_click(move |_, _, cx| copy_link(copied.clone(), cx))
                        .child(
                            svg()
                                .path("icons/mingcute/copy-line.svg")
                                .size(px(14.))
                                .text_color(colors.btn_primary_text),
                        )
                        .child(t("player.room.copy_link")),
                ),
        )
        // dark modules on white, so phones can read it in both themes
        .child(
            div()
                .p(px(10.))
                .rounded(radius::ITEM)
                .bg(crate::ui::qr_inks(cx).0)
                .child(
                    QrCode::new(url)
                        .size(px(128.))
                        .color(crate::ui::qr_inks(cx).1),
                ),
        )
        .into_any_element()
}

impl Render for ShareModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = FriendsShell::new(
            "share-modal",
            self.open,
            t("common.link_copied"),
            |_, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
            },
        );
        let Some(item) = self.item.clone().filter(|_| self.open) else {
            return shell;
        };
        let colors = cx.colors().clone();
        let line = match &item.subtitle {
            Some(subtitle) => format!("{} — {subtitle}", item.title),
            None => item.title.clone(),
        };
        let url = share_url(item.kind, &item.item_id);
        shell.child(
            div()
                .id("share-body")
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .mt(px(6.))
                        .truncate()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_tertiary)
                        .child(line),
                )
                .child(div().flex_none().child(preview_card(&item, cx)))
                .when_some(url, |body, url| {
                    body.child(div().flex_none().child(link_block(url, cx)))
                })
                .child(div().flex_none().child(self.recipients(cx))),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::AppContext as _;

    use super::*;
    use crate::{snapshot::Snapshot, theme::ThemeMode};

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_share() {
        for (mode, name) in [
            (ThemeMode::Dark, "share-dark"),
            (ThemeMode::Light, "share-light"),
        ] {
            let mut shot = Snapshot::open(900., 760., mode, |window, cx| {
                cx.new(|cx| ShareModal::new(window, cx))
            });
            shot.update(|_, cx| {
                crate::state::share_store::open_share(
                    SharedItem {
                        kind: ShareKind::Track,
                        item_id: "dQw4w9WgXcQ".into(),
                        title: "Never Gonna Give You Up".into(),
                        subtitle: Some("Rick Astley".into()),
                        artwork_url: None,
                    },
                    cx,
                );
            });
            shot.settle(Duration::from_millis(700));
            shot.save(name);
        }
    }
}
