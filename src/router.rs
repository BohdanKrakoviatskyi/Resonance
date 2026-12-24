//! Port of `src/app/routes.tsx` and react-router's history.

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString};

/// What a list already knows about a collection, shown while the page loads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub title: Option<SharedString>,
    pub subtitle: Option<SharedString>,
    pub cover_url: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionKind {
    Album,
    Playlist,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Library,
    /// A user playlist (uuid) or `likes`.
    Playlist { id: SharedString },
    LocalTracks,
    CachedTracks,
    SavedLikes,
    Artist { id: SharedString },
    Collection { kind: CollectionKind, id: SharedString, preview: Preview },
    Login,
}

pub struct Router {
    history: Vec<Route>,
    index: usize,
    release_generation: u64,
}

struct GlobalRouter(Entity<Router>);
impl Global for GlobalRouter {}

impl Router {
    pub fn init(cx: &mut App) {
        let router = cx.new(|_| Self {
            history: vec![Route::Home],
            index: 0,
            release_generation: 0,
        });
        cx.set_global(GlobalRouter(router));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalRouter>().0.clone()
    }

    pub fn current(&self) -> &Route {
        &self.history[self.index]
    }

    /// Starts a release lookup; older lookups compare their number against this.
    pub fn next_release_generation(&mut self) -> u64 {
        self.release_generation += 1;
        self.release_generation
    }

    pub fn is_latest_release_generation(&self, generation: u64) -> bool {
        self.release_generation == generation
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.history.len()
    }

    pub fn push(&mut self, route: Route, cx: &mut Context<Self>) {
        if *self.current() == route {
            return;
        }
        self.history.truncate(self.index + 1);
        self.history.push(route);
        self.index += 1;
        cx.notify();
    }

    pub fn replace(&mut self, route: Route, cx: &mut Context<Self>) {
        self.history[self.index] = route;
        cx.notify();
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.can_go_back() {
            self.index -= 1;
            cx.notify();
        }
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) {
        if self.can_go_forward() {
            self.index += 1;
            cx.notify();
        }
    }
}

/// `navigate("/artist?id=…")` from anywhere.
pub fn navigate(route: Route, cx: &mut App) {
    Router::global(cx).update(cx, |router, cx| router.push(route, cx));
}
