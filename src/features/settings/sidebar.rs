//! `SettingsSidebar.tsx`, `SettingsNavItem.tsx` and `SettingsUserFooter.tsx`.

use gpui::{
    App, ClickEvent, Div, ElementId, Entity, FontWeight, ScrollHandle, SharedString, SpringConfig,
    Stateful, Window, div, prelude::*, px, rgb, svg,
};

use super::{
    fade::faded,
    nav::{TAB_GROUPS, TabId},
};
use crate::{
    i18n::t,
    state::{YoutubeAuth, YoutubeStatus},
    theme::{self, ActiveTheme, radius},
    ui::{
        TextInput, TooltipExt as _, UserAvatar, measure_item, measure_track, sliding_pill,
        use_pill_track,
    },
};

const DOCS_URL: &str = "https://github.com/BohdanKrakoviatskyi/Resonance/blob/main/README.md";
const SUPPORT_URL: &str = "https://github.com/BohdanKrakoviatskyi/Resonance/issues";

/// What the sidebar draws and reports.
pub struct Sidebar {
    pub search: Entity<TextInput>,
    pub query: String,
    pub active: TabId,
    pub scroll: ScrollHandle,
}

impl Sidebar {
    /// The 240px column; `select` runs when a tab is clicked.
    pub fn element(
        self,
        select: impl Fn(TabId, &mut Window, &mut App) + Clone + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let background = cx.colors().bg_canvas;
        let track = use_pill_track(&ElementId::from("settings-nav"), window, cx);
        let tertiary = cx.colors().text_tertiary;
        let groups: Vec<(&str, Vec<TabId>)> = TAB_GROUPS
            .iter()
            .map(|(label, ids)| {
                let ids = ids
                    .iter()
                    .copied()
                    .filter(|id| self.query.trim().is_empty() || id.matches(&self.query))
                    .collect::<Vec<_>>();
                (*label, ids)
            })
            .filter(|group| !group.1.is_empty())
            .collect();
        let active_index = groups
            .iter()
            .flat_map(|group| &group.1)
            .position(|id| *id == self.active);
        let pill = sliding_pill(
            &track,
            active_index,
            SpringConfig::new(520., 40., 1.),
            div().rounded(radius::CONTROL).bg(cx.colors().fill_hover),
            cx,
        );
        let measured = pill.is_some();

        let mut index = 0;
        let mut list = div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(18.))
            .px(px(10.))
            .pt(px(4.))
            .pb(px(12.))
            .child(measure_track(&track))
            .children(pill);
        if groups.is_empty() {
            list = list.child(
                div()
                    .px(px(8.))
                    .text_size(theme::text::CAPTION)
                    .text_color(tertiary)
                    .child(t("search.no_results")),
            );
        }
        for (label, ids) in groups {
            let mut group = group_column(label, cx);
            for id in ids {
                let active = id == self.active;
                let select = select.clone();
                group = group.child(
                    nav_item(
                        ("settings-tab", index),
                        id.icon(),
                        t(id.label_key()),
                        active,
                        cx,
                    )
                    .when(active && !measured, |item| item.bg(cx.colors().fill_hover))
                    .child(measure_item(&track, index))
                    .on_click(move |_, window, cx| select(id, window, cx)),
                );
                index += 1;
            }
            list = list.child(group);
        }
        list = list.child(
            group_column("settings.groups.help", cx)
                .child(
                    nav_item(
                        "settings-docs",
                        "icons/solar/book2.svg",
                        t("settings.docs"),
                        false,
                        cx,
                    )
                    .on_click(|_: &ClickEvent, _, cx| cx.open_url(DOCS_URL)),
                )
                .child(
                    nav_item(
                        "settings-support",
                        "icons/solar/question-circle.svg",
                        t("settings.support"),
                        false,
                        cx,
                    )
                    .on_click(|_: &ClickEvent, _, cx| cx.open_url(SUPPORT_URL)),
                ),
        );

        let scroller = div()
            .id("settings-nav-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(list);

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(240.))
            .min_h_0()
            .child(div().flex_shrink_0().p(px(12.)).child(self.search.clone()))
            .child(faded(scroller, &self.scroll, background, (px(0.), px(0.))))
            .child(footer(cx))
    }
}

fn group_column(label_key: &str, cx: &App) -> Div {
    div().flex().flex_col().flex_shrink_0().gap(px(1.)).child(
        div()
            .px(px(9.))
            .pb(px(6.))
            .text_size(theme::text::CAPTION)
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(cx.colors().text_tertiary)
            .child(t(label_key)),
    )
}

fn nav_item(
    id: impl Into<ElementId>,
    icon: &'static str,
    label: SharedString,
    active: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = cx.colors();
    let (primary, secondary) = (colors.text_primary, colors.text_secondary);
    let group: SharedString = "settings-nav-item".into();
    div()
        .id(id.into())
        .group(group.clone())
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(10.))
        .w_full()
        .h(px(32.))
        .px(px(9.))
        .rounded(radius::CONTROL)
        .cursor_pointer()
        .text_size(theme::text::BODY)
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if active { primary } else { secondary })
        .when(!active, |item| {
            item.hover(move |style| style.text_color(primary))
        })
        .child(
            svg()
                .path(icon)
                .relative()
                .flex_shrink_0()
                .size(px(16.))
                .text_color(if active {
                    primary
                } else {
                    colors.text_tertiary
                })
                .when(!active, |icon| {
                    icon.group_hover(group, move |style| style.text_color(secondary))
                }),
        )
        .child(div().relative().min_w_0().truncate().child(label))
}

/// The signed-in YouTube account, or the app's own name without one.
fn footer(cx: &App) -> Div {
    let colors = cx.colors();
    let account = match &YoutubeAuth::global(cx).read(cx).status {
        YoutubeStatus::SignedIn(info) => Some(info.clone()),
        _ => None,
    };
    let name: SharedString = account
        .as_ref()
        .map_or_else(|| "Resonance".into(), |info| info.name.clone().into());
    let handle: SharedString = account
        .as_ref()
        .and_then(|info| info.handle.clone())
        .map_or_else(|| t("settings.manage_account"), Into::into);
    let avatar = account.as_ref().and_then(|info| info.avatar_url.clone());
    let signed_in = account.is_some();
    let red: gpui::Hsla = rgb(0xef4444).into();
    let tertiary = colors.text_tertiary;

    let line = |text: SharedString, size, height, color| {
        div()
            .truncate()
            .text_size(size)
            .line_height(px(height))
            .text_color(color)
            .child(text)
    };

    div()
        .flex_shrink_0()
        .px(px(10.))
        .pt(px(6.))
        .pb(px(10.))
        .child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(px(10.))
                .rounded(radius::ITEM)
                .bg(colors.fill)
                .p(px(8.))
                .pr(px(6.))
                .child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .child(
                            UserAvatar::new()
                                .name(name.clone())
                                .url(avatar)
                                .size(px(32.)),
                        )
                        .children(signed_in.then(|| {
                            div()
                                .absolute()
                                .right(px(-1.))
                                .bottom(px(-1.))
                                .size(px(9.))
                                .rounded(radius::FULL)
                                .bg(rgb(0x10b981))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            line(name, theme::text::BODY, 16., colors.text_primary)
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(line(handle, theme::text::CAPTION, 15., tertiary)),
                )
                .children(signed_in.then(|| {
                    div()
                        .id("settings-sign-out")
                        .group("settings-sign-out")
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .size(px(30.))
                        .rounded(radius::CONTROL)
                        .cursor_pointer()
                        .hover(move |style| style.bg(red.opacity(0.1)))
                        .tip(t("settings.profile.sign_out"))
                        .child(
                            svg()
                                .path("icons/mingcute/exit-line.svg")
                                .size(px(16.))
                                .text_color(tertiary)
                                .group_hover("settings-sign-out", move |style| {
                                    style.text_color(red)
                                }),
                        )
                        .on_click(|_, _, cx| {
                            crate::state::Modals::global(cx)
                                .update(cx, |modals, cx| modals.close_settings(cx));
                            YoutubeAuth::global(cx).update(cx, |auth, cx| auth.sign_out(cx));
                        })
                })),
        )
}
