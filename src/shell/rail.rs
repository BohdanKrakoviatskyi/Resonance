//! The rail along the right edge: the library's shortcuts as small covers, and the profile. The
//! original has them in its sidebar (`widgets/sidebar`).

mod library;

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};

use crate::{
    features::connectivity::SidebarStatusBadge,
    i18n::t,
    router::Router,
    state::{
        CachedTracks, Connectivity, Library, Modals, Profile, Services, SidebarPrefs, YoutubeAuth,
        YoutubeStatus,
    },
    theme::{ActiveTheme as _, layout, radius},
    ui::{TooltipExt as _, UserAvatar},
};

/// The column right of the pages.
pub struct Rail {
    scroll: ScrollHandle,
    /// The library shortcut whose context menu is open, and where.
    menu: Option<(library::ItemKey, Point<Pixels>)>,
    _subscriptions: Vec<Subscription>,
}

impl Rail {
    pub fn new(cx: &mut Context<Self>) -> Self {
        fn watch<T: 'static>(entity: Entity<T>, cx: &mut Context<Rail>) -> Subscription {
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
            watch(crate::state::YoutubeLibrary::global(cx), cx),
            watch(Services::global(cx), cx),
        ];
        Self {
            scroll: ScrollHandle::new(),
            menu: None,
            _subscriptions: subscriptions,
        }
    }
}

impl Rail {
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
            .size(px(library::COVER))
            .radius(radius::FULL)
            .borderless()
            .url(url);
        let label = name
            .clone()
            .unwrap_or_else(|| t("profile.title").to_string());
        if let Some(name) = name {
            avatar = avatar.name(name);
        }
        div()
            .id("rail-profile")
            .flex_none()
            .size(px(library::COVER))
            .rounded(radius::FULL)
            .bg(cx.colors().bg_elevated)
            .cursor_pointer()
            .hover(|s| s.opacity(0.8))
            .tip(label)
            .on_click(|_, _, cx| {
                Modals::global(cx).update(cx, |modals, cx| modals.set_profile_open(true, cx));
            })
            .child(avatar)
    }
}

impl Render for Rail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .w(layout::RAIL)
            .h_full()
            .pb(px(16.))
            .child(self.library(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .mt_auto()
                    .pt(px(12.))
                    .child(SidebarStatusBadge::new())
                    .child(self.profile_button(cx)),
            )
    }
}
