//! `LibraryPage.tsx` with `LibraryTabs`, `LibraryControls` and `LibraryGrid`.

mod cards;
mod empty;
mod importing;
mod items;

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AppContext as _, Context, Entity, IntoElement, MouseDownEvent,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, Styled as _,
    Subscription, Task, Window, canvas, div, prelude::*, px, relative,
};

use self::items::Tab;
pub(super) use self::items::file_url;
use super::search_field::search_field;
use crate::{
    i18n::t,
    models::Release,
    runtime, soundcloud,
    state::{
        AccountLikes, CachedTracks, Import, Library, LocalTracks, Modals, MusicService, Services,
        SidebarPrefs, SoundCloudAuth, YoutubeAuth, YoutubeLibrary, YoutubeStatus,
    },
    storage,
    theme::{ActiveTheme as _, font},
    ui::{
        Button, DropdownMenu, MenuItem, OverlayScrollbar, TextInput, TextInputEvent, hero_button,
        hero_glass, hero_glass_colors,
    },
};

const PAGE_SIZE: usize = 24;
const VIEW_MODE_KEY: &str = "resonance_library_view_mode";
const SEARCH_DELAY: Duration = Duration::from_millis(220);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum ViewMode {
    #[default]
    Grid,
    List,
}

/// The library: playlists, saved releases and the collections of this device.
pub struct LibraryPage {
    tab: Tab,
    queries: [String; 4],
    visible: [usize; 4],
    /// The trimmed, lowercased query the items are filtered by.
    query: String,
    view: ViewMode,
    search: Entity<TextInput>,
    debounce: Option<Task<()>>,
    menu: Option<(Point<Pixels>, Vec<MenuItem>)>,
    soundcloud: Vec<Release>,
    /// Whose playlists `soundcloud` are.
    soundcloud_user: Option<u64>,
    soundcloud_task: Option<Task<()>>,
    scroll: ScrollHandle,
    width: Pixels,
    /// The collected and filtered items, rebuilt only when a store or the query changes.
    items: Option<Vec<items::Item>>,
    _subscriptions: Vec<Subscription>,
}

fn youtube_session(cx: &gpui::App) -> Option<SharedString> {
    let auth = YoutubeAuth::global(cx);
    let auth = auth.read(cx);
    match &auth.status {
        YoutubeStatus::SignedIn(info) if auth.preferences().sync_library => Some(
            format!(
                "{}:{}",
                info.page_id.as_deref().unwrap_or_default(),
                info.name
            )
            .into(),
        ),
        _ => None,
    }
}

impl LibraryPage {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(Tab::All.search_placeholder())
                .bare()
        });
        let subscriptions = vec![
            cx.observe(&Library::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&AccountLikes::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&Services::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&SidebarPrefs::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&CachedTracks::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&LocalTracks::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&Import::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&YoutubeLibrary::global(cx), |this: &mut Self, _, cx| {
                this.items = None;
                cx.notify();
            }),
            cx.observe(&YoutubeAuth::global(cx), |this: &mut Self, _, cx| {
                this.ensure_youtube(cx);
                this.items = None;
                cx.notify();
            }),
            cx.observe(&SoundCloudAuth::global(cx), |this: &mut Self, _, cx| {
                this.load_soundcloud(cx);
                this.items = None;
                cx.notify();
            }),
            cx.subscribe(&search, |this: &mut Self, input, event, cx| match event {
                TextInputEvent::Change(value) => this.set_query(value.clone(), cx),
                TextInputEvent::Escape => {
                    input.update(cx, |input, cx| input.set_text("", cx));
                    this.set_query(String::new(), cx);
                }
                _ => {}
            }),
        ];
        let mut page = Self {
            tab: Tab::All,
            queries: Default::default(),
            visible: [PAGE_SIZE; 4],
            query: String::new(),
            view: storage::load(VIEW_MODE_KEY).unwrap_or_default(),
            search,
            debounce: None,
            menu: None,
            soundcloud: Vec::new(),
            soundcloud_user: None,
            soundcloud_task: None,
            scroll: ScrollHandle::new(),
            width: px(0.),
            items: None,
            _subscriptions: subscriptions,
        };
        page.ensure_youtube(cx);
        page.load_soundcloud(cx);
        page
    }

    /// The account's playlists; a failure leaves them out, as in the original.
    fn ensure_youtube(&mut self, cx: &mut Context<Self>) {
        if youtube_session(cx).is_some() {
            YoutubeLibrary::global(cx).update(cx, |library, cx| {
                library.forgive(cx);
                library.ensure(cx);
            });
        }
    }

    /// The SoundCloud account's own and liked playlists.
    fn load_soundcloud(&mut self, cx: &mut Context<Self>) {
        let user = SoundCloudAuth::global(cx)
            .read(cx)
            .profile()
            .map(|profile| profile.id);
        if user == self.soundcloud_user {
            return;
        }
        AccountLikes::global(cx).update(cx, |likes, cx| likes.ensure(MusicService::SoundCloud, cx));
        self.soundcloud_user = user;
        self.soundcloud.clear();
        self.soundcloud_task = user.map(|_| {
            cx.spawn(async move |this, cx| {
                let mut playlists = match runtime::io(soundcloud::account::playlists()).await {
                    Ok(Ok(playlists)) => playlists,
                    Ok(Err(error)) => return log::warn!("soundcloud playlists: {error}"),
                    Err(error) => return log::warn!("soundcloud playlists: {error}"),
                };
                let shown = playlists.clone();
                let _ = this.update(cx, |this, cx| {
                    this.soundcloud = shown;
                    this.items = None;
                    cx.notify();
                });
                let with_covers = runtime::io(async move {
                    soundcloud::account::find_covers(&mut playlists).await;
                    playlists
                });
                if let Ok(playlists) = with_covers.await {
                    let _ = this.update(cx, |this, cx| {
                        this.soundcloud = playlists;
                        this.items = None;
                        cx.notify();
                    });
                }
            })
        });
    }

    fn set_query(&mut self, value: String, cx: &mut Context<Self>) {
        let index = self.tab.index();
        self.queries[index] = value;
        self.visible[index] = PAGE_SIZE;
        self.apply_query(cx);
        cx.notify();
    }

    fn apply_query(&mut self, cx: &mut Context<Self>) {
        let normalized = self.queries[self.tab.index()].trim().to_lowercase();
        if normalized.is_empty() {
            self.debounce = None;
            self.query = normalized;
            self.items = None;
            return;
        }
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.query = normalized;
                this.items = None;
                cx.notify();
            });
        }));
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.items = None;
        let value = self.queries[tab.index()].clone();
        self.search.update(cx, |input, cx| {
            input.set_text(value, cx);
            input.set_placeholder(tab.search_placeholder(), cx);
        });
        self.apply_query(cx);
        cx.notify();
    }

    fn set_view(&mut self, view: ViewMode, cx: &mut Context<Self>) {
        self.view = view;
        storage::save(VIEW_MODE_KEY, &view);
        cx.notify();
    }

    fn open_menu(&mut self, event: &MouseDownEvent, items: Vec<MenuItem>, cx: &mut Context<Self>) {
        if !items.is_empty() {
            self.menu = Some((event.position, items));
            cx.notify();
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> gpui::Div {
        let (rest, hover) = hero_glass_colors(cx);
        let primary = cx.colors().text_primary;
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(Tab::ALL.into_iter().map(|tab| {
                let button = hero_button(Button::new(("library-tab", tab.index())))
                    .px(px(16.))
                    .label(tab.label())
                    .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)));
                if tab == self.tab {
                    button
                } else {
                    button
                        .secondary()
                        .bg(rest)
                        .hover_bg(hover)
                        .text_color(primary)
                }
            }))
    }

    fn render_controls(&self, cx: &mut Context<Self>) -> gpui::Div {
        let colors = cx.colors().clone();
        let (rest, hover) = hero_glass_colors(cx);
        let page = cx.entity();
        let field = search_field(
            "library-search",
            &self.search,
            hero_glass(cx),
            None,
            ("icons/mingcute/close-line.svg", px(16.)),
            move |_, cx| {
                page.update(cx, |this, cx| {
                    this.search.update(cx, |input, cx| input.set_text("", cx));
                    this.set_query(String::new(), cx);
                });
            },
            cx,
        );
        let view_button = |id: &'static str, mode: ViewMode, on: &str, off: &str| {
            let active = self.view == mode;
            hero_button(Button::new(id))
                .secondary()
                .bg(rest)
                .hover_bg(hover)
                .w(px(52.))
                .px(px(0.))
                .icon(SharedString::from(
                    if active { on } else { off }.to_string(),
                ))
                .text_color(if active {
                    colors.text_primary
                } else {
                    colors.text_tertiary
                })
                .hover_text_color(colors.text_primary)
                .on_click(cx.listener(move |this, _, _, cx| this.set_view(mode, cx)))
        };
        let grid = view_button(
            "library-grid",
            ViewMode::Grid,
            "icons/mingcute/grid-fill.svg",
            "icons/mingcute/grid-line.svg",
        );
        let list = view_button(
            "library-list",
            ViewMode::List,
            "icons/mingcute/list-check-fill.svg",
            "icons/mingcute/list-check-line.svg",
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(field)
            .child(grid)
            .child(list)
            .when(self.tab.shows_playlists(), |controls| {
                controls.child(
                    hero_button(Button::new("library-create"))
                        .px(px(16.))
                        .icon("icons/mingcute/add-line.svg")
                        .label(t("library.create_playlist"))
                        .on_click(|_, _, cx| {
                            Modals::global(cx).update(cx, |modals, cx| {
                                modals.open_create_playlist("", None, None, cx);
                            });
                        }),
                )
            })
    }

    /// Shows 24 more once the end is within 900px.
    fn load_more(&mut self, total: usize, window: &mut Window) {
        let index = self.tab.index();
        if self.visible[index] >= total || self.scroll.bounds().size.height <= px(0.) {
            return;
        }
        let left = self.scroll.max_offset().y + self.scroll.offset().y;
        if left < px(900.) {
            self.visible[index] += PAGE_SIZE;
            window.request_animation_frame();
        }
    }
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let services = Services::global(cx);
        let services = services.read(cx);
        let youtube = YoutubeLibrary::global(cx);
        let youtube = youtube.read(cx);
        let account: &[Release] = match services.current(cx) {
            MusicService::Youtube => {
                if youtube_session(cx).is_some() {
                    youtube.playlists()
                } else {
                    &[]
                }
            }
            MusicService::SoundCloud => &self.soundcloud,
        };
        if self.items.is_none() {
            let mut items = items::collect(
                Library::global(cx).read(cx),
                account,
                self.tab,
                &self.query,
                SidebarPrefs::global(cx).read(cx).pinned_playlist_ids(),
            );
            items.retain(|item| item.origin == items::Origin::Own || services.shows(&item.id, cx));
            self.items = Some(items);
        }
        let total = self.items.as_ref().map_or(0, Vec::len);
        self.load_more(total, window);
        let items = self.items.as_ref().expect("items are cached");
        let visible = &items[..items.len().min(self.visible[self.tab.index()])];
        let content = self.render_items(visible, cx);
        let page = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let width = bounds.size.width;
                if page.read(cx).width != width {
                    let page = page.clone();
                    window.defer(cx, move |_, cx| {
                        page.update(cx, |page, cx| {
                            page.width = width;
                            cx.notify();
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .w_full()
        .h(px(0.));
        let fade: SharedString = format!(
            "library:{}:{}:{:?}",
            self.tab.index(),
            self.query,
            self.view
        )
        .into();
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .px(px(24.))
            .pt(px(24.))
            .child(self.render_tabs(cx))
            .child(self.render_controls(cx));
        let menu = self.menu.clone().map(|(position, items)| {
            let page = cx.entity().downgrade();
            DropdownMenu::new("library-menu")
                .open(true)
                .position(Some(position))
                .items(items)
                .on_open_change(move |open, _, cx| {
                    if !open {
                        let _ = page.update(cx, |page, cx| {
                            page.menu = None;
                            cx.notify();
                        });
                    }
                })
        });
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(font::SANS)
            .line_height(relative(1.5))
            .child(
                div()
                    .id("library-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(header)
                    .child(
                        div().px(px(24.)).pt(px(24.)).child(measure).child(
                            div().child(content).with_animation(
                                gpui::ElementId::Name(fade),
                                Animation::new(Duration::from_millis(120))
                                    .with_easing(gpui::ease_out_quint()),
                                |content, delta| content.opacity(delta),
                            ),
                        ),
                    ),
            )
            .child(OverlayScrollbar::new("library-scrollbar", &self.scroll))
            .children(menu)
    }
}

#[cfg(test)]
mod tests;
