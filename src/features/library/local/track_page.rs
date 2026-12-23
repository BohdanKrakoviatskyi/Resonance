//! The layout the three device pages share: hero, search, sort and a virtual track list.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ListAlignment,
    ListOffset, ListState, Render, SharedString, Subscription, Window, div, list, prelude::*, px,
    svg,
};

use super::{
    search::{self, SortOption},
    text::counted,
};
use crate::{
    features::player::SongCard,
    i18n::{t, t_with},
    models::Track,
    player::Player,
    state::{Modals, PageBackdrop, page_backdrop::BackdropOptions},
    theme::{ActiveTheme as _, radius, text},
    ui::{
        Button, DropdownMenu, EntityHero, HeroMeta, HeroSubtitle, IconButton, LibraryCover,
        LibraryCoverKind, MenuAlign, MenuItem, PlayIcon, TextInput, TextInputEvent, hero_button,
        hero_glass, hero_glass_colors, hero_title,
    },
    util::format,
};

const ROW_HEIGHT: f32 = 64.;

/// What makes one device page differ from the others.
pub(crate) trait PageKind: Sized + 'static {
    const TITLE: &'static str;
    const SUBTITLE: &'static str;
    const COVER: LibraryCoverKind;

    /// Subscribes to the store and returns the page's own state.
    fn create(window: &mut Window, cx: &mut Context<TrackPage<Self>>) -> (Self, Vec<Subscription>);

    fn tracks(cx: &App) -> Vec<Track>;

    /// The fact after the song count, shown when there are songs.
    fn extra_meta(tracks: &[Track], cx: &App) -> Option<String> {
        let _ = (tracks, cx);
        None
    }

    /// The hero buttons after search and sort.
    fn trailing(page: &TrackPage<Self>, cx: &mut Context<TrackPage<Self>>) -> Vec<AnyElement> {
        let _ = (page, cx);
        Vec::new()
    }

    /// What the list panel shows without songs.
    fn empty(window: &mut Window, cx: &mut Context<TrackPage<Self>>) -> AnyElement;

    fn row(card: SongCard, track_id: &str) -> SongCard {
        let _ = track_id;
        card
    }

    /// Dialogs and drop zones over the page.
    fn overlays(page: &TrackPage<Self>, cx: &mut Context<TrackPage<Self>>) -> Vec<AnyElement> {
        let _ = (page, cx);
        Vec::new()
    }
}

/// A page of the tracks kept on this device.
pub struct TrackPage<K> {
    pub(crate) kind: K,
    search: Entity<TextInput>,
    sort: SortOption,
    /// All tracks in the chosen order.
    queue: Rc<Vec<Track>>,
    /// Indices into `queue` that pass the search.
    shown: Vec<usize>,
    list: ListState,
    _subscriptions: Vec<Subscription>,
}

impl<K: PageKind> TrackPage<K> {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("track_search.placeholder_playlist"))
                .bare()
                .text_size(text::LABEL)
        });
        let (kind, mut subscriptions) = K::create(window, cx);
        subscriptions.push(cx.subscribe_in(&search, window, Self::on_search));
        // Cmd/Ctrl+F focuses the search, like find-in-page everywhere else
        subscriptions.push(cx.observe_keystrokes(|this, event, window, cx| {
            let key = &event.keystroke;
            let modifiers = key.modifiers;
            if key.key != "f" || !modifiers.secondary(cx) || modifiers.alt || modifiers.shift {
                return;
            }
            let modals = Modals::global(cx).read(cx);
            if modals.open.is_some() || modals.search_open || modals.settings_open {
                return;
            }
            this.list.scroll_to(ListOffset::default());
            this.search.update(cx, |search, cx| {
                search.focus(window, cx);
                search.select_everything(cx);
            });
            cx.notify();
        }));
        let mut page = Self {
            kind,
            search,
            sort: SortOption::Default,
            queue: Rc::default(),
            shown: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            _subscriptions: subscriptions,
        };
        page.recompute(true, cx);
        page
    }

    /// Re-reads the store, keeping the scroll position unless `to_top`.
    pub(crate) fn recompute(&mut self, to_top: bool, cx: &mut Context<Self>) {
        let mut tracks = K::tracks(cx);
        if !SortOption::available(&tracks).contains(&self.sort) {
            self.sort = SortOption::Default;
        }
        search::sort(&mut tracks, self.sort);
        let query = self.query(cx);
        self.shown = search::matches(&tracks, &query);
        self.queue = Rc::new(tracks);
        let count = 1 + self.shown.len().max(1);
        if to_top {
            self.list.reset(count);
        } else if count != self.list.item_count() {
            let top = self.list.logical_scroll_top();
            self.list.reset(count);
            self.list.scroll_to(top);
        } else {
            self.list.remeasure();
        }
        cx.notify();
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).text().trim().to_owned()
    }

    fn on_search(
        &mut self,
        input: &Entity<TextInput>,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextInputEvent::Change(_) => self.recompute(true, cx),
            TextInputEvent::Submit => {
                let query = self.query(cx);
                if let Some(track) = self.shown.first().and_then(|ix| self.queue.get(*ix))
                    && !query.is_empty()
                {
                    play(track.clone(), &self.queue, K::TITLE, cx);
                }
            }
            TextInputEvent::Escape => {
                if input.read(cx).text().is_empty() {
                    window.blur(cx);
                } else {
                    self.clear_search(cx);
                }
            }
            _ => {}
        }
    }

    fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_text("", cx));
        self.recompute(true, cx);
    }

    fn set_sort(&mut self, sort: SortOption, cx: &mut Context<Self>) {
        self.sort = sort;
        self.recompute(true, cx);
    }

    fn play_all(&mut self, cx: &mut Context<Self>) {
        let queue = self.queue.to_vec();
        if queue.is_empty() {
            return;
        }
        let context = Some(t(K::TITLE));
        Player::global(cx).update(cx, |player, cx| {
            player.clear_queue(cx);
            player.play_queue(queue, 0, context, None, cx);
        });
    }

    fn shuffle(&mut self, cx: &mut Context<Self>) {
        let queue = self.queue.to_vec();
        if queue.is_empty() {
            return;
        }
        let context = Some(t(K::TITLE));
        Player::global(cx).update(cx, |player, cx| {
            player.clear_queue(cx);
            player.play_shuffled(queue, context, None, None, cx);
        });
    }

    fn search_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let has_query = !self.query(cx).is_empty();
        div()
            .flex()
            .items_center()
            .h(px(32.))
            .w(px(220.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(crate::theme::radius::CONTROL)
            .bg(hero_glass(cx))
            .child(icon(
                "icons/mingcute/search2-line.svg",
                16.,
                colors.text_secondary,
            ))
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .when(has_query, |field| {
                field
                    .child(
                        div()
                            .flex_none()
                            .text_size(text::CAPTION)
                            .text_color(colors.text_tertiary)
                            .child(t_with(
                                "track_search.count",
                                &[
                                    ("count", &self.shown.len().to_string()),
                                    ("total", &self.queue.len().to_string()),
                                ],
                            )),
                    )
                    .child(
                        IconButton::new("search-clear", "icons/mingcute/close-circle-fill.svg")
                            .box_size(px(15.))
                            .icon_size(px(15.))
                            .color(colors.text_tertiary)
                            .hover_color(colors.text_primary)
                            .on_click(cx.listener(|this, _, _, cx| this.clear_search(cx))),
                    )
            })
            .into_any_element()
    }

    fn sort_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        let items = SortOption::available(&self.queue)
            .into_iter()
            .map(|option| {
                let page = page.clone();
                MenuItem::new(option.key(), t(option.key()))
                    .active(self.sort == option)
                    .on_click(move |_, cx| {
                        let _ = page.update(cx, |this, cx| this.set_sort(option, cx));
                    })
            });
        let trigger = square_button("sort", "icons/lu/lu-arrow-up-narrow-wide.svg", 18., cx)
            .tooltip(t("track_sort.label"))
            .disabled(self.queue.len() < 2);
        if self.queue.len() < 2 {
            return trigger.into_any_element();
        }
        DropdownMenu::new("sort-menu")
            .align(MenuAlign::End)
            .trigger(trigger)
            .items(items.collect::<Vec<_>>())
            .into_any_element()
    }

    fn hero(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let count = self.queue.len();
        let empty = count == 0;
        let mut meta = HeroMeta::new().text(counted("common.songs", count));
        if !empty && let Some(extra) = K::extra_meta(&self.queue, cx) {
            meta = meta.text(extra);
        }
        let play_button = hero_button(Button::new("play-all"))
            .px(px(22.))
            .disabled(empty)
            .child(PlayIcon::new().size(px(16.)).color(colors.btn_primary_text))
            .child(t("common.play_all"))
            .on_click(cx.listener(|this, _, _, cx| this.play_all(cx)));
        let shuffle_button = square_button("shuffle", "icons/lu/lu-shuffle.svg", 18., cx)
            .tooltip(t("common.shuffle"))
            .disabled(empty)
            .on_click(cx.listener(|this, _, _, cx| this.shuffle(cx)));
        let mut hero = EntityHero::new()
            .cover(LibraryCover::new(K::COVER).radius(crate::theme::radius::CONTROL))
            .title(hero_title(t(K::TITLE), cx))
            .subtitle(HeroSubtitle::new("subtitle", t(K::SUBTITLE)))
            .meta(meta)
            .action(play_button)
            .action(shuffle_button)
            .trailing(self.search_field(cx))
            .trailing(self.sort_menu(cx));
        for action in K::trailing(self, cx) {
            hero = hero.trailing(action);
        }
        // 8px of page inset above the hero's own 16px
        div()
            .w_full()
            .px(px(24.))
            .pt(px(24.))
            .child(hero)
            .into_any_element()
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if ix == 0 {
            return self.hero(cx);
        }
        let row = ix - 1;
        let first = row == 0;
        let last = row + 1 >= self.shown.len().max(1);
        let content = if self.queue.is_empty() {
            K::empty(window, cx)
        } else if self.shown.is_empty() {
            self.no_results(window, cx)
        } else {
            match self.shown.get(row).and_then(|ix| self.queue.get(*ix)) {
                Some(track) => self.song(row, track, cx),
                None => div().into_any_element(),
            }
        };
        div()
            .w_full()
            .px(px(24.))
            .when(first, |d| d.pt(px(20.)))
            .when(last, |d| d.pb(px(24.)))
            .child(
                div()
                    .w_full()
                    .px(px(4.))
                    .bg(cx.colors().fill_subtle)
                    .when(first, |d| d.pt(px(4.)).rounded_t(radius::XL2))
                    .when(last, |d| d.pb(px(4.)).rounded_b(radius::XL2))
                    .child(content),
            )
            .into_any_element()
    }

    fn song(&self, row: usize, track: &Track, cx: &mut Context<Self>) -> AnyElement {
        let query = self.query(cx);
        let queue = self.queue.clone();
        let played = track.clone();
        let mut card = SongCard::new(("track", row), track.clone())
            .on_play(move |_, cx| play(played.clone(), &queue, K::TITLE, cx));
        if track.duration_ms > 0 {
            card = card.duration(format::duration(track.duration_ms));
        }
        if !query.is_empty() {
            card = card.highlight(query);
        }
        div()
            .h(px(ROW_HEIGHT))
            .w_full()
            .child(K::row(card, &track.id))
            .into_any_element()
    }

    fn no_results(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let query = self.query(cx);
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .min_h(window.viewport_size().height * 0.4)
            .child(icon(
                "icons/mingcute/search2-line.svg",
                32.,
                colors.text_tertiary.opacity(0.7),
            ))
            .child(
                div()
                    .max_w(px(360.))
                    .truncate()
                    .text_size(text::LABEL)
                    .font_weight(FontWeight::MEDIUM)
                    .child(t_with("track_search.no_results", &[("query", &query)])),
            )
            .child(
                div()
                    .id("clear-search")
                    .cursor_pointer()
                    .text_size(text::BODY)
                    .text_color(colors.text_tertiary)
                    .hover(|s| s.text_color(colors.text_primary))
                    .on_click(cx.listener(|this, _, _, cx| this.clear_search(cx)))
                    .child(t("track_search.clear")),
            )
            .into_any_element()
    }
}

impl<K: PageKind> Render for TrackPage<K> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(list(self.list.clone(), cx.processor(Self::item)).size_full())
            .children(K::overlays(self, cx))
    }
}

/// Starts `track` with the whole page as its queue.
fn play(track: Track, queue: &[Track], title: &str, cx: &mut App) {
    let queue = queue.to_vec();
    let context = Some(t(title));
    Player::global(cx).update(cx, |player, cx| {
        player.play_track(track, queue, context, None, cx);
    });
}

fn icon(path: &'static str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// The 52px wide glass button of a hero.
pub(crate) fn square_button(
    id: &'static str,
    icon: impl Into<SharedString>,
    size: f32,
    cx: &App,
) -> Button {
    let (rest, hover) = hero_glass_colors(cx);
    hero_button(Button::new(id).secondary())
        .w(px(52.))
        .px(px(0.))
        .bg(rest)
        .hover_bg(hover)
        .icon(icon)
        .icon_size(px(size))
}

/// The icon, two lines and optional button of a page without songs.
pub(crate) fn empty_state(
    path: &'static str,
    title: &str,
    subtitle: &str,
    action: Option<AnyElement>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let colors = cx.colors();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .min_h(window.viewport_size().height * 0.5)
        .child(icon(path, 40., colors.border_alpha_33))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(text::TITLE)
                        .font_weight(FontWeight::MEDIUM)
                        .child(t(title)),
                )
                .child(
                    div()
                        .max_w(px(360.))
                        .text_center()
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary)
                        .child(t(subtitle)),
                ),
        )
        .children(action)
        .into_any_element()
}

/// Shows `cover` behind the page until the page closes.
pub(crate) fn set_backdrop<K: 'static>(
    cover: &'static str,
    options: BackdropOptions,
    cx: &mut Context<TrackPage<K>>,
) -> Subscription {
    PageBackdrop::global(cx).update(cx, |backdrop, cx| {
        backdrop.set_cover_url(Some(cover.into()), options, cx);
    });
    cx.on_release(move |_, cx| {
        PageBackdrop::global(cx).update(cx, |backdrop, cx| {
            // the next page may have set its own already
            if backdrop.cover_url.as_deref() == Some(cover) {
                backdrop.set_cover_url(None, BackdropOptions::default(), cx);
            }
        });
    })
}
