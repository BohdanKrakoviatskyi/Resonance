//! The module cards: `ModuleCard.tsx`, the `*Module.tsx` files and `ProfileLinks.tsx`.

use std::rc::Rc;

use chrono::Utc;
use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px, relative, rgb, svg,
};

use super::{
    data::{self, NOW_PLAYING, PINNED, PlaylistTile, RECENT, SAVED, TOP_ARTISTS, TOP_TRACKS},
    modal::{ProfileModal, card_surface},
    stats::{self, ArtistStat},
};
use crate::{
    features::artist::ArtistLink,
    i18n::t,
    models::Track,
    player::{Player, PlayerStatus},
    router::{self, CollectionKind, Preview, Route},
    state::{library::SavedItem, profile::ProfileRange},
    theme::{self, ActiveTheme as _, font, radius, text},
    ui::{CoverImage, ScrollableText, tooltip},
    util::cover,
};

/// The third text tone, a little darker on the light theme's white cards.
fn tertiary(cx: &App) -> gpui::Hsla {
    if cx.theme().is_dark {
        cx.colors().text_tertiary
    } else {
        theme::black(0.58)
    }
}

/// `MODULE_SURFACE` and the shape of a card.
pub(super) fn surface(cx: &App) -> gpui::Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(12.))
        .p(px(12.))
        .rounded(radius::ITEM)
        .overflow_hidden()
        .bg(if cx.theme().is_dark {
            cx.colors().fill_subtle
        } else {
            theme::white(1.)
        })
}

/// The heading of a card, with a range and something on the right.
pub(super) fn heading(
    title: SharedString,
    range: Option<ProfileRange>,
    action: Option<SharedString>,
    cx: &App,
) -> gpui::Div {
    let color = cx.colors().text_primary.opacity(0.8);
    let big = move || {
        div()
            .font_family(font::DISPLAY)
            .text_size(px(20.))
            .line_height(px(28.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
    };
    div()
        .relative()
        .flex()
        .items_baseline()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_baseline()
                .min_w_0()
                .gap(px(8.))
                .child(big().truncate().child(title))
                .children(range.map(|range| {
                    div()
                        .flex_none()
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tertiary(cx))
                        .child(t(match range {
                            ProfileRange::Week => "profile.range_week",
                            ProfileRange::Month => "profile.range_month",
                            ProfileRange::All => "profile.range_all",
                        }))
                })),
        )
        .children(action.map(|action| big().flex_none().child(action)))
}

/// A card of a module with nothing to show: what will appear, and the button that fills it.
fn placeholder(key: &str, action: Option<AnyElement>, cx: &App) -> gpui::Div {
    let colors = cx.colors();
    let (icon, name) = match key {
        TOP_TRACKS => ("icons/mingcute/music2-line.svg", "top_tracks"),
        TOP_ARTISTS => ("icons/mingcute/mic-line.svg", "top_artists"),
        RECENT => ("icons/mingcute/time-line.svg", "recent_tracks"),
        PINNED => ("icons/mingcute/playlist-line.svg", "pinned_playlists"),
        _ => ("icons/mingcute/album2-line.svg", "saved_albums"),
    };
    surface(cx)
        .child(heading(t(data::title_key(key)), None, None, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .py(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(48.))
                        .rounded(radius::CONTROL)
                        .bg(colors.fill_hover)
                        .child(
                            svg()
                                .path(icon)
                                .size(px(22.))
                                .text_color(colors.text_secondary),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(text::LABEL)
                                .line_height(px(17.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.text_primary)
                                .child(t(&format!("profile.empty.{name}"))),
                        )
                        .child(
                            div()
                                .text_size(text::CAPTION)
                                .line_height(px(15.))
                                .text_color(tertiary(cx))
                                .child(t(&format!("profile.empty.{name}_hint"))),
                        ),
                )
                .children(action),
        )
}

fn play(track: &Track, queue: &[Track], cx: &mut App) {
    let (track, queue) = (track.clone(), queue.to_vec());
    Player::global(cx).update(cx, |player, cx| {
        player.play_track(track, queue, None, None, cx)
    });
}

/// Leaves the profile for a page.
fn open_page(route: Route, cx: &mut App) {
    ProfileModal::close(cx);
    router::navigate(route, cx);
}

fn track_cover(url: &str, side: f32, cx: &App) -> gpui::Div {
    let colors = cx.colors();
    div()
        .flex_none()
        .size(px(side))
        .rounded(radius::CONTROL)
        .bg(colors.fill_strong)
        .child(
            CoverImage::new(cover::sized(url, (side * 2.) as u32))
                .size(px(side))
                .radius(radius::CONTROL),
        )
}

impl ProfileModal {
    /// A row of the top and recent lists.
    // a render row carries its whole context; a struct around it would add a layer without clarity
    #[allow(clippy::too_many_arguments)]
    fn track_row(
        &self,
        list: &'static str,
        ix: usize,
        track: &Track,
        queue: Rc<Vec<Track>>,
        rank: bool,
        trailing: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.colors().clone();
        let menu_open = self
            .track_menu
            .as_ref()
            .is_some_and(|(open, _)| open.id == track.id);
        let artists = if track.artists.iter().any(|artist| artist.id.is_some()) {
            ArtistLink::new(
                SharedString::from(format!("{list}-artists-{ix}")),
                track.artists.clone(),
            )
            .on_navigate(|_, cx| Self::close(cx))
            .into_any_element()
        } else {
            div()
                .truncate()
                .child(track.artists_line())
                .into_any_element()
        };
        let played = track.clone();
        let target = track.clone();
        div()
            .id((list, ix))
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(10.))
            .mx(px(-6.))
            .p(px(6.))
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .when(menu_open, |row| row.bg(colors.fill))
            .hover(|s| s.bg(colors.fill))
            .on_click(move |_, _, cx| play(&played, &queue, cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.card_menu = None;
                    this.track_menu = Some((target.clone(), event.position));
                    cx.notify();
                }),
            )
            .when(rank, |row| {
                row.child(
                    div()
                        .flex_none()
                        .w(px(14.))
                        .text_center()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if ix == 0 {
                            colors.text_primary
                        } else {
                            tertiary(cx)
                        })
                        .child((ix + 1).to_string()),
                )
            })
            .child(track_cover(track.cover_url(), 40., cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .text_size(text::TITLE)
                            .line_height(px(18.75))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text_primary)
                            .child(track.title.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_size(text::BODY)
                            .line_height(px(16.25))
                            .text_color(colors.text_secondary)
                            .child(artists),
                    ),
            )
            .children(trailing.map(|trailing| {
                div()
                    .flex_none()
                    .text_size(text::BODY)
                    .text_color(tertiary(cx))
                    .child(trailing)
            }))
            .into_any_element()
    }

    fn top_tracks(&self, cx: &mut Context<Self>) -> gpui::Div {
        let queue = Rc::new(self.data.top_tracks.clone());
        let rows: Vec<AnyElement> = queue
            .iter()
            .enumerate()
            .map(|(ix, track)| self.track_row("top", ix, track, queue.clone(), true, None, cx))
            .collect();
        surface(cx)
            .child(heading(
                t("profile.top_tracks"),
                Some(self.data.range),
                Some(stats::listened_label(self.data.listened_ms)),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .mb(px(-6.))
                    .children(rows),
            )
    }

    fn recent(&self, cx: &mut Context<Self>) -> gpui::Div {
        let now = Utc::now();
        let queue: Rc<Vec<Track>> = Rc::new(
            self.data
                .recent
                .iter()
                .map(|item| item.track.clone())
                .collect(),
        );
        let rows: Vec<AnyElement> = self
            .data
            .recent
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let ago = stats::played_ago(item.played_at, now);
                self.track_row(
                    "recent",
                    ix,
                    &item.track,
                    queue.clone(),
                    false,
                    Some(ago),
                    cx,
                )
            })
            .collect();
        surface(cx)
            .child(heading(t("profile.recent"), None, None, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .mb(px(-6.))
                    .children(rows),
            )
    }

    /// The artist's picture once known, the cover of one of their tracks meanwhile.
    fn bubble(&self, artist: &ArtistStat, side: f32) -> gpui::Div {
        let url = artist
            .id
            .as_ref()
            .and_then(|id| self.artist_images.get(id).cloned().flatten())
            .map_or_else(|| artist.cover_url.clone(), |url| url.to_string());
        div().flex_none().size(px(side)).child(
            CoverImage::new(cover::sized(&url, 192))
                .size(px(side))
                .radius(radius::FULL)
                .fallback(move |_, cx| {
                    div()
                        .size_full()
                        .rounded_full()
                        .bg(cx.colors().fill_strong)
                        .into_any_element()
                }),
        )
    }

    fn top_artists(&self, width: f32, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let dark = cx.theme().is_dark;
        let artists = &self.data.artists;
        let hovered = self.hovered_artist;
        let faded = |ix: usize| {
            if hovered.is_some_and(|hovered| hovered != ix) {
                0.5
            } else {
                1.
            }
        };
        let row = |from: usize, to: usize, side: f32| {
            div().flex().gap(px(12.)).children(
                artists
                    .iter()
                    .enumerate()
                    .take(to)
                    .skip(from)
                    .map(|(ix, artist)| self.bubble(artist, side).opacity(faded(ix))),
            )
        };
        // the card as it looks, for the fade over the cluster (`mask-image`)
        let veil: gpui::Hsla = if dark {
            rgb(0x1f1f21).into()
        } else {
            theme::white(1.)
        };
        let (from, strength) = if dark { (0.15, 0.7) } else { (0.55, 0.45) };
        let cluster = div()
            .absolute()
            .top(px(-8.))
            .right(px(-48.))
            .flex()
            .flex_col()
            .items_start()
            .child(row(0, 3, 84.))
            .child(row(3, 5, 92.).mt(px(-10.)).ml(px(44.)))
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(veil.alpha(0.), from),
                linear_color_stop(veil.alpha(strength), 1.),
            )));
        let chip_surface: gpui::Hsla = if dark {
            rgb(0x2a2a2c).into()
        } else {
            rgb(0xf0f0f3).into()
        };
        let chip_hover: gpui::Hsla = if dark {
            rgb(0x3a3a3c).into()
        } else {
            rgb(0xe4e4e9).into()
        };
        let chips = artists.iter().enumerate().map(|(ix, artist)| {
            let id = artist.id.clone();
            div()
                .id(("artist-chip", ix))
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(6.))
                .px(px(8.))
                .py(px(4.))
                .rounded(radius::ITEM)
                .bg(chip_surface.alpha(0.92))
                .child(
                    div()
                        .flex_none()
                        .text_size(text::HEADING)
                        .text_color(colors.text_primary)
                        .child((ix + 1).to_string()),
                )
                .child(self.bubble(artist, 28.))
                .child(
                    div()
                        .truncate()
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary)
                        .child(artist.name.clone()),
                )
                .when_some(id, |chip, id| {
                    chip.cursor_pointer()
                        .hover(|s| s.bg(chip_hover))
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if *over {
                                this.hovered_artist = Some(ix);
                            } else if this.hovered_artist == Some(ix) {
                                this.hovered_artist = None;
                            }
                            cx.notify();
                        }))
                        .on_click(move |_, _, cx| {
                            open_page(
                                Route::Artist {
                                    id: id.clone().into(),
                                },
                                cx,
                            )
                        })
                })
        });
        surface(cx)
            .child(cluster)
            .child(heading(
                t("profile.top_artists"),
                Some(self.data.range),
                None,
                cx,
            ))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .max_w(px((width - 24.) * 0.75))
                    .children(chips),
            )
    }

    fn pinned(&self, width: f32, cx: &mut Context<Self>) -> gpui::Div {
        // two columns inside 8px of padding
        let side = (width - 16. - 12.) / 2.;
        let count = self.data.pinned.len();
        let tiles = self.data.pinned.iter().enumerate().map(|(ix, playlist)| {
            let wide = count % 2 == 1 && ix == count - 1;
            let full = if wide { width - 16. } else { side };
            playlist_tile(ix, playlist, full, if wide { full / 2. } else { side }, cx)
        });
        surface(cx).p(px(8.)).flex_row().flex_wrap().children(tiles)
    }

    fn saved(&self, width: f32, cx: &mut Context<Self>) -> gpui::Div {
        let side = (width - 24. - 24.) / 4.;
        let slots = self
            .data
            .albums
            .iter()
            .enumerate()
            .map(|(ix, album)| album_slot(ix, album, side, cx));
        surface(cx)
            .child(heading(t("profile.saved_albums_title"), None, None, cx))
            .child(div().flex().gap(px(8.)).children(slots))
    }

    /// The card of what plays; `None` when there is nothing and `hide_idle` is set.
    fn now_playing(&self, hide_idle: bool, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let colors = cx.colors().clone();
        let player = Player::global(cx);
        let player = player.read(cx);
        let state = player.state();
        let track = player
            .current_track()
            .filter(|track| state.status != PlayerStatus::Idle && !track.is_local());
        let Some(track) = track else {
            return (!hide_idle).then(|| {
                surface(cx).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path("icons/mingcute/headphone-line.svg")
                                .flex_none()
                                .size(px(16.))
                                .text_color(tertiary(cx)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(text::LABEL)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(tertiary(cx))
                                .child(t("profile.now_playing_idle")),
                        ),
                )
            });
        };
        let playing = matches!(state.status, PlayerStatus::Playing | PlayerStatus::Loading);
        let duration = state.duration_ms;
        let position = player.position_now().min(duration);
        let progress = (duration > 0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mt(px(8.))
                .text_size(text::CAPTION)
                .font_weight(FontWeight::MEDIUM)
                .text_color(tertiary(cx))
                .child(div().w(px(36.)).flex_none().child(stats::clock(position)))
                .child(
                    div()
                        .flex_1()
                        .h(px(4.))
                        .rounded_full()
                        .bg(colors.fill_strong)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(colors.text_primary.opacity(0.8))
                                .w(relative(position as f32 / duration as f32)),
                        ),
                )
                .child(
                    div()
                        .w(px(36.))
                        .flex_none()
                        .text_right()
                        .child(stats::clock(duration)),
                )
        });
        Some(
            surface(cx).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        track_cover(track.cover_url(), 64., cx)
                            .when(!playing, |cover| cover.opacity(0.6)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(8.))
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            ScrollableText::new(
                                                "now-playing-title",
                                                track.title.clone(),
                                            )
                                            .text_size(text::TITLE)
                                            .line_height(px(18.75))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .fade_color(card_surface(cx)),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(text::CAPTION)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(tertiary(cx))
                                            .child(t(if playing {
                                                "profile.now_playing_title"
                                            } else {
                                                "now_playing.paused"
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text::BODY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_secondary)
                                    .child(track.artists_line()),
                            )
                            .children(progress),
                    ),
            ),
        )
    }

    /// The card of one module, `width` wide.
    pub(super) fn module(
        &self,
        key: &str,
        width: f32,
        hide_idle: bool,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if key != NOW_PLAYING && self.data.is_empty(key) {
            let action = (editable && data::is_configurable(key)).then(|| {
                let colors = cx.colors().clone();
                let owned = key.to_owned();
                div()
                    .id(SharedString::from(format!("fill-{key}")))
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(32.))
                    .px(px(12.))
                    .rounded(radius::CONTROL)
                    .cursor_pointer()
                    .bg(colors.btn_primary_bg)
                    .text_size(text::BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.btn_primary_text)
                    .hover(|s| s.opacity(0.9))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_picker(&owned, cx)))
                    .child(t(if key == PINNED {
                        "profile.empty.pinned_playlists_action"
                    } else {
                        "profile.empty.saved_albums_action"
                    }))
                    .into_any_element()
            });
            return Some(placeholder(key, action, cx).into_any_element());
        }
        let card = match key {
            NOW_PLAYING => self.now_playing(hide_idle, cx)?,
            TOP_TRACKS => self.top_tracks(cx),
            TOP_ARTISTS => self.top_artists(width, cx),
            RECENT => self.recent(cx),
            PINNED => self.pinned(width, cx),
            SAVED => self.saved(width, cx),
            _ => return None,
        };
        Some(card.into_any_element())
    }
}

fn playlist_tile(
    ix: usize,
    playlist: &PlaylistTile,
    width: f32,
    height: f32,
    cx: &App,
) -> AnyElement {
    let id = playlist.id.clone();
    let colors = cx.colors();
    div()
        .id(("pinned", ix))
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(radius::CONTROL)
        .overflow_hidden()
        .bg(colors.fill_strong)
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            open_page(
                Route::Playlist {
                    id: id.clone().into(),
                },
                cx,
            )
        })
        .child(
            div().absolute().inset_0().child(
                CoverImage::new(playlist.cover_url.clone())
                    .wide()
                    .display_size(px(width))
                    .radius(radius::CONTROL),
            ),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .px(px(10.))
                .pt(px(28.))
                .pb(px(10.))
                .rounded_b(radius::CONTROL)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(theme::black(0.), 0.),
                    linear_color_stop(theme::black(0.7), 1.),
                ))
                .child(
                    div()
                        .truncate()
                        .text_size(text::HEADING)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::white(1.))
                        .child(playlist.title.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(text::BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::white(0.7))
                        .child(stats::playlist_meta(playlist.tracks, playlist.duration_ms)),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left(px(4.))
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius::CONTROL)
                .bg(theme::black(0.35))
                .child(
                    svg()
                        .path("icons/basil/pin-solid.svg")
                        .size(px(18.))
                        .text_color(theme::white(0.9)),
                ),
        )
        .into_any_element()
}

fn album_slot(ix: usize, album: &SavedItem, side: f32, cx: &App) -> AnyElement {
    let colors = cx.colors();
    let subtitle = album.subtitle.clone().unwrap_or_default();
    let label: SharedString = if subtitle.is_empty() {
        album.title.clone().into()
    } else {
        format!("{} — {subtitle}", album.title).into()
    };
    let route = Route::Collection {
        kind: CollectionKind::Album,
        id: album.id.clone().into(),
        preview: Preview {
            title: Some(album.title.clone().into()),
            subtitle: album.subtitle.clone().map(Into::into),
            cover_url: Some(album.cover_url.clone().into()),
        },
    };
    div()
        .id(("saved-album", ix))
        .flex_none()
        .size(px(side))
        .rounded(radius::CONTROL)
        .bg(colors.fill)
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .tooltip(tooltip(label))
        .on_click(move |_, _, cx| open_page(route.clone(), cx))
        .child(
            CoverImage::new(cover::sized(&album.cover_url, 192))
                .size(px(side))
                .radius(radius::CONTROL),
        )
        .into_any_element()
}
