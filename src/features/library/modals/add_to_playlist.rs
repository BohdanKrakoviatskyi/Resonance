//! `AddToPlaylistModal.tsx`.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AppContext as _, Context, Entity, FontWeight, IntoElement, Render, SharedString, Subscription,
    UniformListScrollHandle, Window, div, linear_color_stop, linear_gradient, prelude::*, px, svg,
    uniform_list,
};

use super::{close, toast};
use crate::{
    features::library::local::text::counted,
    i18n::t,
    models::Track,
    state::{Library, Modals, UserPlaylist, YoutubeLibrary, modal_store::AlbumDetail},
    theme::{ActiveTheme as _, radius, text},
    ui::{
        CoverImage, Dialog, DialogActions, DialogButton, IconButton, InputSize, Spinner, TextInput,
        TextInputEvent, ToastVariant,
    },
};

/// Playlists from which the search field and the edge fades appear.
const SEARCH_FROM: usize = 5;
const ROW: f32 = 60.;
const GAP: f32 = 2.;
const LIST_MAX: f32 = 300.;

#[derive(Clone)]
enum Row {
    Local(UserPlaylist),
    Youtube(YoutubeRow),
}

#[derive(Clone)]
struct YoutubeRow {
    id: String,
    title: String,
    cover_url: String,
    track_count: Option<u32>,
    checked: bool,
    pending: bool,
    loading: bool,
}

/// The playlist picker for a track or a whole album.
pub(super) struct AddToPlaylist {
    track: Option<Track>,
    album: Option<AlbumDetail>,
    search: Entity<TextInput>,
    scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl AddToPlaylist {
    pub(super) fn new(
        track: Option<Track>,
        album: Option<AlbumDetail>,
        cx: &mut Context<Self>,
    ) -> Self {
        let page = cx.weak_entity();
        // the suffix is drawn inside the field, which cannot read itself then
        let typed = Rc::new(Cell::new(false));
        let shown = typed.clone();
        let search = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("library.search_playlists"))
                .input_size(InputSize::Sm)
                .prefix(|_, cx| {
                    svg()
                        .path("icons/mingcute/search2-line.svg")
                        .size(px(16.))
                        .flex_none()
                        .text_color(cx.colors().text_secondary)
                        .into_any_element()
                })
                .suffix(move |_, cx| {
                    if !shown.get() {
                        return div().into_any_element();
                    }
                    let page = page.clone();
                    let shown = shown.clone();
                    let colors = cx.colors();
                    IconButton::new("clear-playlists", "icons/mingcute/close-circle-fill.svg")
                        .box_size(px(15.))
                        .icon_size(px(15.))
                        .color(colors.text_tertiary)
                        .hover_color(colors.text_primary)
                        .on_click(move |_, _, cx| {
                            shown.set(false);
                            let _ = page.update(cx, |this, cx| {
                                this.search.update(cx, |search, cx| search.set_text("", cx));
                                cx.notify();
                            });
                        })
                        .into_any_element()
                })
                .border_color(gpui::transparent_black())
                .bg(cx.colors().bg_elevated)
                .rounded(radius::CONTROL)
        });
        let subscriptions = vec![
            cx.subscribe(&search, move |this, _, event, cx| {
                if let TextInputEvent::Change(query) = event {
                    typed.set(!query.is_empty());
                    this.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                    cx.notify();
                }
            }),
            cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&YoutubeLibrary::global(cx), |this: &mut Self, _, cx| {
                this.ensure_youtube_tracks(cx);
                cx.notify();
            }),
        ];
        let mut this = Self {
            track,
            album,
            search,
            scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.ensure_youtube_tracks(cx);
        this
    }

    fn is_youtube_track(&self) -> bool {
        self.track
            .as_ref()
            .is_some_and(|track| !track.is_local() && !track.is_soundcloud())
    }

    fn ensure_youtube_tracks(&mut self, cx: &mut Context<Self>) {
        if !self.is_youtube_track() || !YoutubeLibrary::can_mutate() {
            return;
        }
        let library = YoutubeLibrary::global(cx);
        let ids: Vec<String> = library
            .read(cx)
            .playlists()
            .iter()
            .map(|playlist| playlist.id.clone())
            .collect();
        library.update(cx, |library, cx| {
            library.ensure(cx);
            for id in ids {
                library.ensure_playlist_tracks(&id, false, cx);
            }
        });
    }

    fn toggle_youtube(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        let Some(track) = self.track.clone() else {
            return;
        };
        let library = YoutubeLibrary::global(cx);
        let (checked, match_track) = {
            let library = library.read(cx);
            (
                library
                    .playlist_contains(playlist_id, &track.id)
                    .unwrap_or(false),
                library.playlist_track(playlist_id, &track.id),
            )
        };
        if checked {
            let target = match_track.unwrap_or(track);
            library.update(cx, |library, cx| {
                library.edit_playlist_track(playlist_id, target, false, cx);
            });
        } else {
            library.update(cx, |library, cx| {
                library.edit_playlist_track(playlist_id, track, true, cx);
            });
        }
    }

    /// Cover, title and the line under it.
    fn subject(&self) -> Option<(String, String, String)> {
        if let Some(track) = &self.track {
            return Some((
                track.cover_url().to_owned(),
                track.title.clone(),
                track.artists_line(),
            ));
        }
        self.album.as_ref().map(|album| {
            let count = counted("common.tracks", album.tracks.len()).to_string();
            let line = [album.artists.clone(), count]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            (album.cover_url.clone(), album.title.clone(), line)
        })
    }

    fn add(&mut self, playlist: &str, title: &str, cx: &mut Context<Self>) {
        let library = Library::global(cx);
        if let Some(album) = &self.album {
            let result = library.update(cx, |library, cx| {
                library.add_tracks(playlist, album.tracks.clone(), cx)
            });
            if result.added > 0 {
                let description = format!("{} · {title}", counted("common.tracks", result.added));
                toast(
                    cx,
                    t("common.added_to_playlist"),
                    ToastVariant::Checkmark,
                    Some(description),
                );
                close(cx);
            } else if result.duplicates > 0 {
                let title = Some(title.to_owned());
                toast(
                    cx,
                    t("common.album_already_in_playlist"),
                    ToastVariant::Error,
                    title,
                );
            } else {
                toast(
                    cx,
                    t("common.failed_add_playlist"),
                    ToastVariant::Error,
                    None,
                );
            }
        } else if let Some(track) = &self.track {
            let result = library.update(cx, |library, cx| {
                library.add_tracks(playlist, vec![track.clone()], cx)
            });
            if result.duplicates > 0 {
                let name = Some(track.title.clone());
                toast(
                    cx,
                    t("common.track_already_in_playlist"),
                    ToastVariant::Error,
                    name,
                );
            } else if result.added == 0 {
                toast(
                    cx,
                    t("common.failed_add_playlist"),
                    ToastVariant::Error,
                    None,
                );
            } else {
                let title = Some(title.to_owned());
                toast(
                    cx,
                    t("common.added_to_playlist"),
                    ToastVariant::Checkmark,
                    title,
                );
                close(cx);
            }
        }
    }

    fn row(&self, ix: usize, row: &Row, cx: &mut Context<Self>) -> gpui::AnyElement {
        match row {
            Row::Local(playlist) => self.local_row(ix, playlist, cx),
            Row::Youtube(playlist) => self.youtube_row(ix, playlist, cx),
        }
    }

    fn local_row(
        &self,
        ix: usize,
        playlist: &UserPlaylist,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let colors = cx.colors().clone();
        let cover = playlist.cover_path.as_ref().map_or_else(
            || {
                playlist
                    .cover_urls()
                    .first()
                    .map_or_else(String::new, |url| (*url).to_owned())
            },
            |path| format!("file://{}", path.display()),
        );
        let id = playlist.id.clone();
        let title = playlist.title.clone();
        let group: SharedString = format!("playlist-{ix}").into();
        div()
            .h(px(ROW + GAP))
            .w_full()
            .pb(px(GAP))
            .child(
                div()
                    .id(("playlist", ix))
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(8.))
                    .w_full()
                    .h(px(ROW))
                    .rounded(radius::CONTROL)
                    .cursor_pointer()
                    .hover(|s| s.bg(colors.bg_elevated))
                    .active(|s| s.bg(colors.border_alpha_14))
                    .on_click(cx.listener(move |this, _, _, cx| this.add(&id, &title, cx)))
                    .child(
                        div()
                            .flex_none()
                            .size(px(44.))
                            .rounded(radius::CONTROL)
                            .bg(colors.bg_elevated)
                            .child(
                                CoverImage::new(cover)
                                    .size(px(44.))
                                    .radius(radius::CONTROL)
                                    .fallback_icon("icons/mingcute/playlist-fill.svg"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text::BODY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(SharedString::from(playlist.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(text::CAPTION)
                                    .text_color(colors.text_tertiary)
                                    .child(counted("common.tracks", playlist.tracks.len())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(28.))
                            .rounded_full()
                            .group_hover(group.clone(), |s| s.bg(colors.border_alpha_14))
                            .child(
                                svg()
                                    .path("icons/mingcute/add-line.svg")
                                    .size(px(18.))
                                    .text_color(colors.text_tertiary)
                                    .group_hover(group, |s| s.text_color(colors.text_primary)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn youtube_row(
        &self,
        ix: usize,
        playlist: &YoutubeRow,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let colors = cx.colors().clone();
        let id = playlist.id.clone();
        let group: SharedString = format!("youtube-playlist-{ix}").into();
        let trailing = if playlist.pending || playlist.loading {
            Spinner::new().size(px(16.)).into_any_element()
        } else if playlist.checked {
            svg()
                .path("icons/mingcute/check-line.svg")
                .size(px(18.))
                .text_color(colors.accent_brand_text)
                .into_any_element()
        } else {
            svg()
                .path("icons/mingcute/add-line.svg")
                .size(px(18.))
                .text_color(colors.text_tertiary)
                .into_any_element()
        };
        let count = playlist.track_count.unwrap_or(0);
        div()
            .h(px(ROW + GAP))
            .w_full()
            .pb(px(GAP))
            .child(
                div()
                    .id(("youtube-playlist", ix))
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(8.))
                    .w_full()
                    .h(px(ROW))
                    .rounded(radius::CONTROL)
                    .when(!playlist.pending, |row| row.cursor_pointer())
                    .hover(|s| s.bg(colors.bg_elevated))
                    .active(|s| s.bg(colors.border_alpha_14))
                    .when(!playlist.pending, |row| {
                        row.on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_youtube(&id, cx)
                        }))
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(44.))
                            .rounded(radius::CONTROL)
                            .bg(colors.bg_elevated)
                            .child(
                                CoverImage::new(playlist.cover_url.clone())
                                    .size(px(44.))
                                    .radius(radius::CONTROL)
                                    .fallback_icon("icons/mingcute/playlist-fill.svg"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text::BODY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(SharedString::from(playlist.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(text::CAPTION)
                                    .text_color(colors.text_tertiary)
                                    .child(counted("common.tracks", count as usize)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(28.))
                            .rounded_full()
                            .group_hover(group, |s| s.bg(colors.border_alpha_14))
                            .child(trailing),
                    ),
            )
            .into_any_element()
    }

    /// Fades at the edges that hide more rows.
    fn fades(&self, count: usize, cx: &Context<Self>) -> Vec<gpui::Div> {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let scrolled = -handle.offset().y;
        let height = (count as f32 * (ROW + GAP)).min(LIST_MAX);
        let remaining = px(count as f32 * (ROW + GAP) - height) - scrolled;
        let panel = cx.colors().surface_glass.opacity(1.);
        let fade = |angle: f32| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(height * 0.06))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(panel, 0.),
                    linear_color_stop(panel.opacity(0.), 1.),
                ))
        };
        let mut fades = Vec::new();
        if scrolled > px(4.) {
            fades.push(fade(180.).top_0());
        }
        if remaining > px(4.) {
            fades.push(fade(0.).bottom_0());
        }
        fades
    }
}

impl Render for AddToPlaylist {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors().clone();
        let library = Library::global(cx);
        let library = library.read(cx);
        let local_count = library.playlists().len();
        let query = self.search.read(cx).text().to_lowercase().trim().to_owned();
        let local: Vec<UserPlaylist> = library
            .playlists()
            .iter()
            .filter(|playlist| {
                query.is_empty()
                    || playlist.title.to_lowercase().contains(&query)
                    || playlist
                        .description
                        .as_ref()
                        .is_some_and(|text| text.to_lowercase().contains(&query))
            })
            .map(|playlist| UserPlaylist {
                id: playlist.id.clone(),
                title: playlist.title.clone(),
                cover_path: playlist.cover_path.clone(),
                tracks: playlist.tracks.clone(),
                ..Default::default()
            })
            .collect();
        let youtube = YoutubeLibrary::global(cx);
        let youtube = youtube.read(cx);
        let youtube_rows: Vec<YoutubeRow> = if self.is_youtube_track() && YoutubeLibrary::can_mutate() {
            let track_id = self
                .track
                .as_ref()
                .map(|track| track.id.as_str())
                .unwrap_or_default();
            youtube
                .playlists()
                .iter()
                .filter(|playlist| {
                    query.is_empty()
                        || playlist.title.to_lowercase().contains(&query)
                        || playlist
                            .artists
                            .iter()
                            .any(|artist| artist.name.to_lowercase().contains(&query))
                })
                .map(|playlist| {
                    let title = if playlist.title.is_empty() {
                        t("common.youtube_playlist").to_string()
                    } else {
                        playlist.title.clone()
                    };
                    let contains = youtube.playlist_contains(&playlist.id, track_id);
                    let checked = contains.unwrap_or(false);
                    let pending = youtube.is_editing_playlist(&playlist.id, track_id);
                    let loading = youtube.is_playlist_loading(&playlist.id)
                        || (contains.is_none() && youtube.playlist_error(&playlist.id).is_none());
                    YoutubeRow {
                        id: playlist.id.clone(),
                        title,
                        cover_url: playlist
                            .cover
                            .as_ref()
                            .map(|cover| cover.url.clone())
                            .unwrap_or_default(),
                        track_count: playlist.track_count.or_else(|| {
                            youtube
                                .tracks_for(&playlist.id)
                                .map(|tracks| tracks.len() as u32)
                        }),
                        checked,
                        pending,
                        loading,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let youtube_count = if self.is_youtube_track() && YoutubeLibrary::can_mutate() {
            youtube.playlists().len()
        } else {
            0
        };
        let mut entries: Vec<Row> = local.into_iter().map(Row::Local).collect();
        entries.extend(youtube_rows.into_iter().map(Row::Youtube));
        let all = local_count + youtube_count;
        let count = entries.len();

        let subject = self.subject().map(|(cover, title, line)| {
            let letter: SharedString = title
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default()
                .into();
            div()
                .mt(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(10.))
                .py(px(8.))
                .rounded(radius::CONTROL)
                .bg(colors.bg_elevated.opacity(0.6))
                .child(
                    div()
                        .flex_none()
                        .size(px(40.))
                        .rounded(radius::CONTROL)
                        .bg(colors.bg_elevated)
                        .child(
                            CoverImage::new(cover)
                                .size(px(40.))
                                .radius(radius::CONTROL)
                                .fallback(move |_, cx| {
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(text::TITLE)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.colors().text_tertiary)
                                        .child(letter)
                                        .into_any_element()
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            div()
                                .truncate()
                                .text_size(text::BODY)
                                .font_weight(FontWeight::MEDIUM)
                                .child(SharedString::from(title)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(text::CAPTION)
                                .text_color(colors.text_tertiary)
                                .child(SharedString::from(line)),
                        ),
                )
        });

        let rows = if count > 0 {
            let height = (count as f32 * (ROW + GAP) - GAP).min(LIST_MAX);
            div()
                .relative()
                .child(
                    uniform_list(
                        "playlists",
                        count,
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            range
                                .filter_map(|ix| entries.get(ix).map(|row| (ix, row)))
                                .map(|(ix, row)| this.row(ix, row, cx))
                                .collect()
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .h(px(height)),
                )
                .when(all >= SEARCH_FROM, |list| {
                    list.children(self.fades(count, cx))
                })
                .into_any_element()
        } else {
            div()
                .mx(px(8.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .py(px(24.))
                .rounded(radius::CONTROL)
                .bg(colors.bg_elevated.opacity(0.6))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.))
                        .rounded_full()
                        .bg(colors.bg_elevated)
                        .child(
                            svg()
                                .path("icons/mingcute/playlist-fill.svg")
                                .size(px(18.))
                                .text_color(colors.text_tertiary),
                        ),
                )
                .child(
                    div()
                        .text_center()
                        .text_size(text::BODY)
                        .text_color(colors.text_secondary)
                        .child(t(if query.is_empty() {
                            "common.no_playlists_yet"
                        } else {
                            "common.try_another_search_clear"
                        })),
                )
                .into_any_element()
        };

        let (track, album) = (self.track.clone(), self.album.clone());
        Dialog::new("add-to-playlist")
            .open(true)
            .max_width(px(400.))
            .animate_height()
            .on_close(|_, cx| close(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .px(px(12.))
                    .pb(px(12.))
                    .child(
                        div()
                            .px(px(8.))
                            .pt(px(4.))
                            .child(
                                div()
                                    .text_size(text::HEADING)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t("common.add_to_playlist")),
                            )
                            .children(subject),
                    )
                    .when(all >= SEARCH_FROM, |column| {
                        column.child(div().px(px(8.)).child(self.search.clone()))
                    })
                    .child(rows)
                    .child(
                        div().px(px(8.)).pb(px(8.)).child(
                            DialogActions::new().child(
                                DialogButton::new("new-playlist")
                                    .icon("icons/mingcute/add-line.svg")
                                    .label(t("library.create_playlist"))
                                    .on_click(move |_, _, cx| {
                                        let (track, album) = (track.clone(), album.clone());
                                        Modals::global(cx).update(cx, |modals, cx| {
                                            modals.open_create_playlist("", track, album, cx);
                                        });
                                    }),
                            ),
                        ),
                    ),
            )
    }
}
