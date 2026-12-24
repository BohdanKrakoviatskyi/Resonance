//! `SidebarLibrary.tsx`: likes, cached and local songs and the playlists, as 40px covers.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, canvas, div, linear_color_stop,
    linear_gradient, prelude::FluentBuilder as _, px, svg, uniform_list,
};

use super::Sidebar;
use crate::{
    i18n::t,
    router::{CollectionKind, Preview, Route, navigate},
    state::{
        CachedTracks, Library, MusicService, SavedKind, Services, SidebarPrefs, YoutubeAuth,
        YoutubeLibrary, sidebar_prefs_store::pinned_first,
    },
    theme::{ActiveTheme as _, radius},
    ui::{
        CoverCollage, CoverImage, DropdownMenu, LibraryCover, LibraryCoverKind, MenuItem,
        TOOLTIP_DELAY, tooltip_box,
    },
};

/// Which shortcut: the key of the original (`likes`, `playlist:<id>`, …).
pub(super) type ItemKey = SharedString;

#[derive(Clone)]
enum Cover {
    Builtin(LibraryCoverKind),
    Art(Vec<String>),
}

#[derive(Clone, PartialEq)]
enum Menu {
    None,
    HideCached,
    HideLocal,
    Pin(String),
}

#[derive(Clone)]
struct Item {
    key: ItemKey,
    title: SharedString,
    route: Route,
    cover: Cover,
    menu: Menu,
    pinned: bool,
    /// RFC 3339; empty for the built-in ones.
    added_at: String,
}

fn builtin(
    key: &'static str,
    title: &str,
    route: Route,
    kind: LibraryCoverKind,
    menu: Menu,
) -> Item {
    Item {
        key: key.into(),
        title: t(title),
        route,
        cover: Cover::Builtin(kind),
        menu,
        pinned: false,
        added_at: String::new(),
    }
}

impl Sidebar {
    /// The shortcuts in the order of the library page.
    fn items(&self, cx: &gpui::App) -> Vec<Item> {
        let prefs = SidebarPrefs::global(cx);
        let prefs = prefs.read(cx);
        let library = Library::global(cx);
        let library = library.read(cx);
        let services = Services::global(cx).read(cx);

        let own = library.playlists().iter().map(|playlist| {
            let custom = playlist
                .cover_path
                .as_ref()
                .map(|path| vec![format!("file://{}", path.display())]);
            let urls = custom.unwrap_or_else(|| {
                playlist
                    .cover_urls()
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            });
            (
                playlist.id.clone(),
                playlist.title.clone(),
                Route::Playlist {
                    id: playlist.id.clone().into(),
                },
                urls,
                if playlist.updated_at.is_empty() {
                    playlist.created_at.clone()
                } else {
                    playlist.updated_at.clone()
                },
            )
        });
        let saved = library
            .saved(SavedKind::Playlist)
            .iter()
            .filter(|saved| {
                library.playlist(&saved.id).is_none() && services.shows(&saved.id, cx)
            })
            .map(|saved| {
                let cover = (!saved.cover_url.is_empty()).then(|| saved.cover_url.clone());
                let route = Route::Collection {
                    kind: CollectionKind::Playlist,
                    id: saved.id.clone().into(),
                    preview: Preview {
                        title: Some(saved.title.clone().into()),
                        subtitle: saved.subtitle.clone().map(Into::into),
                        cover_url: cover.clone().map(Into::into),
                    },
                };
                (
                    saved.id.clone(),
                    saved.title.clone(),
                    route,
                    cover.into_iter().collect(),
                    saved.added_at.clone(),
                )
            });
        let youtube = YoutubeAuth::global(cx);
        let youtube = youtube.read(cx);
        let yt_playlists = if services.current(cx) == MusicService::Youtube
            && youtube.is_signed_in()
            && youtube.preferences().sync_library
        {
            YoutubeLibrary::global(cx)
                .read(cx)
                .playlists()
                .iter()
                .map(|playlist| {
                    let title = if playlist.title.is_empty() {
                        t("common.youtube_playlist").to_string()
                    } else {
                        playlist.title.clone()
                    };
                    let cover = playlist
                        .cover
                        .as_ref()
                        .map(|cover| cover.url.clone())
                        .filter(|url| !url.is_empty());
                    let route = Route::Collection {
                        kind: CollectionKind::Playlist,
                        id: playlist.id.clone().into(),
                        preview: Preview {
                            title: Some(title.clone().into()),
                            subtitle: playlist
                                .artists
                                .first()
                                .map(|artist| artist.name.clone())
                                .map(Into::into),
                            cover_url: cover.clone().map(Into::into),
                        },
                    };
                    (
                        playlist.id.clone(),
                        title,
                        route,
                        cover.into_iter().collect::<Vec<_>>(),
                        String::new(),
                    )
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut playlists: Vec<Item> = own
            .chain(saved)
            .chain(yt_playlists)
            .map(|(id, title, route, urls, added_at)| Item {
                key: format!("playlist:{id}").into(),
                title: title.into(),
                route,
                cover: Cover::Art(urls),
                pinned: prefs.is_pinned(&id),
                menu: Menu::Pin(id),
                added_at,
            })
            .collect();
        // newest first; RFC 3339 of one writer sorts as text
        playlists.sort_by(|a, b| b.added_at.cmp(&a.added_at));
        let playlists = pinned_first(playlists, prefs.pinned_playlist_ids(), |item| {
            item.key.strip_prefix("playlist:").unwrap_or_default()
        });

        let mut items = vec![builtin(
            "likes",
            "library.liked_songs",
            Route::Playlist { id: "likes".into() },
            LibraryCoverKind::Likes,
            Menu::None,
        )];
        if CachedTracks::global(cx).read(cx).visible_online() && prefs.show_cached() {
            items.push(builtin(
                "cached",
                "library.cached.title",
                Route::CachedTracks,
                LibraryCoverKind::Cached,
                Menu::HideCached,
            ));
        }
        if prefs.show_local() {
            items.push(builtin(
                "local",
                "library.local.title",
                Route::LocalTracks,
                LibraryCoverKind::LocalFiles,
                Menu::HideLocal,
            ));
        }
        items.extend(
            playlists
                .into_iter()
                .filter(|item| !prefs.pinned_only() || item.pinned),
        );
        items
    }

    fn shortcut(&self, item: Item, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let group: SharedString = format!("sidebar-{}", item.key).into();
        let cover = match item.cover {
            Cover::Builtin(kind) => LibraryCover::new(kind)
                .radius(radius::CONTROL)
                .into_any_element(),
            Cover::Art(urls) => match urls.len() {
                0 => svg()
                    .path("icons/mingcute/playlist-fill.svg")
                    .size(px(20.))
                    .text_color(colors.border_alpha_33)
                    .into_any_element(),
                1 => CoverImage::new(urls[0].clone())
                    .display_size(px(40.))
                    .radius(radius::CONTROL)
                    .hover_group(group.clone())
                    .into_any_element(),
                _ => CoverCollage::new(urls)
                    .display_size(px(40.))
                    .radius(radius::CONTROL)
                    .hover_group(group.clone())
                    .into_any_element(),
            },
        };
        let (route, key, menu) = (item.route, item.key.clone(), item.menu);
        let menu_open = self.menu.is_some();
        div()
            .relative()
            .flex_none()
            .size(px(40.))
            .child(
                div()
                    .id(item.key)
                    .group(group)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(40.))
                    .overflow_hidden()
                    .rounded(radius::CONTROL)
                    .bg(colors.border_alpha_14)
                    .cursor_pointer()
                    .when(!menu_open, |tile| {
                        tile.tooltip(tooltip_box(item.title, false))
                            .tooltip_show_delay(TOOLTIP_DELAY)
                    })
                    .on_click(move |_, _, cx| navigate(route.clone(), cx))
                    .when(menu != Menu::None, |tile| {
                        tile.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                window.prevent_default();
                                this.menu = Some((key.clone(), event.position));
                                cx.notify();
                            }),
                        )
                    })
                    .child(cover),
            )
            // the canvas ring stands for the circular cutout of the cover
            .when(item.pinned, |tile| {
                tile.child(
                    div()
                        .absolute()
                        .right(px(-6.))
                        .bottom(px(-6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(20.))
                        .rounded_full()
                        .bg(colors.bg_canvas)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(16.))
                                .rounded_full()
                                .bg(colors.text_primary)
                                .child(
                                    svg()
                                        .path("icons/mingcute/pin-fill.svg")
                                        .size(px(10.))
                                        .text_color(colors.bg_primary),
                                ),
                        ),
                )
            })
            .into_any_element()
    }

    /// The entries of the open context menu.
    fn menu_entries(&self, items: &[Item], cx: &gpui::App) -> Vec<MenuItem> {
        let Some((key, _)) = &self.menu else {
            return Vec::new();
        };
        let Some(item) = items.iter().find(|item| item.key == *key) else {
            return Vec::new();
        };
        let hide = || {
            MenuItem::new("hide", t("library.sidebar.hide"))
                .icon("icons/mingcute/eye-close-line.svg")
                .icon_size(px(15.))
        };
        match item.menu.clone() {
            Menu::None => Vec::new(),
            Menu::HideCached => vec![hide().on_click(|_, cx| {
                SidebarPrefs::global(cx).update(cx, |p, cx| p.set_show_cached(false, cx));
            })],
            Menu::HideLocal => vec![hide().on_click(|_, cx| {
                SidebarPrefs::global(cx).update(cx, |p, cx| p.set_show_local(false, cx));
            })],
            Menu::Pin(id) => {
                let pinned = SidebarPrefs::global(cx).read(cx).is_pinned(&id);
                let (label, icon) = if pinned {
                    ("library.sidebar.unpin", "icons/mingcute/pin-line.svg")
                } else {
                    ("library.sidebar.pin", "icons/mingcute/pin-fill.svg")
                };
                vec![
                    MenuItem::new("pin", t(label))
                        .icon(icon)
                        .icon_size(px(15.))
                        .on_click(move |_, cx| {
                            SidebarPrefs::global(cx).update(cx, |p, cx| p.toggle_pin(&id, cx));
                        }),
                ]
            }
        }
    }

    /// The separator, the scrolling column and its context menu.
    pub(super) fn library(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors().clone();
        let items = Rc::new(self.items(cx));
        let entries = self.menu_entries(&items, cx);
        let position = self.menu.as_ref().map(|menu| menu.1);
        let count = items.len();

        // the edges fade only on the side that has more to scroll
        let (offset, max_offset) = {
            let handle = self.scroll.0.borrow();
            (
                handle.base_handle.offset().y,
                handle.base_handle.max_offset().y,
            )
        };
        let scrolled = -offset;
        let top = scrolled > px(0.5);
        let bottom = scrolled < max_offset - px(1.);
        let canvas_color = colors.bg_canvas;
        let fade = move |from_top: bool| {
            let solid = linear_color_stop(canvas_color, 0.);
            let clear = linear_color_stop(canvas_color.opacity(0.), 1.);
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(16.))
                .bg(linear_gradient(
                    if from_top { 180. } else { 0. },
                    solid,
                    clear,
                ))
        };
        // the first frame has no scroll extent yet
        let handle = self.scroll.clone();
        let entity = cx.entity();
        let sidebar = cx.weak_entity();
        let measure = canvas(
            move |_, window, _| {
                let now = handle.0.borrow().base_handle.max_offset().y > px(1.);
                if now && !bottom && !top {
                    window.on_next_frame(move |_, cx| entity.update(cx, |_, cx| cx.notify()));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();

        let rows = {
            let items = items.clone();
            cx.processor(
                move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|ix| items.get(ix).cloned())
                        .map(|item| {
                            div()
                                .flex()
                                .flex_none()
                                .h(px(46.))
                                .items_start()
                                .justify_center()
                                .child(this.shortcut(item, cx))
                                .into_any_element()
                        })
                        .collect::<Vec<_>>()
                },
            )
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .mx_auto()
                    .w(px(26.))
                    .h(px(1.))
                    .bg(colors.border_alpha_14),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(
                        uniform_list("sidebar-library", count, rows)
                            .track_scroll(&self.scroll)
                            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .px(px(6.))
                            .pt(px(12.)),
                    )
                    .when(top, |list| list.child(fade(true).top_0()))
                    .when(bottom, |list| list.child(fade(false).bottom_0()))
                    .child(measure),
            )
            .child(
                DropdownMenu::new("sidebar-menu")
                    .items(entries)
                    .open(position.is_some())
                    .position(position)
                    .on_open_change(move |open, _, cx| {
                        if !open {
                            let _ = sidebar.update(cx, |this, cx| {
                                this.menu = None;
                                cx.notify();
                            });
                        }
                    }),
            )
    }
}
