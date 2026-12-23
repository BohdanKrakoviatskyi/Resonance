//! `widgets/sidebar`: the logo, the navigation, the library shortcuts and the profile button.

mod library;

use gpui::{
    Context, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px, svg,
};

use crate::{
    features::connectivity::SidebarStatusBadge,
    i18n::t,
    router::{Route, Router, navigate},
    state::{
        CachedTracks, Connectivity, Library, Modals, Profile, SidebarPrefs, Services, YoutubeAuth,
        YoutubeLibrary, YoutubeStatus,
    },
    theme::{self, ActiveTheme as _, radius},
    ui::{TOOLTIP_DELAY, UserAvatar, tooltip_box},
};

/// The 56px column left of the pages.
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
            watch(YoutubeLibrary::global(cx), cx),
            watch(Services::global(cx), cx),
        ];
        Self {
            scroll: ScrollHandle::new(),
            menu: None,
            _subscriptions: subscriptions,
        }
    }
}

/// One 44x36 navigation button.
fn nav_button(
    id: &'static str,
    icon: &'static str,
    label_key: &str,
    active: bool,
    cx: &gpui::App,
) -> gpui::Stateful<gpui::Div> {
    let ink = cx.colors().text_primary;
    let tint = |alpha: f32| -> Hsla { ink.opacity(alpha) };
    div()
        .id(id)
        .group(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(44.))
        .h(px(36.))
        .rounded(px(9.))
        .cursor_pointer()
        .map(|button| {
            if active {
                button.bg(theme::white(0.10))
            } else {
                button.hover(|s| s.bg(theme::white(0.06)))
            }
        })
        .tooltip(tooltip_box(t(label_key), false))
        .tooltip_show_delay(TOOLTIP_DELAY)
        .child(
            svg()
                .path(icon)
                .size(px(26.))
                .text_color(tint(if active { 1. } else { 0.65 }))
                .when(!active, |glyph| {
                    glyph.group_hover(id, move |s| s.text_color(tint(0.95)))
                }),
        )
}

impl Sidebar {
    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modals = Modals::global(cx);
        let (search_open, settings_open) = {
            let modals = modals.read(cx);
            (modals.search_open, modals.settings_open)
        };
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
            .items_center()
            .gap(px(8.))
            .pt(px(11.))
            .pb(px(14.))
            .child(
                div()
                    .id("sidebar-logo")
                    .mb(px(9.))
                    .cursor_pointer()
                    .on_click(|_, _, cx| navigate(Route::Home, cx))
                    .child(
                        svg()
                            .path("images/logo.svg")
                            .w(px(33.4))
                            .h(px(26.))
                            .text_color(accent),
                    ),
            )
            .child(
                nav_button(
                    "nav-home",
                    "icons/mingcute/home7-fill.svg",
                    "common.sidebar.home",
                    home,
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
                    library,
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
            .size(px(40.))
            .radius(radius::CONTROL)
            .borderless()
            .url(url);
        if let Some(name) = name {
            avatar = avatar.name(name);
        }
        div()
            .id("sidebar-profile")
            .flex_none()
            .size(px(40.))
            .rounded(radius::CONTROL)
            .bg(cx.colors().bg_elevated)
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .tooltip(tooltip_box(t("profile.title"), false))
            .tooltip_show_delay(TOOLTIP_DELAY)
            .on_click(|_, _, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.set_profile_open(true, cx));
            })
            .child(avatar)
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .w(px(56.))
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
                    .flex_col()
                    .items_center()
                    .mt_auto()
                    .pb(px(6.))
                    .child(SidebarStatusBadge::new())
                    .child(self.profile_button(cx)),
            )
    }
}
