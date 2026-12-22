//! `app/routes.tsx` and `KeepAlivePage.tsx`: the page of the current route. Home and library
//! stay alive (and keep their scroll); every other page is built anew when its route changes.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyView, AppContext as _, Context, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, px,
};

use crate::{
    features::{
        artist::ArtistPage,
        auth::LoginPage,
        collection::CollectionPage,
        home::HomePage,
        library::{
            LibraryPage, PlaylistPage, cached::CachedTracksPage, local::LocalTracksPage,
            saved::SavedLikesPage,
        },
    },
    router::{Route, Router},
    util::ease,
};

const ENTER: Duration = Duration::from_millis(200);

/// Whether two routes are the same page (the preview is only a placeholder).
fn same_page(a: &Route, b: &Route) -> bool {
    match (a, b) {
        (Route::Collection { kind: a, id: x, .. }, Route::Collection { kind: b, id: y, .. }) => {
            a == b && x == y
        }
        _ => a == b,
    }
}

/// The page entity of the current route.
pub struct Outlet {
    route: Route,
    page: AnyView,
    home: Option<AnyView>,
    library: Option<AnyView>,
    /// Counts page changes; each one replays the enter animation.
    visit: usize,
    _router: Subscription,
}

impl Outlet {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let router = Router::global(cx);
        let router_changes =
            cx.observe_in(&router, window, |this: &mut Self, router, window, cx| {
                let route = router.read(cx).current().clone();
                this.show(route, window, cx);
            });
        let route = router.read(cx).current().clone();
        let (mut home, mut library) = (None, None);
        let page = build(&route, &mut home, &mut library, window, cx);
        Self {
            route,
            page,
            home,
            library,
            visit: 0,
            _router: router_changes,
        }
    }

    fn show(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        if same_page(&self.route, &route) {
            return;
        }
        self.page = build(&route, &mut self.home, &mut self.library, window, cx);
        self.route = route;
        self.visit += 1;
        cx.notify();
    }
}

fn build(
    route: &Route,
    home: &mut Option<AnyView>,
    library: &mut Option<AnyView>,
    window: &mut Window,
    cx: &mut Context<Outlet>,
) -> AnyView {
    match route.clone() {
        Route::Home => home
            .get_or_insert_with(|| cx.new(|cx| HomePage::new(window, cx)).into())
            .clone(),
        Route::Library => library
            .get_or_insert_with(|| cx.new(|cx| LibraryPage::new(window, cx)).into())
            .clone(),
        Route::Playlist { id } => cx.new(|cx| PlaylistPage::new(id, window, cx)).into(),
        Route::LocalTracks => cx.new(|cx| LocalTracksPage::new(window, cx)).into(),
        Route::CachedTracks => cx.new(|cx| CachedTracksPage::new(window, cx)).into(),
        Route::SavedLikes => cx.new(|cx| SavedLikesPage::new(window, cx)).into(),
        Route::Artist { id } => cx.new(|cx| ArtistPage::new(id, window, cx)).into(),
        Route::Collection { kind, id, preview } => cx
            .new(|cx| CollectionPage::new(kind, id, preview, window, cx))
            .into(),
        Route::Login => cx.new(|cx| LoginPage::new(window, cx)).into(),
    }
}

impl Render for Outlet {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let id: SharedString = format!("page-enter-{}", self.visit).into();
        div().size_full().child(
            div()
                .relative()
                .size_full()
                .child(self.page.clone())
                .with_animation(
                    id,
                    Animation::new(ENTER).with_easing(ease::out_quint_ui()),
                    |page, t| page.opacity(t).top(px(6. * (1. - t))),
                ),
        )
    }
}
