//! `PlaylistPage.tsx`: the liked songs or one playlist of the library.

mod edit;
mod hero;
mod likes;
mod list;
mod tracks;

use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, Subscription, Task,
    Window, div, px, relative,
};

use self::{edit::Editing, likes::LikesTab, list::Drag, tracks::TrackSort};
use crate::{
    features::library::page::file_url,
    i18n::t,
    models::Track,
    player::Player,
    state::{AccountLikes, Library, LikesSource, Modals, Profile, SavedTracks, SoundCloudAuth, YoutubeAuth},
    theme::{ActiveTheme as _, font},
    ui::{OverlayScrollbar, TextInput, TextInputEvent},
};

/// The id of the liked songs.
const LIKES: &str = "likes";

/// What the page shows, rebuilt when the library changes.
struct View {
    title: SharedString,
    description: String,
    /// The custom cover, else up to four track covers.
    covers: Vec<SharedString>,
    custom_cover: bool,
    tracks: Vec<Track>,
    total_ms: u64,
}

/// One playlist of the library, or the liked songs.
pub struct PlaylistPage {
    id: SharedString,
    /// Whose likes the liked songs show, and what the listener picked.
    likes: LikesTab,
    chosen_likes: Option<LikesTab>,
    /// `None` for a playlist that is gone.
    view: Option<View>,
    sort: TrackSort,
    /// The tracks in the shown order.
    sorted: Rc<Vec<Track>>,
    /// Indices into `sorted` the search keeps.
    visible: Vec<usize>,
    query: String,
    search: Entity<TextInput>,
    editing: Option<Editing>,
    cover_busy: bool,
    added_to_queue: bool,
    added_task: Option<Task<()>>,
    picker: Option<Task<()>>,
    drag: Option<Drag>,
    current: Option<String>,
    /// The playing track is brought into view once.
    reveal_current: bool,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl PlaylistPage {
    pub fn new(id: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("track_search.placeholder_playlist"))
                .bare()
        });
        let library = Library::global(cx);
        let player = Player::global(cx);
        let subscriptions = vec![
            cx.observe(&library, |this: &mut Self, _, cx| this.refresh(cx)),
            cx.observe(&AccountLikes::global(cx), Self::on_accounts),
            cx.observe(&YoutubeAuth::global(cx), Self::on_accounts),
            cx.observe(&SoundCloudAuth::global(cx), Self::on_accounts),
            cx.observe(&SavedTracks::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&Profile::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&player, |this: &mut Self, player, cx| {
                let current = player
                    .read(cx)
                    .current_track()
                    .map(|track| track.id.clone());
                if current != this.current {
                    this.current = current;
                    cx.notify();
                }
            }),
            cx.subscribe(&library, |this: &mut Self, _, event, cx| {
                this.on_cover_event(event, cx)
            }),
            cx.subscribe_in(
                &search,
                window,
                |this: &mut Self, input, event, window, cx| match event {
                    TextInputEvent::Change(value) => this.set_query(value.clone(), cx),
                    TextInputEvent::Submit => this.play_first_match(cx),
                    TextInputEvent::Escape if input.read(cx).text().is_empty() => window.blur(cx),
                    TextInputEvent::Escape => this.clear_search(cx),
                    _ => {}
                },
            ),
            // ctrl/cmd+f focuses the search
            cx.observe_keystrokes(|this: &mut Self, event, window, cx| {
                let key = &event.keystroke;
                if key.key != "f"
                    || !(key.modifiers.control || key.modifiers.platform)
                    || key.modifiers.alt
                    || key.modifiers.shift
                {
                    return;
                }
                let modals = Modals::global(cx);
                let modals = modals.read(cx);
                if modals.open.is_some() || modals.search_open || modals.settings_open {
                    return;
                }
                this.search.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.select_everything(cx);
                });
            }),
        ];
        let current = player
            .read(cx)
            .current_track()
            .map(|track| track.id.clone());
        let mut this = Self {
            id,
            likes: LikesTab::Player,
            chosen_likes: LikesTab::stored(),
            view: None,
            sort: TrackSort::Default,
            sorted: Rc::default(),
            visible: Vec::new(),
            query: String::new(),
            search,
            editing: None,
            cover_busy: false,
            added_to_queue: false,
            added_task: None,
            picker: None,
            drag: None,
            current,
            reveal_current: true,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        if this.is_likes() {
            AccountLikes::global(cx).update(cx, |likes, cx| {
                for source in LikesSource::ALL {
                    likes.forgive(source, cx);
                }
            });
        }
        this.refresh(cx);
        this
    }

    fn on_accounts<T>(&mut self, _: Entity<T>, cx: &mut Context<Self>) {
        if self.is_likes() {
            self.refresh(cx);
        }
    }

    fn is_likes(&self) -> bool {
        self.id == LIKES
    }

    /// The name of the queue started from this page.
    fn queue_context(&self) -> SharedString {
        match self.likes.source().filter(|_| self.is_likes()) {
            Some(source) => format!("playlist:{LIKES}:{source:?}").into(),
            None => format!("playlist:{}", self.id).into(),
        }
    }

    fn cover_url(&self) -> Option<SharedString> {
        // the liked songs have artwork of their own, not a track's
        if self.is_likes() {
            return None;
        }
        self.view.as_ref()?.covers.first().cloned()
    }

    fn load_view(&self, cx: &gpui::App) -> Option<View> {
        let library = Library::global(cx);
        let library = library.read(cx);
        let total = |tracks: &[Track]| tracks.iter().map(|track| track.duration_ms).sum();
        if self.is_likes() {
            let tracks = match self.likes.source() {
                Some(source) => AccountLikes::global(cx).read(cx).of(source).tracks.clone(),
                None => library.liked().to_vec(),
            };
            return Some(View {
                title: t("playlist.liked_songs"),
                description: String::new(),
                covers: Vec::new(),
                custom_cover: false,
                total_ms: total(&tracks),
                tracks,
            });
        }
        let playlist = library.playlist(&self.id)?;
        let own = playlist.cover_path.as_deref().map(file_url);
        let custom_cover = own.is_some();
        let covers = match own {
            Some(url) => vec![url.into()],
            None => playlist
                .cover_urls()
                .into_iter()
                .map(|url| url.to_owned().into())
                .collect(),
        };
        Some(View {
            title: if playlist.title.is_empty() {
                t("playlist.untitled_playlist")
            } else {
                playlist.title.clone().into()
            },
            description: playlist
                .description
                .as_deref()
                .unwrap_or_default()
                .trim()
                .to_owned(),
            covers,
            custom_cover,
            total_ms: playlist.duration_ms(),
            tracks: playlist.tracks.clone(),
        })
    }

    /// Reads the library again, and hands the new order to a queue playing from here.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.settle_likes(cx);
        self.view = self.load_view(cx);
        self.drag = None;
        self.arrange(cx);
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        let tracks = self.view.as_ref().map_or(&[][..], |view| &view.tracks);
        let sorted = self.sort.apply(tracks);
        let changed = *self.sorted != sorted;
        self.sorted = Rc::new(sorted);
        self.visible = tracks::filter(&self.sorted, &self.query);
        if changed && !self.sorted.is_empty() {
            let (context, sorted) = (self.queue_context(), self.sorted.clone());
            Player::global(cx).update(cx, |player, cx| {
                player.sync_playlist_tracks(&context, &sorted, cx);
            });
        }
        cx.notify();
    }

    fn set_sort(&mut self, sort: TrackSort, cx: &mut Context<Self>) {
        self.sort = sort;
        self.scroll.set_offset(gpui::Point::default());
        self.arrange(cx);
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        let query = query.trim().to_owned();
        if query == self.query {
            cx.notify();
            return;
        }
        self.query = query;
        self.visible = tracks::filter(&self.sorted, &self.query);
        self.scroll.set_offset(gpui::Point::default());
        cx.notify();
    }

    fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |input, cx| input.set_text("", cx));
        self.set_query(String::new(), cx);
    }

    fn play_track(&self, track: Track, context: SharedString, cx: &mut Context<Self>) {
        let (queue, cover) = (self.sorted.as_ref().clone(), self.cover_url());
        Player::global(cx).update(cx, |player, cx| {
            player.play_track(track, queue, Some(context), cover, cx);
        });
    }

    fn play_first_match(&mut self, cx: &mut Context<Self>) {
        if self.query.is_empty() {
            return;
        }
        let first = self.visible.first().and_then(|ix| self.sorted.get(*ix));
        if let Some(track) = first.cloned() {
            self.play_track(track, self.queue_context(), cx);
        }
    }

    fn play_all(&mut self, cx: &mut Context<Self>) {
        let Some(first) = self.sorted.first().cloned() else {
            return;
        };
        Player::global(cx).update(cx, |player, cx| player.clear_queue(cx));
        self.play_track(first, self.queue_context(), cx);
    }

    fn shuffle_play(&mut self, cx: &mut Context<Self>) {
        if self.sorted.is_empty() {
            return;
        }
        let (tracks, context, cover) = (
            self.sorted.as_ref().clone(),
            self.queue_context(),
            self.cover_url(),
        );
        Player::global(cx).update(cx, |player, cx| {
            player.clear_queue(cx);
            player.play_shuffled(tracks, Some(context), cover, None, cx);
        });
    }
}

impl Render for PlaylistPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(font::SANS)
            .line_height(relative(1.5));
        if self.view.is_none() {
            return root.flex().items_center().justify_center().child(
                div()
                    .text_size(px(14.))
                    .text_color(cx.colors().text_secondary)
                    .child(t("playlist.not_found")),
            );
        }
        self.drive_scroll(window);
        let hero = self.render_hero(cx);
        let body = self.render_list(window, cx);
        let floating = self.render_floating(cx);
        root.on_mouse_move(cx.listener(Self::drag_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.drag_end(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.drag_end(cx)),
            )
            .child(list::scroller(&self.scroll).child(hero).child(body))
            .child(OverlayScrollbar::new("playlist-scrollbar", &self.scroll))
            .children(floating)
    }
}

#[cfg(test)]
mod tests;
