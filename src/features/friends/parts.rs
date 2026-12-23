//! `FriendsModalShell.tsx`, `PersonList.tsx` and `PersonRows.tsx`.

use std::rc::Rc;

use chrono::{DateTime, Datelike as _, Utc};
use gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, rgb, svg,
};

use crate::{
    i18n::{t, t_with},
    state::friends_store::{FriendEntry, FriendPerson, RequestEntry},
    theme::{ActiveTheme as _, radius, text},
    ui::{Dialog, ScrollableText, TextInput, ToastOptions, ToastVariant, UserAvatar, show_toast},
};

/// `#f5f5f7` / `#161618`, the solid surface of these dialogs.
pub(crate) fn card_surface(cx: &App) -> gpui::Hsla {
    if cx.theme().is_dark {
        rgb(0x161618).into()
    } else {
        rgb(0xf5f5f7).into()
    }
}

/// Runs when the shell is asked to close.
type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The dialog of friends, share and the like: a title, an optional count and a close button.
#[derive(IntoElement)]
pub struct FriendsShell {
    id: &'static str,
    open: bool,
    title: SharedString,
    count: usize,
    on_close: CloseHandler,
    children: Vec<AnyElement>,
}

impl FriendsShell {
    /// A 440px dialog.
    pub fn new(
        id: &'static str,
        open: bool,
        title: impl Into<SharedString>,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            open,
            title: title.into(),
            count: 0,
            on_close: Rc::new(on_close),
            children: Vec::new(),
        }
    }

    /// The number after the title, hidden at zero.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// Adds content under the title.
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
}

impl RenderOnce for FriendsShell {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let close = self.on_close.clone();
        let dismiss = self.on_close;
        Dialog::new(self.id)
            .open(self.open)
            .max_width(px(440.))
            .priority(260)
            .animate_height()
            .backdrop(crate::theme::black(0.4))
            .bg(card_surface(cx))
            .on_close(move |window, cx| dismiss(window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .pr(px(36.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(22.))
                                    .line_height(px(26.4))
                                    .font_family(crate::theme::font::DISPLAY)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors.text_primary)
                                    .child(self.title),
                            )
                            .when(self.count > 0, |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .text_size(text::LABEL)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors.text_tertiary)
                                        .child(self.count.to_string()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("close")
                            .absolute()
                            .top(px(-10.))
                            .right(px(10.))
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(9.))
                            .cursor_pointer()
                            .group("close")
                            .hover(|s| s.bg(colors.fill))
                            .on_click(move |_, window, cx| close(window, cx))
                            .child(
                                svg()
                                    .path("icons/mingcute/close-line.svg")
                                    .size(px(17.))
                                    .text_color(colors.text_tertiary)
                                    .group_hover("close", |s| s.text_color(colors.text_primary)),
                            ),
                    )
                    .children(self.children),
            )
    }
}

/// `displayName`, else `username`.
pub(crate) fn person_name(person: &FriendPerson) -> String {
    crate::ui::user_display_name(
        person.display_name.as_deref(),
        person.username.as_deref(),
        None,
    )
    .unwrap_or_default()
}

/// `matchesQuery`.
pub(crate) fn matches_query(person: &FriendPerson, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    needle.is_empty()
        || [&person.display_name, &person.username]
            .into_iter()
            .flatten()
            .any(|value| value.to_lowercase().contains(&needle))
}

/// `formatSinceMonth`: the month, with the year when it is not this one.
pub(crate) fn since_month(iso: &str, now: DateTime<Utc>) -> String {
    let Ok(date) = DateTime::parse_from_rfc3339(iso) else {
        return String::new();
    };
    if date.year() == now.year() {
        date.format("%b").to_string()
    } else {
        date.format("%b %Y").to_string()
    }
}

/// How long ago a request was made.
pub(crate) fn ago(iso: &str, now: DateTime<Utc>) -> SharedString {
    let Ok(then) = DateTime::parse_from_rfc3339(iso) else {
        return SharedString::default();
    };
    let minutes = (now - then.with_timezone(&Utc)).num_minutes().max(0);
    let (key, count) = match minutes {
        0 => return t("friends.just_now"),
        1..60 => ("profile.minutes_ago", minutes),
        60..1440 => ("profile.hours_ago", minutes / 60),
        _ => ("profile.days_ago", minutes / 1440),
    };
    plural(key, count as usize)
}

/// `t(key, {count})` with the `_one`/`_other` forms.
pub(crate) fn plural(key: &str, count: usize) -> SharedString {
    let form = if count == 1 { "one" } else { "other" };
    t_with(&format!("{key}_{form}"), &[("count", &count.to_string())])
}

/// Friendship lived on the server: the buttons of a row can only say that it did not work.
pub(crate) fn action_failed(cx: &mut App) {
    show_toast(
        cx,
        t("friends.action_failed"),
        ToastVariant::Error,
        ToastOptions::default(),
    );
}

/// The avatar, name and handle of a row, with whatever comes after.
pub(crate) fn row_frame(
    person: &FriendPerson,
    online: bool,
    highlighted: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let colors = cx.colors().clone();
    let name = person_name(person);
    let avatar = div()
        .relative()
        .flex_none()
        .child(
            UserAvatar::new()
                .name(name.clone())
                .url(person.avatar_url.clone())
                .size(px(40.))
                .borderless()
                .background(colors.bg_panel),
        )
        .when(online, |avatar| {
            avatar.child(
                div()
                    .absolute()
                    .right(px(-3.))
                    .bottom(px(-3.))
                    .size(px(14.))
                    .p(px(2.5))
                    .rounded_full()
                    .bg(colors.bg_primary)
                    .child(div().size_full().rounded_full().bg(rgb(0x34c759))),
            )
        });
    let id = SharedString::from(format!("person-{}", person.id));
    let words = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(1.))
        .child(
            ScrollableText::new(SharedString::from(format!("{id}-name")), name)
                .text_size(text::TITLE)
                .line_height(px(18.75))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary),
        )
        .children(person.username.as_ref().map(|username| {
            ScrollableText::new(
                SharedString::from(format!("{id}-handle")),
                format!("@{username}"),
            )
            .text_size(text::BODY)
            .line_height(px(16.25))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_tertiary)
        }));
    div()
        .id(id.clone())
        .group("person-row")
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .h(px(56.))
        .px(px(8.))
        .rounded(radius::ITEM)
        .when(highlighted, |row| row.bg(colors.fill_subtle))
        .when(!highlighted, |row| row.hover(|s| s.bg(colors.fill_subtle)))
        .child(avatar)
        .child(words)
}

/// A rounded 32px button of a row.
pub(crate) fn pill(
    id: impl Into<gpui::ElementId>,
    bg: gpui::Hsla,
    color: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .h(px(32.))
        .px(px(12.))
        .rounded_full()
        .cursor_pointer()
        .bg(bg)
        .text_size(text::LABEL)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
}

/// A friend in the share dialog, with its Send button.
pub struct SendRow;

impl SendRow {
    /// The row; sending needs the original app's server, so it reports a failure.
    pub fn render(entry: &FriendEntry, cx: &App) -> AnyElement {
        let colors = cx.colors();
        row_frame(&entry.user, entry.online, false, cx)
            .child(
                pill(
                    SharedString::from(format!("send-{}", entry.user.id)),
                    colors.fill,
                    colors.text_primary,
                )
                .hover(|s| s.bg(colors.fill_strong))
                .on_click(|_, _, cx| action_failed(cx))
                .child(t("share.send")),
            )
            .into_any_element()
    }
}

/// The centred block of an empty list.
pub(crate) fn empty_state(
    icon: &'static str,
    title: SharedString,
    body: SharedString,
    cx: &App,
) -> AnyElement {
    let colors = cx.colors();
    div()
        .mt(px(18.))
        .h(px(190.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(36.))
        .rounded(px(14.))
        .bg(colors.fill_subtle)
        .text_center()
        .child(
            div()
                .mb(px(6.))
                .size(px(44.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(14.))
                .bg(colors.fill)
                .child(
                    svg()
                        .path(icon)
                        .size(px(22.))
                        .text_color(colors.text_secondary),
                ),
        )
        .child(
            div()
                .text_size(text::TITLE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(text::BODY)
                .line_height(px(18.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.text_tertiary)
                .child(body),
        )
        .into_any_element()
}

/// The search field and the rows of friends, or the empty block.
pub struct PersonList;

impl PersonList {
    /// A search field for [`PersonList::render`].
    pub fn search_input(cx: &mut App) -> Entity<TextInput> {
        use gpui::AppContext as _;
        cx.new(|cx| TextInput::new(cx).placeholder(t("friends.search")).bare())
    }

    /// `rows` are the friends that match the search field; `total` counts all of them.
    pub fn render(
        total: usize,
        search: &Entity<TextInput>,
        rows: Vec<AnyElement>,
        empty_title: SharedString,
        empty_text: SharedString,
        cx: &App,
    ) -> AnyElement {
        if total == 0 {
            return empty_state("icons/ph/users-bold.svg", empty_title, empty_text, cx);
        }
        let colors = cx.colors();
        let nothing = rows.is_empty();
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mt(px(12.))
                    .h(px(38.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(12.))
                    .rounded(radius::ITEM)
                    .bg(colors.fill)
                    .text_size(text::LABEL)
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        svg()
                            .path("icons/ph/magnifying-glass-bold.svg")
                            .flex_none()
                            .size(px(15.))
                            .text_color(colors.text_tertiary),
                    )
                    .child(div().flex_1().min_w_0().child(search.clone())),
            )
            .child(
                div()
                    .id("person-list")
                    .mt(px(10.))
                    .mx(px(-8.))
                    .mb(px(-8.))
                    .max_h(px(372.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(rows)
                    .when(nothing, |list| {
                        list.child(
                            div()
                                .py(px(40.))
                                .text_center()
                                .text_size(text::LABEL)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors.text_tertiary)
                                .child(t("friends.empty_search")),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// The time and two buttons of an incoming request.
pub(crate) fn incoming_row(entry: &RequestEntry, now: DateTime<Utc>, cx: &App) -> AnyElement {
    let colors = cx.colors();
    let id = &entry.user.id;
    row_frame(&entry.user, false, false, cx)
        .child(row_time(ago(&entry.created_at, now), cx))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .child(
                    pill(
                        SharedString::from(format!("accept-{id}")),
                        colors.text_primary,
                        colors.bg_primary,
                    )
                    .hover(|s| s.opacity(0.9))
                    .on_click(|_, _, cx| action_failed(cx))
                    .child(
                        svg()
                            .path("icons/ph/check-bold.svg")
                            .size(px(14.))
                            .text_color(colors.bg_primary),
                    )
                    .child(t("friends.accept")),
                )
                .child(
                    pill(
                        SharedString::from(format!("decline-{id}")),
                        colors.fill,
                        colors.text_primary,
                    )
                    .w(px(32.))
                    .px(px(0.))
                    .hover(|s| s.bg(colors.fill_strong))
                    .tooltip(crate::ui::tooltip(t("friends.decline")))
                    .on_click(|_, _, cx| action_failed(cx))
                    .child(
                        svg()
                            .path("icons/ph/x-bold.svg")
                            .size(px(12.))
                            .text_color(colors.text_primary),
                    ),
                ),
        )
        .into_any_element()
}

/// The time and Cancel button of a sent request.
pub(crate) fn outgoing_row(entry: &RequestEntry, now: DateTime<Utc>, cx: &App) -> AnyElement {
    let colors = cx.colors();
    row_frame(&entry.user, false, false, cx)
        .child(row_time(ago(&entry.created_at, now), cx))
        .child(
            pill(
                SharedString::from(format!("cancel-{}", entry.user.id)),
                colors.fill_subtle,
                colors.text_secondary,
            )
            .hover(|s| s.bg(colors.fill).text_color(colors.text_primary))
            .on_click(|_, _, cx| action_failed(cx))
            .child(t("friends.cancel")),
        )
        .into_any_element()
}

fn row_time(text_value: SharedString, cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .text_size(text::CAPTION)
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.colors().text_tertiary)
        .child(text_value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_names_and_handles() {
        let person = FriendPerson {
            id: "1".into(),
            username: Some("mira_k".into()),
            display_name: Some("Мира".into()),
            avatar_url: None,
        };
        assert!(matches_query(&person, " мир"));
        assert!(matches_query(&person, "MIRA"));
        assert!(!matches_query(&person, "joe"));
        assert_eq!(person_name(&person), "Мира");
    }

    #[test]
    fn writes_the_month_of_a_friendship() {
        let now = DateTime::parse_from_rfc3339("2026-12-22T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(since_month("2026-03-01T00:00:00Z", now), "Mar");
        assert_eq!(since_month("2025-03-01T00:00:00Z", now), "Mar 2025");
        assert_eq!(since_month("soon", now), "");
    }
}
