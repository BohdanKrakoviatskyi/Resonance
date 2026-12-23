//! `widgets/sidebar`: the logo, the navigation, the library shortcuts and the profile button.

mod library;

use gpui::{
    Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px, svg,
};

use crate::{
    features::connectivity::SidebarStatusBadge,
    i18n::t,
    router::{Route, Router, navigate},
    state::{
        CachedTracks, Connectivity, Library, Modals, Profile, SidebarPrefs, Services, YoutubeAuth,
        YoutubeStatus,
    },
    theme::{self, ActiveTheme as _, layout, radius},
    ui::UserAvatar,
};

/// The column left of the pages.
pub struct Sidebar {
    scroll: ScrollHandle,
    /// The library shortcut whose context menu is open, and where.
    menu: Option<(library::ItemKey, Point<Pixels>)>,
    _subscriptions: Vec<Subscription>,
}

impl Sidebar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        fn watch<T: 'static>(entity: Entity<T>, cx: &mut Context<Sidebar>) -> Subscription {
            cx.observe(&entity, |_, _, cx| cx.notify())
        }
        let subscriptions = vec![
            watch(Modals::global(cx), cx),
            watch(Router::global(cx), cx),
            watch(Library::global(cx), cx),
            watch(SidebarPrefs::global(cx), cx),
            watch(CachedTracks::global(cx), cx),
            watch(Connectivity::global(cx), cx),
            watch(Profile::global(cx), cx),
            watch(YoutubeAuth::global(cx), cx),
            watch(Services::global(cx), cx),
        ];
        Self {
            scroll: ScrollHandle::new(),
            menu: None,
            _subscriptions: subscriptions,
        }
    }
}

/// One source selector: a lamp, the icon and the name. The lamp of the current one is lit.
fn nav_button(
    id: &'static str,
    icon: &'static str,
    label_key: &str,
    active: bool,
    cx: &gpui::App,
) -> gpui::Stateful<gpui::Div> {
    let colors = cx.colors();
    let dark = cx.theme().is_dark;
    let ink = colors.text_primary;
    let rest = if active { ink } else { colors.text_secondary };
    div()
        .id(id)
        .group(id)
        .flex()
        .flex_none()
        .items_center()
        .w_full()
        .h(px(34.))
        .pl(px(9.))
        .pr(px(10.))
        .gap(px(9.))
        .rounded(radius::CONTROL)
        .cursor_pointer()
        .text_size(theme::text::LABEL)
        .line_height(px(18.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rest)
        .map(|button| {
            if active {
                button
                    .bg(theme::key_face(dark))
                    .shadow(theme::key_shadow(dark))
            } else {
                button.hover(|s| s.bg(colors.fill).text_color(ink))
            }
        })
        .child(
            div()
                .flex_none()
                .w(px(3.))
                .h(px(14.))
                .rounded(radius::XS)
                .bg(if active {
                    colors.accent_brand_text
                } else {
                    colors.border_alpha_33
                }),
        )
        .child(
            svg()
                .path(icon)
                .flex_none()
                .size(px(19.))
                .text_color(rest)
                .group_hover(id, move |s| s.text_color(ink)),
        )
        .child(div().min_w_0().truncate().child(t(label_key)))
}

impl Sidebar {
    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modals = Modals::global(cx);
        let (search_open, settings_open) = {
            let modals = modals.read(cx);
            (modals.search_open, modals.settings_open)
        };
        // one key is down at a time: search and settings lie over the page
        let covered = search_open || settings_open;
        let router = Router::global(cx);
        let route = router.read(cx).current();
        let home = *route == Route::Home;
        let library = matches!(
            route,
            Route::Library
                | Route::Playlist { .. }
                | Route::LocalTracks
                | Route::CachedTracks
                | Route::SavedLikes
        );
        let accent = cx.colors().accent_brand_text;
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(2.))
            .pt(px(3.))
            .pb(px(12.))
            .child(
                div()
                    .id("sidebar-logo")
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .h(px(28.))
                    .pl(px(8.))
                    .mb(px(8.))
                    .cursor_pointer()
                    .on_click(|_, _, cx| navigate(Route::Home, cx))
                    .child(
                        svg()
                            .path("images/logo.svg")
                            .flex_none()
                            .w(px(27.))
                            .h(px(21.))
                            .text_color(accent),
                    )
                    .child(
                        div()
                            .font_family(theme::font::DISPLAY)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(23.))
                            .line_height(px(23.))
                            .text_color(cx.colors().text_primary)
                            .child(crate::app::NAME),
                    ),
            )
            .child(
                nav_button(
                    "nav-home",
                    "icons/mingcute/home7-fill.svg",
                    "common.sidebar.home",
                    home && !covered,
                    cx,
                )
                .on_click(|_, _, cx| navigate(Route::Home, cx)),
            )
            .child(
                nav_button(
                    "nav-search",
                    "icons/mingcute/search3-fill.svg",
                    "common.sidebar.search",
                    search_open,
                    cx,
                )
                .on_click(|_, _, cx| {
                    Modals::global(cx).update(cx, |modals, cx| modals.toggle_search(cx));
                }),
            )
            .child(
                nav_button(
                    "nav-library",
                    "icons/mingcute/bookmarks-fill.svg",
                    "common.sidebar.library",
                    library && !covered,
                    cx,
                )
                .on_click(|_, _, cx| navigate(Route::Library, cx)),
            )
            .child(
                nav_button(
                    "nav-settings",
                    "icons/mingcute/settings4-fill.svg",
                    "common.sidebar.settings",
                    settings_open,
                    cx,
                )
                .on_click(|_, _, cx| {
                    Modals::global(cx).update(cx, |modals, cx| modals.toggle_settings(cx));
                }),
            )
    }

    /// The avatar that opens the profile.
    fn profile_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let profile = Profile::global(cx);
        let profile = profile.read(cx);
        let account = match &YoutubeAuth::global(cx).read(cx).status {
            YoutubeStatus::SignedIn(info) => Some(info.clone()),
            _ => None,
        };
        let name = Some(profile.display_name.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| Some(profile.username.clone()).filter(|name| !name.is_empty()))
            .or_else(|| account.as_ref().map(|info| info.name.clone()));
        let url = profile
            .avatar_path
            .as_ref()
            .map(|path| format!("file://{}", path.display()))
            .or_else(|| account.and_then(|info| info.avatar_url.clone()));
        let mut avatar = UserAvatar::new()
            .size(px(32.))
            .radius(radius::CONTROL)
            .borderless()
            .url(url);
        let label = name.clone().unwrap_or_else(|| t("profile.title").to_string());
        if let Some(name) = name {
            avatar = avatar.name(name);
        }
        let (hover, ink) = (cx.colors().fill, cx.colors().text_primary);
        div()
            .id("sidebar-profile")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(10.))
            .h(px(44.))
            .px(px(6.))
            .rounded(radius::CONTROL)
            .font_weight(FontWeight::MEDIUM)
            .text_size(theme::text::BODY)
            .text_color(cx.colors().text_secondary)
            .cursor_pointer()
            .hover(move |s| s.bg(hover).text_color(ink))
            .on_click(|_, _, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.set_profile_open(true, cx));
            })
            .child(
                div()
                    .flex_none()
                    .size(px(32.))
                    .rounded(radius::CONTROL)
                    .bg(cx.colors().bg_elevated)
                    .child(avatar),
            )
            .child(div().min_w_0().truncate().child(label))
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .w(layout::SIDEBAR)
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_h_0()
                    .child(self.nav(cx))
                    .child(self.library(cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .mt_auto()
                    .child(self.profile_button(cx))
                    .child(SidebarStatusBadge::new()),
            )
    }
}
