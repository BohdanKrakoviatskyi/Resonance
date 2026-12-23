//! The tiles, rows and empty states of `LibraryGrid.tsx`, `PlaylistCard.tsx`,
//! `CachedSongsCard.tsx` and `LocalFilesCard.tsx`.

use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px, relative,
    svg,
};

use super::{
    LibraryPage, ViewMode,
    empty::empty_state,
    importing::importing_card,
    items::{Item, Kind, Origin},
};
use crate::{
    features::{collection::AlbumCard, library::plural::count_text},
    i18n::t,
    router::{CollectionKind, Preview, Route, navigate},
    state::{
        CachedTracks, Import, LocalTracks, Modals, SavedKind, SidebarPrefs,
        import_store::ImportStatus,
        liked_songs,
        modal_store::{Modal, RemoveLibraryDetail},
    },
    theme::{ActiveTheme as _, radius, text},
    ui::{CoverCollage, CoverImage, LibraryCover, LibraryCoverKind, MenuItem, SourceBadge},
};

const MIN_TILE: f32 = 172.;
const GRID_GAP: f32 = 14.;

/// Columns and tile width of `repeat(auto-fill, minmax(165px, 1fr))` in `width`.
pub(super) fn columns(width: f32) -> (usize, f32) {
    let count = (((width + GRID_GAP) / (MIN_TILE + GRID_GAP)).floor() as usize).max(1);
    let tile = (width - GRID_GAP * (count - 1) as f32) / count as f32;
    (count, tile.max(0.))
}

/// The square picture of a tile.
fn cover_box(width: Pixels, round: bool, content: impl IntoElement, cx: &App) -> Div {
    div()
        .relative()
        .flex_none()
        .size(width)
        .overflow_hidden()
        .rounded(if round { radius::FULL } else { radius::CONTROL })
        .bg(cx.colors().fill_hover)
        .child(content)
}

/// A grid tile: cover, name and a second line.
pub(super) fn tile(
    id: impl Into<ElementId>,
    width: Pixels,
    cover: AnyElement,
    title: SharedString,
    line: AnyElement,
    centered: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = cx.colors();
    div()
        .id(id.into())
        .group("tile")
        .flex()
        .flex_col()
        .gap(px(8.))
        .w(width)
        .cursor_pointer()
        .child(cover)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .when(centered, |text| text.items_center().text_center())
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(text::LABEL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .max_w_full()
                        .min_w_0()
                        .items_center()
                        .gap(px(5.))
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary)
                        .child(line),
                ),
        )
}

/// A list row: 48px picture, name, second line and what stands on the right.
pub(super) fn row(
    id: impl Into<ElementId>,
    cover: AnyElement,
    round: bool,
    title: SharedString,
    line: AnyElement,
    trailing: Option<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let colors = cx.colors();
    let hover = colors.border_alpha_14;
    div()
        .id(id.into())
        .flex()
        .w_full()
        .items_center()
        .justify_between()
        .rounded(radius::CONTROL)
        .p(px(8.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .min_w_0()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .size(px(48.))
                        .overflow_hidden()
                        .rounded(if round { radius::FULL } else { radius::CONTROL })
                        .child(cover),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(text::TITLE)
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_height(relative(1.2))
                                .text_color(colors.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .flex()
                                .min_w_0()
                                .items_center()
                                .gap(px(6.))
                                .text_size(text::BODY)
                                .line_height(relative(1.3))
                                .text_color(colors.text_secondary)
                                .child(line),
                        ),
                ),
        )
        .children(trailing.map(|t| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .ml(px(16.))
                .gap(px(16.))
                .child(t)
        }))
}

fn truncated(text: impl Into<SharedString>) -> AnyElement {
    div()
        .min_w_0()
        .truncate()
        .child(text.into())
        .into_any_element()
}

/// Likes, cached songs and local files.
fn builtin(
    view: ViewMode,
    width: Pixels,
    kind: LibraryCoverKind,
    title: SharedString,
    count: usize,
    route: Route,
    cx: &App,
) -> Stateful<Div> {
    let id = SharedString::from(format!("builtin-{kind:?}"));
    let line = truncated(count_text("common.songs", count));
    let open = move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| {
        navigate(route.clone(), cx);
    };
    match view {
        ViewMode::Grid => {
            let cover = cover_box(
                width,
                false,
                LibraryCover::new(kind).radius(radius::CONTROL),
                cx,
            );
            tile(id, width, cover.into_any_element(), title, line, false, cx)
        }
        ViewMode::List => row(
            id,
            LibraryCover::new(kind)
                .radius(radius::CONTROL)
                .into_any_element(),
            false,
            title,
            line,
            None,
            cx,
        ),
    }
    .on_click(open)
}

fn visibility_item(shown: bool, set: impl Fn(&mut App, bool) + 'static) -> MenuItem {
    MenuItem::new(
        "sidebar-visibility",
        t(if shown {
            "library.sidebar.hide"
        } else {
            "library.sidebar.show"
        }),
    )
    .icon(if shown {
        "icons/mingcute/eye-close-line.svg"
    } else {
        "icons/mingcute/eye-line.svg"
    })
    .on_click(move |_, cx| set(cx, !shown))
}

fn with_menu(
    card: Stateful<Div>,
    items: Vec<MenuItem>,
    cx: &mut Context<LibraryPage>,
) -> AnyElement {
    card.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, event, _, cx| this.open_menu(event, items.clone(), cx)),
    )
    .into_any_element()
}

fn item_menu(item: &Item, cx: &App) -> Vec<MenuItem> {
    if item.origin.is_account() {
        return Vec::new();
    }
    let mut menu = Vec::new();
    if item.origin == Origin::Own {
        let pinned = SidebarPrefs::global(cx).read(cx).is_pinned(&item.id);
        let id = item.id.clone();
        menu.push(
            MenuItem::new(
                "pin",
                t(if pinned {
                    "library.sidebar.unpin"
                } else {
                    "library.sidebar.pin"
                }),
            )
            .icon(if pinned {
                "icons/mingcute/pin-line.svg"
            } else {
                "icons/mingcute/pin-fill.svg"
            })
            .on_click(move |_, cx| {
                SidebarPrefs::global(cx).update(cx, |prefs, cx| prefs.toggle_pin(&id, cx));
            }),
        );
    }
    let detail = RemoveLibraryDetail {
        id: item.id.clone(),
        title: item.title.clone(),
        cover_url: item.cover_url.clone(),
        kind: match item.kind {
            Kind::Album => SavedKind::Album,
            Kind::Artist => SavedKind::Artist,
            Kind::Playlist => SavedKind::Playlist,
        },
        subtitle: Some(item.subtitle.clone()),
        is_owned: Some(item.origin == Origin::Own),
    };
    menu.push(
        MenuItem::new("remove-from-library", t("common.remove_from_library"))
            .icon("icons/lu/lu-trash2.svg")
            .danger(true)
            .on_click(move |_, cx| {
                let detail = detail.clone();
                Modals::global(cx).update(cx, |modals, cx| {
                    modals.show(Modal::RemoveFromLibrary(detail), cx);
                });
            }),
    );
    menu
}

fn route_of(item: &Item) -> Route {
    let id: SharedString = item.id.clone().into();
    let collection = |kind| Route::Collection {
        kind,
        id: id.clone(),
        preview: Preview {
            title: Some(item.title.clone().into()),
            subtitle: Some(item.subtitle.clone().into()),
            cover_url: (!item.cover_url.is_empty()).then(|| item.cover_url.clone().into()),
        },
    };
    match (item.kind, item.origin) {
        (Kind::Playlist, Origin::Own) => Route::Playlist { id },
        (Kind::Playlist, _) => collection(CollectionKind::Playlist),
        (Kind::Album, _) => collection(CollectionKind::Album),
        (Kind::Artist, _) => Route::Artist { id },
    }
}

fn source_badge(item: &Item) -> Option<SourceBadge> {
    match item.origin {
        Origin::Youtube => Some(SourceBadge::new()),
        Origin::SoundCloud => Some(SourceBadge::soundcloud()),
        Origin::Own | Origin::Saved => None,
    }
}

fn badge(item: &Item, cx: &App) -> Option<AnyElement> {
    if let Some(badge) = source_badge(item) {
        return Some(badge.into_any_element());
    }
    (item.kind == Kind::Playlist && SidebarPrefs::global(cx).read(cx).is_pinned(&item.id)).then(
        || {
            svg()
                .path("icons/mingcute/pin-fill.svg")
                .flex_none()
                .size(px(12.))
                .text_color(cx.colors().text_tertiary)
                .into_any_element()
        },
    )
}

/// The collage, the cover or the placeholder, for a picture of side `side`.
fn item_cover(item: &Item, side: Pixels, round: bool, glyph: Pixels, cx: &App) -> AnyElement {
    let corner = if round { side / 2. } else { radius::CONTROL };
    if item.cover_urls.len() >= 2 {
        return CoverCollage::new(
            item.cover_urls
                .iter()
                .map(String::as_str)
                .map(str::to_owned),
        )
        .radius(corner)
        .display_size(side)
        .into_any_element();
    }
    if !item.cover_url.is_empty() {
        return CoverImage::new(item.cover_url.clone())
            .display_size(side)
            .radius(corner)
            .into_any_element();
    }
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path("icons/mingcute/playlist-fill.svg")
                .size(glyph)
                .text_color(cx.colors().border_alpha_33),
        )
        .into_any_element()
}

fn item_tile(item: &Item, width: Pixels, cx: &mut Context<LibraryPage>) -> AnyElement {
    let menu = item_menu(item, cx);
    if item.kind == Kind::Album {
        let mut card = AlbumCard::new(
            CollectionKind::Album,
            item.id.clone(),
            item.title.clone(),
            item.cover_url.clone(),
        )
        .menu_items(menu);
        if !item.subtitle.is_empty() {
            card = card.subtitle(item.subtitle.clone());
        }
        if let Some(count) = item.track_count {
            card = card.track_count(count);
        }
        if let Some(badge) = badge(item, cx) {
            card = card.badge(badge);
        }
        return div().w(width).child(card).into_any_element();
    }
    let ink = cx.colors().text_primary;
    let round = item.kind == Kind::Artist;
    let corner = if round { width / 2. } else { radius::CONTROL };
    let cover = cover_box(
        width,
        round,
        item_cover(item, width, round, px(32.), cx),
        cx,
    )
    // stands for `group-hover:brightness-[1.15]`
    .child(
        div()
            .absolute()
            .inset_0()
            .rounded(corner)
            .group_hover("tile", |s| s.bg(ink.opacity(0.14))),
    );
    let line = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(5.))
        .children(badge(item, cx))
        .child(truncated(item.subtitle.clone()))
        .into_any_element();
    let route = route_of(item);
    let card = tile(
        SharedString::from(format!("item-{}", item.id)),
        width,
        cover.into_any_element(),
        item.title.clone().into(),
        line,
        round,
        cx,
    )
    .on_click(move |_, _, cx| navigate(route.clone(), cx));
    with_menu(card, menu, cx)
}

fn item_row(item: &Item, cx: &mut Context<LibraryPage>) -> AnyElement {
    let colors = cx.colors().clone();
    let menu = item_menu(item, cx);
    let round = item.kind == Kind::Artist;
    let cover = div()
        .size_full()
        .rounded(if round { radius::FULL } else { radius::CONTROL })
        .bg(colors.border_alpha_14)
        .child(item_cover(item, px(48.), round, px(20.), cx))
        .into_any_element();
    let line = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(6.))
        .children(source_badge(item).map(SourceBadge::md))
        .child(truncated(item.subtitle.clone()))
        .into_any_element();
    let count = item.track_count.map(|count| {
        let unit = t(if count == 1 {
            "library.track"
        } else {
            "library.tracks"
        });
        div()
            .text_size(text::LABEL)
            .text_color(colors.text_tertiary)
            .child(SharedString::from(format!("{} {unit}", grouped(count))))
    });
    let more = (!menu.is_empty()).then(|| {
        let items = menu.clone();
        div()
            .id(SharedString::from(format!("more-{}", item.id)))
            .group("row-more")
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .opacity(0.7)
            .hover(|s| s.opacity(1.))
            .child(
                svg()
                    .path("icons/mingcute/more2-fill.svg")
                    .size(px(22.))
                    .text_color(colors.text_primary),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                this.menu = Some((event.position(), items.clone()));
                cx.notify();
            }))
    });
    let trailing = (count.is_some() || more.is_some()).then(|| {
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .children(count)
            .children(more)
            .into_any_element()
    });
    let route = route_of(item);
    let card = row(
        SharedString::from(format!("item-{}", item.id)),
        cover,
        round,
        item.title.clone().into(),
        line,
        trailing,
        cx,
    )
    .on_click(move |_, _, cx| navigate(route.clone(), cx));
    with_menu(card, menu, cx)
}

/// `12,345`.
fn grouped(count: u32) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

impl LibraryPage {
    /// The built-in collections and the importing playlist, before the items.
    fn prepends(&self, width: Pixels, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = self.view;
        let prefs = SidebarPrefs::global(cx);
        let (show_cached, show_local) = {
            let prefs = prefs.read(cx);
            (prefs.show_cached(), prefs.show_local())
        };
        let liked = liked_songs(cx).len();
        let mut nodes = vec![
            builtin(
                view,
                width,
                LibraryCoverKind::Likes,
                t("library.liked_songs"),
                liked,
                Route::Playlist { id: "likes".into() },
                cx,
            )
            .into_any_element(),
        ];
        let cached = CachedTracks::global(cx);
        if cached.read(cx).visible_online() {
            let card = builtin(
                view,
                width,
                LibraryCoverKind::Cached,
                t("library.cached.title"),
                cached.read(cx).items().len(),
                Route::CachedTracks,
                cx,
            );
            let item = visibility_item(show_cached, |cx, show| {
                SidebarPrefs::global(cx).update(cx, |prefs, cx| prefs.set_show_cached(show, cx));
            });
            nodes.push(with_menu(card, vec![item], cx));
        }
        let card = builtin(
            view,
            width,
            LibraryCoverKind::LocalFiles,
            t("library.local.title"),
            LocalTracks::global(cx).read(cx).tracks().len(),
            Route::LocalTracks,
            cx,
        );
        let item = visibility_item(show_local, |cx, show| {
            SidebarPrefs::global(cx).update(cx, |prefs, cx| prefs.set_show_local(show, cx));
        });
        nodes.push(with_menu(card, vec![item], cx));
        let job =
            Import::global(cx).read(cx).job.clone().filter(|job| {
                !matches!(job.status, ImportStatus::Completed | ImportStatus::Failed)
            });
        if let Some(job) = job {
            nodes.push(importing_card(&job, view, width, cx));
        }
        nodes
    }

    pub(super) fn render_items(&self, items: &[Item], cx: &mut Context<Self>) -> AnyElement {
        let measured = if self.width > px(0.) {
            f32::from(self.width)
        } else {
            960.
        };
        let (count, width) = columns(measured);
        let width = px(width);
        let prepends =
            if self.tab.shows_playlists() && self.queries[self.tab.index()].trim().is_empty() {
                self.prepends(width, cx)
            } else {
                Vec::new()
            };
        if items.is_empty() && prepends.is_empty() {
            let searching = !self.queries[self.tab.index()].trim().is_empty();
            return empty_state(self.tab, searching, cx);
        }
        match self.view {
            ViewMode::List => div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .pb(px(24.))
                .mx(px(-8.))
                .children(prepends)
                .children(items.iter().map(|item| item_row(item, cx)))
                .into_any_element(),
            ViewMode::Grid => {
                let mut cells = prepends;
                cells.extend(items.iter().map(|item| item_tile(item, width, cx)));
                let mut grid = div().flex().flex_col().gap(px(GRID_GAP)).pb(px(GRID_GAP));
                let mut cells = cells.into_iter().peekable();
                while cells.peek().is_some() {
                    grid = grid.child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(GRID_GAP))
                            .pb(px(8.))
                            .children(
                                cells
                                    .by_ref()
                                    .take(count)
                                    .map(|cell| div().flex_none().w(width).child(cell)),
                            ),
                    );
                }
                grid.into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_row_and_groups_thousands() {
        assert_eq!(columns(358.), (2, 172.));
        assert_eq!(columns(357.).0, 1);
        assert_eq!(grouped(12_345), "12,345");
        assert_eq!(grouped(999), "999");
    }
}
