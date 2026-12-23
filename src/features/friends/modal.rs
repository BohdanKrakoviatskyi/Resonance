//! `FriendsModal.tsx`, `FriendsTabs.tsx` and `RequestsPane.tsx`.

use std::time::Duration;

use chrono::Utc;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px, relative, rgb, svg,
};

use super::parts::{
    FriendsShell, PersonList, action_failed, empty_state, incoming_row, matches_query,
    outgoing_row, row_frame, since_month,
};
use crate::{
    i18n::{t, t_with},
    state::{Friends, Modals, modal_store::Modal},
    theme::{ActiveTheme as _, radius, text, white},
    ui::{DropdownMenu, MenuAlign, MenuItem, TextInput, TextInputEvent},
    util::ease,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Friends,
    Requests,
}

/// The friends window: shows while `Modals.open` is `Friends`.
pub struct FriendsModal {
    tab: Tab,
    search: Entity<TextInput>,
    menu: Option<String>,
    open: bool,
    _subscriptions: [Subscription; 3],
}

impl FriendsModal {
    /// A closed window.
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = PersonList::search_input(cx);
        let subscriptions = [
            cx.observe(&Modals::global(cx), |this, modals, cx| {
                let open = matches!(modals.read(cx).open, Some(Modal::Friends));
                if open && !this.open {
                    this.tab = Tab::Friends;
                    this.menu = None;
                    this.search.update(cx, |input, cx| input.set_text("", cx));
                }
                this.open = open;
                cx.notify();
            }),
            cx.observe(&Friends::global(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify()),
        ];
        Self {
            tab: Tab::Friends,
            search,
            menu: None,
            open: false,
            _subscriptions: subscriptions,
        }
    }

    fn tabs(&self, friends: usize, incoming: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let tab = self.tab;
        let button = |which: Tab, label: SharedString, count: usize, cx: &mut Context<Self>| {
            let active = tab == which;
            let accent = which == Tab::Requests;
            div()
                .id(if accent {
                    "tab-requests"
                } else {
                    "tab-friends"
                })
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .h(px(32.))
                .rounded(crate::theme::radius::CONTROL)
                .cursor_pointer()
                .text_size(text::LABEL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active {
                    colors.text_primary
                } else {
                    colors.text_secondary
                })
                .hover(|s| s.text_color(colors.text_primary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = which;
                    cx.notify();
                }))
                .child(label)
                .when(count > 0, |button| {
                    button.child(
                        div()
                            .h(px(18.))
                            .min_w(px(18.))
                            .px(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .text_size(px(12.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .when(accent, |b| {
                                b.bg(rgb(if dark { 0xff453a } else { 0xff3b30 }))
                                    .text_color(white(1.))
                            })
                            .when(!accent, |b| {
                                b.bg(colors.fill_strong).text_color(colors.text_secondary)
                            })
                            .child(count.to_string()),
                    )
                })
        };
        let marker = div()
            .absolute()
            .top(px(0.))
            .bottom(px(0.))
            .w(relative(0.5))
            .rounded(crate::theme::radius::CONTROL)
            .bg(colors.fill_strong)
            .with_animation(
                if tab == Tab::Friends {
                    "marker-friends"
                } else {
                    "marker-requests"
                },
                Animation::new(Duration::from_millis(200)).with_easing(ease::out_quint_ui()),
                move |marker, progress| {
                    let at = if tab == Tab::Requests {
                        progress
                    } else {
                        1. - progress
                    };
                    marker.left(relative(0.5 * at))
                },
            );
        div()
            .mt(px(16.))
            .p(px(3.))
            .rounded(radius::ITEM)
            .bg(colors.fill_subtle)
            .child(
                div()
                    .relative()
                    .flex()
                    .child(marker)
                    .child(button(Tab::Friends, t("friends.tab_friends"), friends, cx))
                    .child(button(
                        Tab::Requests,
                        t("friends.tab_requests"),
                        incoming,
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn friends_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.search.read(cx).text().to_owned();
        let friends = Friends::global(cx).read(cx).friends.clone();
        let now = Utc::now();
        let rows = friends
            .iter()
            .filter(|entry| matches_query(&entry.user, &query))
            .map(|entry| {
                let colors = cx.colors().clone();
                let id = entry.user.id.clone();
                let menu_open = self.menu.as_ref() == Some(&id);
                let date = since_month(&entry.since, now);
                let view = cx.weak_entity();
                let toggled = id.clone();
                let trigger = div()
                    .id(SharedString::from(format!("more-{id}")))
                    .group("more")
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::CONTROL)
                    .cursor_pointer()
                    .child(
                        svg()
                            .path("icons/mingcute/more2-fill.svg")
                            .size(px(18.))
                            .text_color(colors.text_tertiary)
                            .group_hover("more", |s| s.text_color(colors.text_primary)),
                    );
                let menu = DropdownMenu::new(SharedString::from(format!("friend-menu-{id}")))
                    .trigger(trigger)
                    .align(MenuAlign::End)
                    .open(menu_open)
                    .items([MenuItem::new("remove", t("friends.remove"))
                        .icon("icons/ph/user-minus-bold.svg")
                        .icon_size(px(15.))
                        .on_click(|_, cx| action_failed(cx))])
                    .on_open_change(move |open, _, cx| {
                        view.update(cx, |this, cx| {
                            this.menu = open.then(|| toggled.clone());
                            cx.notify();
                        })
                        .ok();
                    });
                row_frame(&entry.user, entry.online, menu_open, cx)
                    .when(!date.is_empty(), |row| {
                        row.child(
                            div()
                                .flex_none()
                                .text_size(text::CAPTION)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_tertiary)
                                .when(menu_open, |d| d.opacity(0.))
                                .group_hover("person-row", |s| s.opacity(0.))
                                .child(t_with("friends.since", &[("date", &date)])),
                        )
                    })
                    .child(
                        div()
                            .absolute()
                            .top(px(14.))
                            .right(px(8.))
                            .when(!menu_open, |d| d.opacity(0.))
                            .group_hover("person-row", |s| s.opacity(1.))
                            .child(menu),
                    )
                    .into_any_element()
            })
            .collect();
        PersonList::render(
            friends.len(),
            &self.search,
            rows,
            t("friends.empty_friends_title"),
            t("friends.empty_friends_text"),
            cx,
        )
    }

    fn requests_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = Friends::global(cx);
        let (incoming, outgoing) = {
            let store = store.read(cx);
            (store.incoming.clone(), store.outgoing.clone())
        };
        if incoming.is_empty() && outgoing.is_empty() {
            return empty_state(
                "icons/ph/tray-bold.svg",
                t("friends.empty_requests_title"),
                t("friends.empty_requests_text"),
                cx,
            );
        }
        let colors = cx.colors().clone();
        let now = Utc::now();
        let section = |title: SharedString, count: usize, first: bool| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .mt(px(if first { 4. } else { 12. }))
                .mb(px(4.))
                .px(px(8.))
                .text_size(text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_tertiary)
                .child(title)
                .child(div().opacity(0.7).child(count.to_string()))
        };
        let mut list = div()
            .id("requests")
            .mt(px(8.))
            .mx(px(-8.))
            .mb(px(-8.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.));
        if !incoming.is_empty() {
            list = list
                .child(section(t("friends.section_incoming"), incoming.len(), true))
                .children(incoming.iter().map(|entry| incoming_row(entry, now, cx)));
        }
        if !outgoing.is_empty() {
            list = list
                .child(section(
                    t("friends.section_outgoing"),
                    outgoing.len(),
                    incoming.is_empty(),
                ))
                .children(outgoing.iter().map(|entry| outgoing_row(entry, now, cx)));
        }
        list.into_any_element()
    }
}

impl Render for FriendsModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (friends, incoming) = {
            let store = Friends::global(cx);
            let store = store.read(cx);
            (store.friends.len(), store.incoming.len())
        };
        let open = self.open;
        let shell = FriendsShell::new("friends-modal", open, t("friends.title"), |_, cx| {
            Modals::global(cx).update(cx, |modals, cx| modals.close(cx));
        })
        .count(friends);
        if !open {
            return shell;
        }
        let pane = match self.tab {
            Tab::Friends => self.friends_pane(cx),
            Tab::Requests => self.requests_pane(cx),
        };
        let tabs = self.tabs(friends, incoming, cx);
        shell.child(tabs).child(pane)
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
    fn snapshot_friends() {
        for (mode, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
            let mut view = None;
            let mut shot = Snapshot::open(900., 760., mode, |window, cx| {
                let entity = cx.new(|cx| FriendsModal::new(window, cx));
                view = Some(entity.clone());
                entity
            });
            shot.update(|_, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.show(Modal::Friends, cx));
            });
            shot.settle(Duration::from_millis(800));
            shot.save(&format!("friends-{name}"));
        }
    }
}
