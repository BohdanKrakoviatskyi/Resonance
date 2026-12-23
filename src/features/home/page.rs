//! Port of `HomePage.tsx`: the wave, the mixes and the shelves.

use std::{collections::HashSet, sync::Arc};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px,
};

use super::{
    daily_mixes::{self, DailyMix},
    daily_mixes_section::Mix,
    feed::{self, Card, Feed},
    home_page_skeleton::{home_page_skeleton, mixes_skeleton},
    my_wave_hero::MyWaveHero,
    popular_tracks_section::Item,
    taste::Taste,
    wave_backdrop::wave_backdrop,
};
use crate::{
    features::player::song_menu_items,
    i18n::t,
    innertube, runtime,
    state::{
        AccountLikes, Connectivity, History, Library, Modals, MusicService, SavedKind, Services, YoutubeLibrary, modal_store::LibraryItemDetail,
        share_store,
    },
    theme::{self, ActiveTheme as _},
    ui::{Button, DropdownMenu, MenuItem, OverlayScrollbar},
};

const RECENT_LIMIT: usize = 20;

/// What a context menu was opened on.
#[derive(Clone)]
pub enum MenuTarget {
    Item(Item),
    Mix(Mix),
}

impl From<Item> for MenuTarget {
    fn from(item: Item) -> Self {
        Self::Item(item)
    }
}

pub struct HomePage {
    service: MusicService,
    feed: Option<Arc<Feed>>,
    feed_loading: bool,
    mixes: Vec<DailyMix>,
    mixes_loading: bool,
    hero: Entity<MyWaveHero>,
    menu: Option<(MenuTarget, Point<Pixels>)>,
    scroll: ScrollHandle,
    online: bool,
    pub(super) hovered_mix: Option<usize>,
    pub(super) pending_play: Option<Task<()>>,
    pub(super) playlist_task: Option<Task<()>>,
    feed_task: Option<Task<()>>,
    mix_task: Option<Task<()>>,
    _subscriptions: [Subscription; 6],
}

impl HomePage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let history = History::global(cx);
        let library = Library::global(cx);
        let connectivity = Connectivity::global(cx);
        let online = connectivity.read(cx).is_online();
        let services = Services::global(cx);
        let mut this = Self {
            service: services.read(cx).current(cx),
            feed: None,
            feed_loading: false,
            mixes: Vec::new(),
            mixes_loading: false,
            hero: cx.new(|cx| MyWaveHero::new(window, cx)),
            menu: None,
            scroll: ScrollHandle::new(),
            online,
            hovered_mix: None,
            pending_play: None,
            playlist_task: None,
            feed_task: None,
            mix_task: None,
            _subscriptions: [
                cx.observe(&services, |this, services, cx| {
                    let service = services.read(cx).current(cx);
                    if service != this.service {
                        this.service = service;
                        this.scroll.set_offset(Point::default());
                        this.load(cx);
                    }
                    cx.notify();
                }),
                // the mixes wait for likes to go by
                cx.observe(&AccountLikes::global(cx), |this, likes, cx| {
                    let ready = match this.service {
                        MusicService::Youtube => !YoutubeLibrary::global(cx).read(cx).is_loading(),
                        MusicService::SoundCloud => !likes.read(cx).of(this.service).is_loading(),
                    };
                    if ready && this.mixes.is_empty() && !this.mixes_loading {
                        this.load_mixes(cx);
                        cx.notify();
                    }
                }),
                cx.observe(&YoutubeLibrary::global(cx), |this, library, cx| {
                    let ready = match this.service {
                        MusicService::Youtube => !library.read(cx).is_loading(),
                        MusicService::SoundCloud => {
                            !AccountLikes::global(cx).read(cx).of(this.service).is_loading()
                        }
                    };
                    if ready && this.mixes.is_empty() && !this.mixes_loading {
                        this.load_mixes(cx);
                        cx.notify();
                    }
                }),
                cx.observe(&history, |_, _, cx| cx.notify()),
                cx.observe(&library, |_, _, cx| cx.notify()),
                cx.observe(&connectivity, |this, connectivity, cx| {
                    let online = connectivity.read(cx).is_online();
                    if online == this.online {
                        return;
                    }
                    this.online = online;
                    // back again: ask for what is missing
                    if online && this.feed.as_ref().is_none_or(|feed| feed.is_empty()) {
                        this.load_feed(cx);
                    }
                    cx.notify();
                }),
            ],
        };
        this.load(cx);
        this
    }

    /// Shows the rows of the service, asking for what is not kept.
    fn load(&mut self, cx: &mut Context<Self>) {
        (self.feed, self.feed_task, self.feed_loading) = (None, None, false);
        (self.mixes, self.mix_task, self.mixes_loading) = (Vec::new(), None, false);
        let service = self.service;
        AccountLikes::global(cx).update(cx, |likes, cx| likes.ensure(service, cx));
        match feed::cached(service) {
            Some((feed, fresh)) => {
                self.feed = Some(feed);
                if !fresh {
                    self.load_feed(cx);
                }
            }
            None => self.load_feed(cx),
        }
        self.load_mixes(cx);
    }

    fn load_feed(&mut self, cx: &mut Context<Self>) {
        self.feed_loading = true;
        let service = self.service;
        self.feed_task = Some(cx.spawn(async move |this, cx| {
            let answer = runtime::io(feed::load(service)).await;
            this.update(cx, |this, cx| {
                this.feed_loading = false;
                match answer.map_err(innertube::Error::from).and_then(|r| r) {
                    Ok((feed, complete)) => {
                        let feed = Arc::new(feed);
                        feed::keep(service, feed.clone(), complete);
                        this.feed = Some(feed);
                    }
                    // what is on screen stays
                    Err(error) => {
                        log::warn!("home: {error}");
                        if matches!(error, innertube::Error::Network(_)) {
                            Connectivity::global(cx)
                                .update(cx, |connectivity, cx| connectivity.record_failure(cx));
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Today's mixes from storage, or built now when there is enough to go by.
    fn load_mixes(&mut self, cx: &mut Context<Self>) {
        if let Some(mixes) = daily_mixes::stored(self.service) {
            self.mixes = mixes;
            return;
        }
        let taste = Taste::read(cx);
        if taste.distinct().len() < daily_mixes::MIN_SEEDS {
            return;
        }
        self.mixes_loading = true;
        let artists = taste.artists();
        let service = self.service;
        self.mix_task = Some(cx.spawn(async move |this, cx| {
            let mixes = runtime::io(daily_mixes::build(service, artists)).await;
            this.update(cx, |this, cx| {
                this.mixes_loading = false;
                this.mixes = mixes.unwrap_or_default();
                cx.notify();
            })
            .ok();
        }));
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        Connectivity::global(cx).update(cx, |connectivity, cx| connectivity.check(cx));
        self.load_feed(cx);
        self.load_mixes(cx);
        cx.notify();
    }

    pub(super) fn open_menu(
        &mut self,
        target: MenuTarget,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some((target, at));
        cx.notify();
    }

    /// The mixes without hidden tracks, or public playlists when there are none of our own.
    fn visible_mixes(&self, cx: &App) -> Vec<Mix> {
        let library = Library::global(cx);
        let library = library.read(cx);
        let own: Vec<Mix> = self
            .mixes
            .iter()
            .filter_map(|mix| {
                let mut mix = mix.clone();
                mix.tracks.retain(|track| !library.is_track_hidden(track));
                (!mix.tracks.is_empty()).then_some(Mix::Daily(mix))
            })
            .collect();
        if !own.is_empty() || self.mixes_loading {
            return own;
        }
        self.feed
            .iter()
            .flat_map(|feed| &feed.playlists)
            .cloned()
            .map(Mix::Playlist)
            .collect()
    }

    /// "Jump back in": the history, each track once.
    fn recent(&self, cx: &App) -> Vec<Item> {
        let library = Library::global(cx);
        let library = library.read(cx);
        let services = Services::global(cx).read(cx);
        let mut seen = HashSet::new();
        History::global(cx)
            .read(cx)
            .items()
            .iter()
            .map(|item| &item.track)
            .filter(|track| track.is_local() || services.shows(&track.id, cx))
            .filter(|track| !library.is_track_hidden(track) && seen.insert(track.id.as_str()))
            .take(RECENT_LIMIT)
            .cloned()
            .map(Item::Track)
            .collect()
    }

    fn collection_menu(card: &Card) -> Vec<MenuItem> {
        let artists = card
            .artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let detail = LibraryItemDetail {
            id: card.id.clone(),
            title: card.title.clone(),
            cover_url: card.cover_url.clone(),
            kind: SavedKind::Album,
            subtitle: Some(artists.clone()),
            total_tracks: None,
        };
        let shared = share_store::SharedItem {
            kind: share_store::ShareKind::Album,
            item_id: card.id.clone(),
            title: card.title.clone(),
            subtitle: Some(artists),
            artwork_url: Some(card.cover_url.clone()),
        };
        vec![
            MenuItem::new("add-to-library", t("common.add_to_library"))
                .icon("icons/lu/lu-folder-plus.svg")
                .icon_size(px(15.))
                .on_click(move |_, cx| {
                    let detail = detail.clone();
                    Modals::global(cx)
                        .update(cx, |modals, cx| modals.open_add_to_library(detail, cx));
                }),
            MenuItem::new("share", t("common.share"))
                .icon("icons/mingcute/share-forward-line.svg")
                .icon_size(px(15.))
                .on_click(move |_, cx| {
                    share_store::open_share(shared.clone(), cx);
                }),
        ]
    }

    fn menu_items(&self, target: &MenuTarget, cx: &mut Context<Self>) -> Vec<MenuItem> {
        match target {
            MenuTarget::Item(Item::Track(track)) => song_menu_items(track, None, cx),
            MenuTarget::Item(Item::Album(album)) => Self::collection_menu(album),
            MenuTarget::Mix(mix) => [
                ("play", "artist.play", "icons/mingcute/play-fill.svg", false),
                (
                    "add-to-queue",
                    "artist.add_to_queue",
                    "icons/mingcute/add-fill.svg",
                    true,
                ),
            ]
            .into_iter()
            .map(|(id, label, icon, queue)| {
                let view = cx.weak_entity();
                let mix = mix.clone();
                MenuItem::new(id, t(label))
                    .icon(icon)
                    .on_click(move |_, cx| {
                        view.update(cx, |this, cx| this.run_mix(mix.clone(), queue, cx))
                            .ok();
                    })
            })
            .collect(),
        }
    }

    /// The error or offline text with its retry, when there is nothing at all to show.
    fn failure(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors();
        let (title, description): (SharedString, SharedString) = if self.online {
            (t("home.load_failed"), t("playlist.load_failed_desc"))
        } else {
            (
                t("offline.issue_offline_title"),
                t("offline.issue_offline_desc"),
            )
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .w_full()
            .h(gpui::relative(0.6))
            .px(px(24.))
            .text_center()
            .child(
                div()
                    .text_size(theme::text::TITLE)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(colors.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .text_size(theme::text::BODY)
                    .text_color(colors.text_secondary)
                    .child(description),
            )
            .child(
                Button::new("home-retry")
                    .secondary()
                    .mt(px(10.))
                    .h(px(36.))
                    .px(px(16.))
                    .rounded(theme::radius::LG)
                    .border_0()
                    .label(t("offline.try_again"))
                    .on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
            )
            .into_any_element()
    }

    fn content(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.feed.is_none() && self.feed_loading {
            return home_page_skeleton(cx).into_any_element();
        }
        let mixes = self.visible_mixes(cx);
        let recent = self.recent(cx);
        let feed = self.feed.clone().unwrap_or_default();
        if !self.mixes_loading && mixes.is_empty() && recent.is_empty() && feed.is_empty() {
            return self.failure(cx);
        }
        let mixes_slot = self.mixes_loading || !mixes.is_empty();
        let albums = feed.albums.iter().cloned().map(Item::Album).collect();
        let popular = feed.tracks.iter().cloned().map(Item::Track).collect();

        let mixes = if self.mixes_loading {
            Some(mixes_skeleton(cx).into_any_element())
        } else {
            self.mixes_section(mixes, cx)
        };
        let albums = self.shelf(
            "home-albums",
            "home.popularAlbums",
            albums,
            if mixes_slot { 22. } else { 14. },
            cx,
        );
        let recent = self.shelf("home-recent", "home.jumpBackIn", recent, 22., cx);
        let title = match Services::global(cx).read(cx).current(cx) {
            MusicService::Youtube => "home.mostListened",
            MusicService::SoundCloud => "home.trendingBadge",
        };
        let popular = self.shelf("home-popular", title, popular, 22., cx);

        div()
            .relative()
            .w_full()
            .child(
                div()
                    .absolute()
                    .top(px(-10.))
                    .left_0()
                    .right_0()
                    .child(wave_backdrop(cx)),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pb(px(16.))
                    .child(self.hero.clone())
                    .children(mixes)
                    .children(albums)
                    .children(recent)
                    .children(popular),
            )
            .into_any_element()
    }
}

impl Render for HomePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content(cx);
        let menu = self.menu.clone().map(|(target, at)| {
            let items = self.menu_items(&target, cx);
            let view = cx.weak_entity();
            DropdownMenu::new("home-menu")
                .items(items)
                .open(true)
                .position(Some(at))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        view.update(cx, |this, cx| {
                            this.menu = None;
                            cx.notify();
                        })
                        .ok();
                    }
                })
        });
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("home-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .pt(px(10.))
                    .child(content),
            )
            .child(OverlayScrollbar::new("home-scrollbar", &self.scroll))
            .children(menu)
    }
}
