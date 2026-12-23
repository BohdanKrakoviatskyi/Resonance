//! Port of `CollectionPage.tsx`: an album or a catalog playlist.

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, AppContext as _, Context, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, point,
    prelude::FluentBuilder as _, px, svg,
};

use super::{
    buttons::{glass_action, hero_sized},
    cache,
    skeleton::CollectionPageSkeleton,
    track_tools::{SortOption, matches, search_empty, search_field, sort_options, sorted_order},
};
use crate::{
    features::{artist::ArtistAvatar, home::daily_mix, player::{PlaylistRef, SongCard}},
    i18n::t,
    innertube::{self, catalog},
    models::{CollectionDetails, Track, TrackArtist},
    player::Player,
    router::{self, CollectionKind, Preview, Route, Router},
    runtime,
    soundcloud::account::is_soundcloud_id,
    state::{
        Library, Modal, Modals, SavedKind, YoutubeLibrary,
        library::is_personal_youtube_system_playlist,
        modal_store::{AlbumDetail, LibraryItemDetail, RemoveLibraryDetail},
        share_store::{ShareKind, SharedItem, open_share},
    },
    theme::{ActiveTheme as _, radius, text},
    ui::{
        Button, CoverBanner, CoverImage, DropdownMenu, HeroMeta, HeroSubtitle, ListPanel,
        MenuAlign, MenuItem, OverlayScrollbar, PlayIcon, TextInput, TextInputEvent, ToastOptions,
        ToastVariant, banner_title, hero_subtitle_line, show_toast,
    },
    util::format,
};

/// Rows drawn beyond the visible ones.
const OVERSCAN: f32 = 400.;
/// The next page is asked for when this many rows are left below.
const PAGE_AHEAD: usize = 20;
const ROW: f32 = 64.;
/// A row without the artists line.
const SHORT_ROW: f32 = 56.;

pub struct CollectionPage {
    kind: CollectionKind,
    id: SharedString,
    preview: Preview,
    data: Option<Arc<CollectionDetails>>,
    /// The first page and every page after it.
    tracks: Vec<Track>,
    continuation: Option<String>,
    error: Option<innertube::Error>,
    load: Option<Task<()>>,
    more: Option<Task<()>>,
    more_failed: bool,
    scroll: ScrollHandle,
    banner_height: Rc<Cell<f32>>,
    input: Entity<TextInput>,
    query: String,
    sort: SortOption,
    /// Indices into `tracks` as listed.
    visible: Vec<usize>,
    /// Top of every listed row, and the end of the last one.
    tops: Vec<f32>,
    /// The credit most tracks of an album share: their rows leave it out.
    album_artists: Option<String>,
    added: Option<Task<()>>,
    /// The data arrived after the skeleton: fade it in.
    faded: bool,
    _subscriptions: [Subscription; 4],
}

impl CollectionPage {
    pub fn new(
        kind: CollectionKind,
        id: SharedString,
        preview: Preview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextInput::new(cx).bare().placeholder(t(match kind {
                CollectionKind::Album => "track_search.placeholder_album",
                CollectionKind::Playlist => "track_search.placeholder_playlist",
            }))
        });
        let page = cx.weak_entity();
        let subscriptions = [
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&YoutubeLibrary::global(cx), |this: &mut Self, _, cx| {
                this.apply_youtube_library(cx);
            }),
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    TextInputEvent::Change(query) => {
                        this.query = query.trim().to_owned();
                        this.arrange();
                        this.to_top();
                        cx.notify();
                    }
                    TextInputEvent::Submit => this.play_first_match(cx),
                    TextInputEvent::Escape => {
                        if input.read(cx).text().is_empty() {
                            window.blur(cx);
                        } else {
                            input.update(cx, |input, cx| input.set_text("", cx));
                            this.query.clear();
                            this.arrange();
                            cx.notify();
                        }
                    }
                    TextInputEvent::Focus | TextInputEvent::Blur => cx.notify(),
                },
            ),
            // ctrl/cmd+f, like find in page
            cx.intercept_keystrokes(move |event, window, cx| {
                let key = &event.keystroke;
                if key.key != "f"
                    || !(key.modifiers.control || key.modifiers.platform)
                    || key.modifiers.alt
                    || key.modifiers.shift
                    || Modals::global(cx).read(cx).open.is_some()
                {
                    return;
                }
                let Some(page) = page.upgrade() else {
                    return;
                };
                let input = page.read(cx).input.clone();
                cx.stop_propagation();
                let focus = input.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
                input.update(cx, |input, cx| input.select_everything(cx));
            }),
        ];
        // a playlist of this library has its own page
        if kind == CollectionKind::Playlist && Library::global(cx).read(cx).playlist(&id).is_some()
        {
            let id = id.clone();
            cx.defer(move |cx| {
                Router::global(cx)
                    .update(cx, |router, cx| router.replace(Route::Playlist { id }, cx));
            });
        }
        let mut page = Self {
            kind,
            id,
            preview,
            data: None,
            tracks: Vec::new(),
            continuation: None,
            error: None,
            load: None,
            more: None,
            more_failed: false,
            scroll: ScrollHandle::new(),
            banner_height: Rc::new(Cell::new(228.)),
            input,
            query: String::new(),
            sort: SortOption::Default,
            visible: Vec::new(),
            tops: vec![0.],
            album_artists: None,
            added: None,
            faded: false,
            _subscriptions: subscriptions,
        };
        page.reload(cx);
        page
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        if self.kind == CollectionKind::Playlist && self.is_youtube_account_playlist(cx) {
            self.reload_youtube_playlist(cx);
            return;
        }
        // a local mix: nothing to ask for
        if self.kind == CollectionKind::Playlist && self.id.starts_with("daily-mix-") {
            match local_mix(&self.id) {
                Some(data) => self.show(Arc::new(data)),
                None => self.error = Some(innertube::Error::NotFound),
            }
            cx.notify();
            return;
        }
        if let Some(data) = cache::cached(self.kind, &self.id) {
            self.show(data);
        }
        let shown = self.data.is_some();
        let request = runtime::io(cache::fetch(self.kind, self.id.to_string()));
        self.load = Some(cx.spawn(async move |this, cx| {
            let answer = match request.await {
                Ok(answer) => answer,
                Err(stopped) => Err(innertube::Error::Network(stopped.to_string())),
            };
            this.update(cx, |page, cx| {
                match answer {
                    Ok(data) => {
                        if page
                            .data
                            .as_ref()
                            .is_none_or(|old| !Arc::ptr_eq(old, &data))
                        {
                            page.faded = !shown;
                            page.show(data);
                        }
                    }
                    Err(error) => {
                        log::warn!("collection {}: {error}", page.id);
                        if page.data.is_none() {
                            page.error = Some(error);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn is_youtube_account_playlist(&self, cx: &gpui::App) -> bool {
        self.kind == CollectionKind::Playlist
            && YoutubeLibrary::global(cx).read(cx).is_account_playlist(&self.id)
    }

    fn details_from_library(&self, cx: &gpui::App) -> CollectionDetails {
        let library = YoutubeLibrary::global(cx);
        let library = library.read(cx);
        let playlist = library.playlist(&self.id);
        let tracks = library
            .tracks_for(&self.id)
            .map(<[Track]>::to_vec)
            .unwrap_or_default();
        CollectionDetails {
            id: self.id.to_string(),
            title: playlist
                .map(|playlist| playlist.title.clone())
                .unwrap_or_default(),
            artists: playlist
                .map(|playlist| playlist.artists.clone())
                .unwrap_or_default(),
            author: playlist.and_then(|playlist| {
                playlist
                    .artists
                    .first()
                    .map(|artist| artist.name.clone())
            }),
            cover: playlist.and_then(|playlist| playlist.cover.clone()),
            track_count: Some(tracks.len() as u32),
            tracks,
            ..Default::default()
        }
    }

    fn apply_youtube_library(&mut self, cx: &mut Context<Self>) {
        if self.kind != CollectionKind::Playlist {
            return;
        }
        let library = YoutubeLibrary::global(cx);
        let (is_account, tracks, error, loading) = {
            let lib = library.read(cx);
            (
                lib.is_account_playlist(&self.id),
                lib.tracks_for(&self.id).map(<[Track]>::to_vec),
                lib.playlist_error(&self.id).cloned(),
                lib.is_playlist_loading(&self.id),
            )
        };
        if !is_account {
            return;
        }
        self.load = None;
        if let Some(tracks) = tracks {
            let mut details = self.details_from_library(cx);
            details.tracks = tracks;
            self.show(Arc::new(details));
            self.error = None;
        } else if let Some(error) = error {
            if self.data.is_none() {
                self.error = Some(error);
            }
        } else if !loading {
            library.update(cx, |library, cx| {
                library.ensure_playlist_tracks(&self.id, false, cx);
            });
        }
        cx.notify();
    }

    fn reload_youtube_playlist(&mut self, cx: &mut Context<Self>) {
        self.load = None;
        let library = YoutubeLibrary::global(cx);
        let (tracks, error, loading) = {
            let lib = library.read(cx);
            (
                lib.tracks_for(&self.id).map(<[Track]>::to_vec),
                lib.playlist_error(&self.id).cloned(),
                lib.is_playlist_loading(&self.id),
            )
        };
        let has_tracks = tracks.is_some();
        let retry = error.is_some();
        if let Some(tracks) = tracks {
            let mut details = self.details_from_library(cx);
            details.tracks = tracks;
            self.show(Arc::new(details));
        } else if let Some(error) = error {
            if self.data.is_none() {
                self.error = Some(error);
            }
        }
        if !loading {
            library.update(cx, |library, cx| {
                library.ensure_playlist_tracks(&self.id, has_tracks || retry, cx);
            });
        }
        cx.notify();
    }

    fn show(&mut self, data: Arc<CollectionDetails>) {
        self.tracks = data.tracks.clone();
        self.continuation = data.continuation.clone();
        self.more = None;
        self.more_failed = false;
        self.album_artists = (self.kind == CollectionKind::Album)
            .then(|| most_common_credit(&data.tracks))
            .flatten();
        self.data = Some(data);
        self.arrange();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.continuation.clone() else {
            return;
        };
        self.more_failed = false;
        let request = runtime::io(async move { catalog::more_tracks(&token).await });
        self.more = Some(cx.spawn(async move |this, cx| {
            let answer = request.await;
            this.update(cx, |page, cx| {
                page.more = None;
                match answer {
                    Ok(Ok((tracks, next))) => {
                        page.tracks.extend(tracks);
                        page.continuation = next;
                        page.arrange();
                    }
                    Ok(Err(error)) => {
                        log::warn!("more tracks: {error}");
                        page.more_failed = true;
                    }
                    Err(_) => page.more_failed = true,
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn row_height(&self, track: &Track) -> f32 {
        let short = self
            .album_artists
            .as_ref()
            .is_some_and(|credit| *credit == track.artists_line());
        if short { SHORT_ROW } else { ROW }
    }

    /// Recomputes which rows are listed and where.
    fn arrange(&mut self) {
        let mut order = sorted_order(&self.tracks, self.sort);
        if !self.query.is_empty() {
            order.retain(|&ix| matches(&self.tracks[ix], &self.query));
        }
        let mut top = 0.;
        let mut tops = vec![0.];
        for &ix in &order {
            top += self.row_height(&self.tracks[ix]);
            tops.push(top);
        }
        self.visible = order;
        self.tops = tops;
    }

    fn to_top(&self) {
        self.scroll
            .set_offset(point(self.scroll.offset().x, px(0.)));
    }

    /// Every loaded track in the chosen order, whatever the search.
    fn sorted(&self) -> Vec<Track> {
        sorted_order(&self.tracks, self.sort)
            .into_iter()
            .map(|ix| self.with_cover(&self.tracks[ix]))
            .collect()
    }

    fn with_cover(&self, track: &Track) -> Track {
        let mut track = track.clone();
        if track.cover.is_none() {
            track.cover = self.data.as_ref().and_then(|data| data.cover.clone());
        }
        track
    }

    fn context(&self) -> SharedString {
        let kind = match self.kind {
            CollectionKind::Album => "album",
            CollectionKind::Playlist => "playlist",
        };
        format!("{kind}:{}", self.id).into()
    }

    fn cover_url(&self) -> Option<SharedString> {
        let url = self.data.as_ref()?.cover.as_ref()?.url.clone();
        (!url.is_empty()).then(|| url.into())
    }

    fn title(&self) -> SharedString {
        self.data
            .as_ref()
            .map(|data| SharedString::from(data.title.clone()))
            .unwrap_or_default()
    }

    /// The artists, or the playlist's author.
    fn credit(&self) -> Option<String> {
        let data = self.data.as_ref()?;
        data.author.clone().or_else(|| {
            (!data.artists.is_empty()).then(|| {
                let names: Vec<&str> = data.artists.iter().map(|a| a.name.as_str()).collect();
                names.join(", ")
            })
        })
    }

    fn play(&self, track: Track, cx: &mut Context<Self>) {
        let (queue, context, cover) = (self.sorted(), self.context(), self.cover_url());
        Player::global(cx).update(cx, |player, cx| {
            player.play_track(track, queue, Some(context), cover, cx)
        });
    }

    fn play_all(&self, cx: &mut Context<Self>) {
        let queue = self.sorted();
        let Some(first) = queue.iter().find(|track| !track.unavailable).cloned() else {
            return;
        };
        let (context, cover) = (self.context(), self.cover_url());
        Player::global(cx).update(cx, |player, cx| {
            player.clear_queue(cx);
            player.play_track(first, queue, Some(context), cover, cx);
        });
    }

    fn shuffle(&self, cx: &mut Context<Self>) {
        let tracks: Vec<Track> = self.tracks.iter().map(|t| self.with_cover(t)).collect();
        let (context, cover) = (self.context(), self.cover_url());
        Player::global(cx).update(cx, |player, cx| {
            player.clear_queue(cx);
            player.play_shuffled(tracks, Some(context), cover, None, cx);
        });
    }

    fn play_first_match(&self, cx: &mut Context<Self>) {
        if self.query.is_empty() {
            return;
        }
        if let Some(&ix) = self.visible.first() {
            let track = self.with_cover(&self.tracks[ix]);
            self.play(track, cx);
        }
    }

    fn add_to_queue(&mut self, cx: &mut Context<Self>) {
        let tracks = self.sorted();
        if tracks.is_empty() {
            return;
        }
        Player::global(cx).update(cx, |player, cx| {
            for track in tracks.into_iter().filter(|track| !track.unavailable) {
                player.add_to_queue(track, cx);
            }
        });
        let title = self.title();
        show_toast(
            cx,
            t("collection.added_to_queue"),
            ToastVariant::Info,
            ToastOptions::default().description(title),
        );
        self.added = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            this.update(cx, |page, cx| {
                page.added = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn menu_items(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let Some(data) = self.data.clone() else {
            return Vec::new();
        };
        let album = self.kind == CollectionKind::Album;
        let saved_kind = if album {
            SavedKind::Album
        } else {
            SavedKind::Playlist
        };
        let saved = Library::global(cx).read(cx).is_saved(saved_kind, &self.id);
        let personal = !album && is_personal_youtube_system_playlist(&self.id);
        let id = self.id.to_string();
        let cover = self.cover_url().map(String::from).unwrap_or_default();
        let credit = self.credit();
        let mut items = Vec::new();

        if saved {
            let detail = RemoveLibraryDetail {
                id: id.clone(),
                title: data.title.clone(),
                cover_url: cover.clone(),
                kind: saved_kind,
                subtitle: None,
                is_owned: Some(false),
            };
            items.push(
                MenuItem::new("library", t("common.remove_from_library"))
                    .icon("icons/mingcute/folder-check-fill.svg")
                    .on_click(move |_, cx| {
                        let detail = detail.clone();
                        Modals::global(cx).update(cx, |modals, cx| {
                            modals.show(Modal::RemoveFromLibrary(detail), cx)
                        });
                    }),
            );
        } else if !personal {
            let detail = LibraryItemDetail {
                id: id.clone(),
                title: data.title.clone(),
                cover_url: cover.clone(),
                kind: saved_kind,
                subtitle: credit.clone(),
                total_tracks: (!album).then_some(self.track_total()),
            };
            items.push(
                MenuItem::new("library", t("common.save_to_library"))
                    .icon("icons/mingcute/new-folder-line.svg")
                    .on_click(move |_, cx| {
                        let detail = detail.clone();
                        Modals::global(cx)
                            .update(cx, |modals, cx| modals.open_add_to_library(detail, cx));
                    }),
            );
        }
        if album && !self.tracks.is_empty() {
            let detail = AlbumDetail {
                id: id.clone(),
                title: data.title.clone(),
                artists: credit.clone().unwrap_or_default(),
                cover_url: cover.clone(),
                tracks: self.tracks.iter().map(|t| self.with_cover(t)).collect(),
            };
            items.push(
                MenuItem::new("add-to-playlist", t("common.add_album_to_playlist"))
                    .icon("icons/mingcute/playlist-line.svg")
                    .on_click(move |_, cx| {
                        let detail = detail.clone();
                        Modals::global(cx).update(cx, |modals, cx| {
                            modals.open_add_album_to_playlist(detail, cx)
                        });
                    }),
            );
        }
        // a share link opens in YouTube Music
        if !personal && !is_soundcloud_id(&self.id) {
            let shared = SharedItem {
                kind: if album {
                    ShareKind::Album
                } else {
                    ShareKind::Playlist
                },
                item_id: id,
                title: data.title.clone(),
                subtitle: credit,
                artwork_url: (!cover.is_empty()).then_some(cover),
            };
            items.push(
                MenuItem::new("share", t("common.share"))
                    .icon("icons/mingcute/share-forward-line.svg")
                    .on_click(move |_, cx| {
                        open_share(shared.clone(), cx);
                    }),
            );
        }
        items
    }

    fn is_daily_mix(&self) -> bool {
        self.kind == CollectionKind::Playlist
            && (self.id.starts_with("daily-mix") || self.id.starts_with("mix-"))
    }

    /// The number of tracks, counting the pages not loaded yet.
    fn track_total(&self) -> u32 {
        let loaded = self.tracks.len() as u32;
        match &self.data {
            Some(data) if self.continuation.is_some() => data.track_count.unwrap_or(0).max(loaded),
            _ => loaded,
        }
    }

    fn byline(&self, data: &CollectionDetails, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let colors = cx.colors().clone();
        if !data.artists.is_empty() {
            let count = data.artists.len();
            let names = data.artists.iter().enumerate().map(|(index, artist)| {
                artist_name(artist, index, colors.text_primary).when(index + 1 < count, |name| {
                    name.child(div().ml(px(2.)).text_color(colors.text_tertiary).child(","))
                })
            });
            let avatar = ArtistAvatar::new(data.artists.clone(), px(20.));
            return Some(
                div()
                    .flex()
                    .items_center()
                    .gap_x(px(4.))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(text::HEADING)
                    .line_height(gpui::relative(1.3))
                    .text_color(colors.text_secondary)
                    .child(div().flex_none().mr(px(4.)).child(avatar))
                    .children(names)
                    .into_any_element(),
            );
        }
        if let Some(author) = &data.author {
            return Some(hero_subtitle_line(author.clone(), cx).into_any_element());
        }
        data.description.as_ref().map(|description| {
            HeroSubtitle::new("collection-description", description.clone()).into_any_element()
        })
    }

    fn banner(&self, data: &CollectionDetails, cx: &mut Context<Self>) -> CoverBanner {
        let colors = cx.colors().clone();
        let total = self.track_total();
        let mut meta = HeroMeta::new()
            .text(data.year.map(|year| year.to_string()).unwrap_or_default())
            .text(format!("{total} {}", t("collection.tracks_count")));
        if self.continuation.is_none() {
            meta = meta.text(total_time(&self.tracks));
        }
        let empty = self.tracks.is_empty();
        let cover = self.cover_url();

        let play = hero_sized(Button::new("collection-play"))
            .px(px(22.))
            .disabled(empty)
            .child(PlayIcon::new().size(px(16.)).color(colors.btn_primary_text))
            .child(t("common.play_all"))
            .on_click(cx.listener(|page, _, _, cx| page.play_all(cx)));
        let shuffle = glass_action("collection-shuffle", "icons/lu/lu-shuffle.svg", 18., cx)
            .disabled(empty)
            .tooltip(t("common.shuffle"))
            .on_click(cx.listener(|page, _, _, cx| page.shuffle(cx)));

        let found = (!self.query.is_empty()).then_some(self.visible.len());
        let search = search_field(&self.input, found, self.tracks.len(), cx);

        let (glass, glass_hover) = crate::ui::hero_glass_colors(cx);
        let (icon, icon_color) = if self.added.is_some() {
            ("icons/mingcute/check-line.svg", colors.accent_brand_text)
        } else {
            ("icons/mingcute/add-line.svg", colors.text_primary)
        };
        let queue = hero_sized(Button::new("collection-queue").secondary())
            .px(px(22.))
            .bg(glass)
            .hover_bg(glass_hover)
            .disabled(empty)
            .child(
                svg()
                    .path(icon)
                    .size(px(16.))
                    .flex_none()
                    .text_color(icon_color),
            )
            .child(t("common.add_to_queue"))
            .on_click(cx.listener(|page, _, _, cx| page.add_to_queue(cx)));

        let current = self.sort;
        let page = cx.weak_entity();
        let sort_items = sort_options(&self.tracks).into_iter().map(|option| {
            let page = page.clone();
            MenuItem::new(option.label_key(), t(option.label_key()))
                .active(option == current)
                .on_click(move |_, cx| {
                    page.update(cx, |page, cx| {
                        page.sort = option;
                        page.arrange();
                        page.to_top();
                        cx.notify();
                    })
                    .ok();
                })
        });
        let sort = DropdownMenu::new("collection-sort")
            .align(MenuAlign::End)
            .items(sort_items)
            .trigger(
                glass_action(
                    "collection-sort-button",
                    "icons/lu/lu-arrow-up-narrow-wide.svg",
                    18.,
                    cx,
                )
                .disabled(self.tracks.len() < 2)
                .tooltip(t("track_sort.label")),
            );

        // a mix of the day cannot be saved or shared
        let menu_items = if self.is_daily_mix() {
            Vec::new()
        } else {
            self.menu_items(cx)
        };
        let more = (!menu_items.is_empty()).then(|| {
            DropdownMenu::new("collection-more")
                .items(menu_items)
                .trigger(
                    glass_action(
                        "collection-more-button",
                        "icons/mingcute/more1-fill.svg",
                        20.,
                        cx,
                    )
                    .tooltip(t("common.more")),
                )
        });

        let title = self.title();
        let mut banner = CoverBanner::new("collection-banner")
            .color_source(cover.clone())
            .title(banner_title(title, cx))
            .meta(meta)
            .action(play)
            .action(shuffle)
            .trailing(search)
            .trailing(queue)
            .trailing(sort);
        if let Some(url) = cover {
            banner = banner.artwork(CoverImage::new(url).display_size(px(140.)).radius(px(6.)));
        }
        if let Some(byline) = self.byline(data, cx) {
            banner = banner.subtitle(byline);
        }
        if let Some(more) = more {
            banner = banner.trailing(more);
        }
        banner
    }

    /// The rows on screen between two spacers.
    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> ListPanel {
        let panel = ListPanel::new().mt(px(0.));
        if !self.query.is_empty() && self.visible.is_empty() {
            return panel.child(search_empty(&self.query, &self.input, window, cx));
        }
        let height = f32::from(window.viewport_size().height);
        let above = -f32::from(self.scroll.offset().y) - self.banner_height.get();
        let start = self
            .tops
            .partition_point(|top| *top < above - OVERSCAN)
            .saturating_sub(1)
            .min(self.visible.len());
        let end = self
            .tops
            .partition_point(|top| *top < above + height + OVERSCAN)
            .min(self.visible.len());
        if end + PAGE_AHEAD >= self.visible.len()
            && self.continuation.is_some()
            && self.more.is_none()
            && !self.more_failed
        {
            self.load_more(cx);
        }

        let album = self.kind == CollectionKind::Album;
        let youtube_playlist = self.is_youtube_account_playlist(cx);
        let playlist_title = self.title();
        let rows: Vec<_> = self.visible[start..end.max(start)]
            .iter()
            .map(|&ix| {
                let track = self.with_cover(&self.tracks[ix]);
                let row_height = self.row_height(&track);
                let mut card = SongCard::new(
                    SharedString::from(format!("collection-track-{ix}-{}", track.id)),
                    track.clone(),
                );
                if youtube_playlist {
                    card = card.playlist(PlaylistRef {
                        id: self.id.clone(),
                        item_id: track.playlist_item_id.clone().map(Into::into),
                        title: playlist_title.clone(),
                    });
                }
                if album {
                    card = card.track_number(ix as u32 + 1);
                }
                if track.duration_ms > 0 {
                    card = card.duration(format::duration(track.duration_ms));
                }
                if !self.query.is_empty() {
                    card = card.highlight(self.query.clone());
                }
                if row_height == SHORT_ROW {
                    card = card.hide_artists();
                }
                let page = cx.weak_entity();
                let card = card.on_play(move |_, cx| {
                    let track = track.clone();
                    page.update(cx, |page, cx| page.play(track, cx)).ok();
                });
                div().h(px(row_height)).flex_none().child(card)
            })
            .collect();

        let below = self.tops.last().copied().unwrap_or(0.) - self.tops[end.max(start)];
        let loading = self.more.is_some();
        let failed = self.more_failed;
        panel.child(
            div()
                .flex()
                .flex_col()
                .child(div().flex_none().h(px(self.tops[start])))
                .children(rows)
                .child(div().flex_none().h(px(below)))
                .when(loading, |list| {
                    list.child(
                        div()
                            .flex()
                            .justify_center()
                            .py(px(16.))
                            .child(crate::ui::Spinner::new()),
                    )
                })
                .when(failed, |list| {
                    list.child(
                        div().flex().justify_center().py(px(12.)).child(
                            Button::new("collection-more-retry")
                                .secondary()
                                .sm()
                                .label(t("connectivity.retry"))
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.load_more(cx);
                                    cx.notify();
                                })),
                        ),
                    )
                }),
        )
    }

    fn failure(&self, error: &innertube::Error, cx: &mut Context<Self>) -> gpui::Div {
        let missing = *error == innertube::Error::NotFound;
        let message = if missing {
            t("collection.not_found")
        } else {
            t(error.message_key())
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .px(px(24.))
            .text_color(cx.colors().text_secondary)
            .child(div().font_weight(FontWeight::NORMAL).child(message))
            .when(!missing, |view| {
                view.child(
                    Button::new("collection-retry")
                        .secondary()
                        .sm()
                        .rounded(radius::CONTROL)
                        .label(t("connectivity.retry"))
                        .on_click(cx.listener(|page, _, _, cx| page.reload(cx))),
                )
            })
    }
}

impl Render for CollectionPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(data) = self.data.clone() else {
            return match self.error.clone() {
                Some(error) => self.failure(&error, cx).into_any_element(),
                None => {
                    CollectionPageSkeleton::new(self.kind, self.preview.clone()).into_any_element()
                }
            };
        };
        let banner = self.banner(&data, cx);
        let list = self.list(window, cx);
        let measured = self.banner_height.clone();
        let content = div()
            .size_full()
            .relative()
            .child(
                div()
                    .id("collection-scroll")
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .flex_none()
                            .on_children_prepainted(move |bounds, _, _| {
                                if let Some(banner) = bounds.first() {
                                    measured.set(f32::from(banner.size.height));
                                }
                            })
                            .child(div().child(banner)),
                    )
                    .child(list),
            )
            .child(OverlayScrollbar::new("collection-scrollbar", &self.scroll));
        if self.faded {
            content
                .with_animation(
                    "collection-fade",
                    Animation::new(Duration::from_millis(200)).with_easing(gpui::ease_out_quint()),
                    |content, delta| content.opacity(delta),
                )
                .into_any_element()
        } else {
            content.into_any_element()
        }
    }
}

/// A mix of the day as a collection: its artists are the author, its first picture the cover.
fn local_mix(id: &str) -> Option<CollectionDetails> {
    let mix = daily_mix(id)?;
    Some(CollectionDetails {
        cover: mix.tracks.iter().find_map(|track| track.cover.clone()),
        author: (!mix.artists.is_empty()).then(|| mix.artists.join(", ")),
        id: mix.id,
        title: mix.title,
        tracks: mix.tracks,
        ..CollectionDetails::default()
    })
}

/// One artist of the byline; a link when YouTube names a page.
fn artist_name(artist: &TrackArtist, index: usize, hover: gpui::Hsla) -> gpui::Div {
    let name = SharedString::from(artist.name.clone());
    let link = match artist.id.clone() {
        Some(id) => div()
            .id(("byline-artist", index))
            .cursor_pointer()
            .hover(move |style| style.text_color(hover))
            .child(name)
            .on_click(move |_, _, cx| {
                router::navigate(
                    Route::Artist {
                        id: id.clone().into(),
                    },
                    cx,
                )
            })
            .into_any_element(),
        None => div().child(name).into_any_element(),
    };
    div().flex().items_center().child(link)
}

fn most_common_credit(tracks: &[Track]) -> Option<String> {
    let lines: Vec<String> = tracks.iter().map(Track::artists_line).collect();
    let mut best: Option<(&String, usize)> = None;
    for line in &lines {
        let count = lines.iter().filter(|other| *other == line).count();
        if best.is_none_or(|(_, most)| count > most) {
            best = Some((line, count));
        }
    }
    best.map(|(line, _)| line.clone())
}

/// "1 hr 12 min" above an hour, else "41 min 5 sec".
fn total_time(tracks: &[Track]) -> String {
    let ms: u64 = tracks.iter().map(|track| track.duration_ms).sum();
    let minutes = ms / 60_000;
    if minutes > 60 {
        format!(
            "{} {} {} {}",
            minutes / 60,
            t("collection.hr"),
            minutes % 60,
            t("collection.min")
        )
    } else {
        format!(
            "{minutes} {} {} {}",
            t("collection.min"),
            ms % 60_000 / 1000,
            t("collection.sec")
        )
    }
}

#[cfg(test)]
mod snapshots;
