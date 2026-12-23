//! One track row (`SongCard.tsx`, `SongCardWithMenu.tsx`).
use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, Hsla, IntoElement, MouseButton,
    MouseDownEvent, Pixels, Point, RenderOnce, SharedString, Task, Window, canvas, div, point,
    prelude::*, px, svg,
};

use super::song_menu::{
    MenuExtras, checkmark, collection_menu_items, song_menu_items_with, track_description,
};
use crate::{
    features::artist::ArtistLink,
    i18n::t,
    models::Track,
    player::{DoubleClick, Player},
    state::{SavedKind, lyrics_library, modal_store::LibraryItemDetail},
    theme::{self, ActiveTheme, radius},
    ui::{
        CoverImage, DropdownMenu, ExplicitBadge, HighlightedText, MenuSide, SourceBadge,
        control_focus, focus_ring,
    },
};

type Callback = Rc<dyn Fn(&mut Window, &mut App)>;
type GrabCallback = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

/// How long a click waits for a second one.
const CLICK_DELAY: Duration = Duration::from_millis(200);
/// The pointer moved this far between press and release: a drag, not a click.
const DRAG_SLOP: f32 = 4.;

/// The user playlist a row belongs to: adds "Remove from playlist" to its menu.
#[derive(Clone, Debug)]
pub struct PlaylistRef {
    pub id: SharedString,
    pub item_id: Option<SharedString>,
    pub title: SharedString,
}

#[derive(IntoElement)]
pub struct SongCard {
    id: ElementId,
    track: Track,
    compact: bool,
    hide_artists: bool,
    circle: bool,
    show_source: bool,
    menu: bool,
    track_number: Option<u32>,
    duration: Option<SharedString>,
    release_date: Option<SharedString>,
    highlight: Option<SharedString>,
    subtitle: Option<AnyElement>,
    icon: Option<AnyElement>,
    trailing: Option<AnyElement>,
    playlist: Option<PlaylistRef>,
    on_play: Option<Callback>,
    on_navigate: Option<Callback>,
    on_remove_from_queue: Option<Callback>,
    on_remove_from_device: Option<Callback>,
    on_grab: Option<GrabCallback>,
    background: Option<Hsla>,
    hover_background: Option<Hsla>,
    collection: Option<(SavedKind, Option<u32>)>,
    current: Option<bool>,
}

impl SongCard {
    /// Unavailable tracks (`track.unavailable`) are greyed out and inert.
    pub fn new(id: impl Into<ElementId>, track: Track) -> Self {
        Self {
            id: id.into(),
            track,
            compact: false,
            hide_artists: false,
            circle: false,
            show_source: false,
            menu: true,
            track_number: None,
            duration: None,
            release_date: None,
            highlight: None,
            subtitle: None,
            icon: None,
            trailing: None,
            playlist: None,
            on_play: None,
            on_navigate: None,
            on_remove_from_queue: None,
            on_remove_from_device: None,
            on_grab: None,
            collection: None,
            background: None,
            hover_background: None,
            current: None,
        }
    }
    /// The row's own background; transparent by default.
    pub fn background(mut self, color: Hsla) -> Self {
        self.background = Some(color);
        self
    }
    /// The background under the pointer, in place of the default tint.
    pub fn hover_background(mut self, color: Hsla) -> Self {
        self.hover_background = Some(color);
        self
    }
    /// Whether this row is the one that plays; by default every row of the playing track is.
    pub fn current(mut self, current: bool) -> Self {
        self.current = Some(current);
        self
    }
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    pub fn hide_artists(mut self) -> Self {
        self.hide_artists = true;
        self
    }
    /// A round picture (artists in search).
    pub fn circle(mut self) -> Self {
        self.circle = true;
        self
    }
    /// Marks the track when it comes from SoundCloud.
    pub fn show_source(mut self) -> Self {
        self.show_source = true;
        self
    }
    pub fn no_menu(mut self) -> Self {
        self.menu = false;
        self
    }
    pub fn track_number(mut self, number: u32) -> Self {
        self.track_number = Some(number);
        self
    }
    /// The text on the right, e.g. "3:41"; not shown unless set.
    pub fn duration(mut self, text: impl Into<SharedString>) -> Self {
        self.duration = Some(text.into());
        self
    }
    pub fn release_date(mut self, text: impl Into<SharedString>) -> Self {
        self.release_date = Some(text.into());
        self
    }
    pub fn highlight(mut self, query: impl Into<SharedString>) -> Self {
        self.highlight = Some(query.into());
        self
    }
    /// Replaces the artists on the second line.
    pub fn subtitle(mut self, element: impl IntoElement) -> Self {
        self.subtitle = Some(element.into_any_element());
        self
    }
    /// Replaces the cover.
    pub fn icon(mut self, element: impl IntoElement) -> Self {
        self.icon = Some(element.into_any_element());
        self
    }
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }
    pub fn playlist(mut self, playlist: PlaylistRef) -> Self {
        self.playlist = Some(playlist);
        self
    }
    pub fn on_play(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(Rc::new(f));
        self
    }
    /// Called before an artist link navigates away (closes the search panel).
    pub fn on_navigate(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_navigate = Some(Rc::new(f));
        self
    }
    pub fn on_remove_from_queue(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_remove_from_queue = Some(Rc::new(f));
        self
    }
    pub fn on_remove_from_device(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_remove_from_device = Some(Rc::new(f));
        self
    }
    /// The row was pressed: the owner starts reordering.
    pub fn on_grab(mut self, f: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_grab = Some(Rc::new(f));
        self
    }
    /// The row stands for an album, artist or playlist (`track.id` is its id): the menu offers
    /// "Add to library" and "Share", and a double click plays.
    pub fn collection(mut self, kind: SavedKind, total_tracks: Option<u32>) -> Self {
        self.collection = Some((kind, total_tracks));
        self
    }
}

/// Where an open menu hangs.
#[derive(Clone, Copy)]
struct MenuAt {
    position: Point<Pixels>,
    side: MenuSide,
}

#[derive(Default)]
struct RowState {
    menu: Option<MenuAt>,
    click: Option<Task<()>>,
    lyrics: bool,
    lyrics_task: Option<Task<()>>,
    button: Rc<Cell<Bounds<Pixels>>>,
}

fn open_menu(state: &Entity<RowState>, id: &str, at: MenuAt, cx: &mut App) {
    let id = id.to_owned();
    state.update(cx, |state, cx| {
        state.menu = Some(at);
        state.lyrics = false;
        state.lyrics_task = Some(cx.spawn(async move |this, cx| {
            let stored = cx
                .background_spawn(async move { lyrics_library::read(&id).is_some() })
                .await;
            this.update(cx, |state, cx| {
                state.lyrics = stored;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    });
}

impl RenderOnce for SongCard {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = |name: &'static str| {
            ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), name.into())
        };
        let state = window.use_keyed_state(key("row"), cx, |_, _| RowState::default());
        let focus = control_focus(&self.id, window, cx);
        let colors = cx.colors().clone();
        let current = self.current.unwrap_or_else(|| {
            let playing = Player::global(cx).read(cx).state().current_track();
            self.collection.is_none() && playing.is_some_and(|track| track.id == self.track.id)
        });
        // the row that plays is reversed out: a block of ink, its text the ground
        let (primary, secondary, tertiary) = if current {
            let ground = colors.btn_primary_text;
            (ground, ground.opacity(0.88), ground.opacity(0.8))
        } else {
            (
                colors.text_primary,
                colors.text_secondary,
                colors.text_tertiary,
            )
        };

        let unavailable = self.track.unavailable;
        let on_play = self.on_play.take().filter(|_| !unavailable);
        let menu = self.menu && !unavailable && !self.track.id.is_empty();
        let title_size = px(if self.compact { 14. } else { 16. });
        let (image_w, image_h) = match (self.compact, self.hide_artists) {
            (true, _) => (px(40.), px(40.)),
            (false, true) => (px(44.), px(32.)),
            (false, false) => (px(44.), px(44.)),
        };

        let lead = match self.track_number {
            Some(number) => div()
                .flex()
                .flex_none()
                .w(image_w)
                .h(image_h)
                .items_center()
                .justify_center()
                .text_size(title_size)
                .text_color(tertiary)
                .child(number.to_string()),
            None => {
                let corner = if self.circle {
                    radius::FULL
                } else {
                    radius::CONTROL
                };
                div()
                    .flex()
                    .flex_none()
                    .w(image_w)
                    .h(image_h)
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(corner)
                    .bg(colors.bg_panel)
                    .map(|cell| match self.icon.take() {
                        Some(icon) => cell.child(icon),
                        None => cell.child(
                            CoverImage::new(self.track.cover_url().to_owned())
                                .display_size(image_w)
                                .radius(corner)
                                .placeholder(colors.bg_panel),
                        ),
                    })
            }
        };

        let title: SharedString = self.track.title.clone().into();
        let explicit = self.track.explicit;
        let name_line = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(8.))
            .when(self.hide_artists && explicit, |line| {
                line.child(div().mr(px(-2.)).child(ExplicitBadge::new().md()))
            })
            .child(
                div()
                    .min_w_0()
                    .max_w((window.viewport_size().width * 0.52).min(px(560.)))
                    .truncate()
                    .text_size(title_size)
                    .line_height(title_size * 1.2)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(primary)
                    .map(|line| match self.highlight.take() {
                        Some(query) => line.child(HighlightedText::new(title, query)),
                        None => line.child(title),
                    }),
            )
            .when(self.show_source && self.track.is_soundcloud(), |line| {
                line.child(SourceBadge::soundcloud())
            });

        let artist_line = (!self.hide_artists).then(|| {
            let size = px(if self.compact { 13. } else { 14. });
            let second = match self.subtitle.take() {
                Some(subtitle) => div().flex().min_w_0().items_center().child(subtitle),
                None if unavailable || self.track.is_local() => {
                    div().min_w_0().truncate().child(self.track.artists_line())
                }
                None => {
                    let mut link = ArtistLink::new(key("artists"), self.track.artists.clone());
                    if current {
                        link = link.fade_color(colors.btn_primary_bg);
                    }
                    if let Some(navigate) = self.on_navigate.take() {
                        link = link.on_navigate(move |window, cx| navigate(window, cx));
                    }
                    div().flex().min_w_0().items_center().child(link)
                }
            };
            div()
                .flex()
                .min_w_0()
                .items_center()
                .overflow_hidden()
                .text_size(size)
                .line_height(size * 1.3)
                .text_color(secondary)
                .when(explicit, |line| {
                    line.child(
                        div()
                            .flex_none()
                            .mr(px(6.))
                            .child(ExplicitBadge::new().md()),
                    )
                })
                .child(second)
        });

        let left = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(if self.compact { 12. } else { 16. }))
            .child(lead)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.))
                    .child(name_line)
                    .children(artist_line),
            );

        let side_text = |text: SharedString| {
            div()
                .text_size(theme::text::LABEL)
                .text_color(tertiary)
                .child(text)
        };
        let duration = if unavailable {
            Some(t(if self.track.premium_only {
                "player.premium_only"
            } else {
                "player.not_out_yet"
            }))
        } else {
            self.duration.take()
        };

        let menu_state = state.read(cx).menu;
        let button = menu.then(|| {
            let bounds = state.read(cx).button.clone();
            let toggle = state.clone();
            let id = self.track.id.clone();
            let group = SharedString::from("song-card-more");
            div()
                .id(key("more"))
                .group(group.clone())
                .relative()
                .flex()
                .flex_none()
                .cursor_pointer()
                .rounded(radius::CONTROL)
                .child(
                    svg()
                        .path("icons/mingcute/more2-fill.svg")
                        .size(px(20.))
                        .text_color(tertiary)
                        .group_hover(group, move |s| s.text_color(primary)),
                )
                .child(
                    canvas(
                        {
                            let bounds = bounds.clone();
                            move |new, _, _| bounds.set(new)
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    if toggle.read(cx).menu.is_some() {
                        toggle.update(cx, |state, cx| {
                            state.menu = None;
                            cx.notify();
                        });
                        return;
                    }
                    let anchor = bounds.get();
                    // about the height of a full menu
                    let below = window.viewport_size().height - anchor.bottom();
                    let at = if below < px(290.) && anchor.top() > below {
                        MenuAt {
                            position: point(anchor.left(), anchor.top() - px(4.)),
                            side: MenuSide::Top,
                        }
                    } else {
                        MenuAt {
                            position: point(anchor.left(), anchor.bottom() + px(4.)),
                            side: MenuSide::Bottom,
                        }
                    };
                    open_menu(&toggle, &id, at, cx);
                })
        });

        let right = div()
            .flex()
            .flex_none()
            .items_center()
            .ml(px(16.))
            .gap(px(16.))
            .children(self.release_date.take().map(side_text))
            .children(duration.map(side_text))
            .children(button)
            .children(
                self.trailing
                    .take()
                    .filter(|_| !unavailable)
                    .map(|trailing| {
                        div()
                            .flex()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(trailing)
                    }),
            );

        let popup = menu_state.filter(|_| menu).map(|at| {
            let items = match self.collection {
                Some((kind, total_tracks)) => collection_menu_items(&LibraryItemDetail {
                    id: self.track.id.clone(),
                    title: self.track.title.clone(),
                    cover_url: self.track.cover_url().to_owned(),
                    kind,
                    subtitle: Some(self.track.artists_line()).filter(|s| !s.is_empty()),
                    total_tracks,
                }),
                None => {
                    let extras = MenuExtras {
                        remove_from_queue: self.on_remove_from_queue.clone(),
                        remove_from_device: self.on_remove_from_device.clone(),
                        lyrics_stored: state.read(cx).lyrics,
                    };
                    song_menu_items_with(&self.track, self.playlist.as_ref(), extras, cx)
                }
            };
            let close = state.clone();
            let trigger = state.read(cx).button.clone();
            div().absolute().top_0().left_0().child(
                DropdownMenu::new(key("menu"))
                    .items(items)
                    .open(true)
                    .position(Some(at.position))
                    .side(at.side)
                    .on_open_change(move |open, window, cx| {
                        // a press on the button is left to the button, which closes the menu
                        if !open && !trigger.get().contains(&window.mouse_position()) {
                            close.update(cx, |state, cx| {
                                state.menu = None;
                                cx.notify();
                            });
                        } else if !open {
                            close.update(cx, |_, cx| cx.notify());
                        }
                    }),
            )
        });

        let click = on_play.clone().map(|on_play| {
            let state = state.clone();
            let track = self.track.clone();
            let collection = self.collection.is_some();
            move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let gpui::ClickEvent::Mouse(mouse) = event {
                    let moved = mouse.up.position - mouse.down.position;
                    if f32::from(moved.x).abs().max(f32::from(moved.y).abs()) > DRAG_SLOP {
                        return;
                    }
                }
                if event.click_count() >= 2 {
                    state.update(cx, |state, _| state.click = None);
                    let behavior = if collection {
                        DoubleClick::Play
                    } else {
                        Player::global(cx)
                            .update(cx, |player, cx| player.double_click(track.clone(), cx))
                    };
                    match behavior {
                        DoubleClick::Play => on_play(window, cx),
                        DoubleClick::Next => {
                            checkmark(cx, "common.play_next", track_description(&track))
                        }
                        DoubleClick::Queue => {
                            checkmark(cx, "common.added_to_queue", track_description(&track))
                        }
                    }
                    return;
                }
                let on_play = on_play.clone();
                let task = window.spawn(cx, async move |cx| {
                    cx.background_executor().timer(CLICK_DELAY).await;
                    cx.update(|window, cx| on_play(window, cx)).ok();
                });
                state.update(cx, |state, _| state.click = Some(task));
            }
        });

        let down = state.clone();
        let grab = self.on_grab.take().filter(|_| !unavailable);
        let context = state.clone();
        let context_id = self.track.id.clone();
        let playable = on_play.is_some();
        let hover = self
            .hover_background
            .or_else(|| playable.then_some(colors.fill))
            .filter(|_| !current);
        let background = if current {
            Some(colors.btn_primary_bg)
        } else {
            self.background
        };
        div()
            .id(self.id.clone())
            .relative()
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .rounded(radius::CONTROL)
            .map(|row| {
                if self.compact {
                    row.p(px(6.))
                } else {
                    row.px(px(10.)).py(px(6.))
                }
            })
            .when(unavailable, |row| row.opacity(0.4))
            .when_some(background, |row, color| row.bg(color))
            .when_some(hover, |row, color| row.hover(move |s| s.bg(color)))
            .when(playable, |row| {
                row.cursor_pointer()
                    .track_focus(&focus)
                    .on_key_down(move |event, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space")
                            && let Some(on_play) = &on_play
                        {
                            cx.stop_propagation();
                            on_play(window, cx);
                        }
                    })
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                window.prevent_default();
                down.update(cx, |state, _| state.click = None);
                if event.position.y > px(32.)
                    && let Some(grab) = &grab
                {
                    grab(event, window, cx);
                }
            })
            .when(menu, |row| {
                row.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    let at = MenuAt {
                        position: event.position,
                        side: MenuSide::Bottom,
                    };
                    open_menu(&context, &context_id, at, cx);
                })
            })
            .when_some(click, |row, click| row.on_click(click))
            .child(left)
            .child(right)
            .children(popup)
            .children(focus_ring(
                &focus,
                window,
                radius::CONTROL,
                colors.text_primary.opacity(0.9),
            ))
    }
}
