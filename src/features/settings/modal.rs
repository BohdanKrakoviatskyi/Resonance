//! `SettingsModal.tsx`: the sidebar on the canvas and the open tab in its own card.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyView, AppContext as _, Context, Entity, IntoElement, Render,
    ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px, relative, svg,
};

use super::{
    controls,
    fade::faded,
    nav::{TAB_GROUPS, TabId},
    sidebar::Sidebar,
    tabs,
};
use crate::{
    i18n::{self, t},
    state::{Modals, OverlaySettings, YoutubeAuth},
    theme::{self, ActiveTheme, radius},
    ui::{Dialog, DialogHeader, InputSize, TextInput, TextInputEvent, set_toasts_in_settings},
    util::ease,
};

const WIDTH: f32 = 940.;
const HEIGHT: f32 = 720.;
const MASCOT_CLICKS: usize = 5;
const MASCOT_CLICK_GAP: Duration = Duration::from_millis(600);

/// The settings window, shown while `Modals::settings_open`.
pub struct SettingsModal {
    open: bool,
    /// Chosen at the first opening and kept afterwards.
    active: Option<TabId>,
    /// The page of the active tab; dropped on a switch, so tabs start fresh.
    page: Option<AnyView>,
    switches: usize,
    scroll: [ScrollHandle; 10],
    nav_scroll: ScrollHandle,
    search: Entity<TextInput>,
    query: String,
    has_query: Rc<Cell<bool>>,
    locale: &'static str,
    overlay_clicks: (usize, Option<Instant>),
    _subscriptions: [Subscription; 3],
}

impl SettingsModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let has_query = Rc::new(Cell::new(false));
        let shown = has_query.clone();
        let modal = cx.weak_entity();
        let search = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("settings.search_placeholder"))
                .input_size(InputSize::Sm)
                .prefix(|_, cx| {
                    svg()
                        .path("icons/mingcute/search2-line.svg")
                        .size(px(14.))
                        .text_color(cx.colors().text_tertiary)
                        .into_any_element()
                })
                .suffix(move |_, cx| {
                    if !shown.get() {
                        return div().into_any_element();
                    }
                    let colors = cx.colors();
                    let (rest, hover) = (colors.text_tertiary, colors.text_primary);
                    let modal = modal.clone();
                    div()
                        .id("settings-search-clear")
                        .group("settings-search-clear")
                        .cursor_pointer()
                        .child(
                            svg()
                                .path("icons/mingcute/close-circle-fill.svg")
                                .size(px(14.))
                                .text_color(rest)
                                .group_hover("settings-search-clear", move |style| {
                                    style.text_color(hover)
                                }),
                        )
                        .on_click(move |_, window, cx| {
                            let _ = modal.update(cx, |this, cx| {
                                this.search.update(cx, |search, cx| search.set_text("", cx));
                                this.set_query(String::new(), window, cx);
                            });
                        })
                        .into_any_element()
                })
                .gap(px(8.))
        });
        let subscriptions = [
            cx.observe_in(&Modals::global(cx), window, |this, _, window, cx| {
                this.sync(window, cx)
            }),
            cx.observe(&YoutubeAuth::global(cx), |_, _, cx| cx.notify()),
            cx.subscribe_in(&search, window, |this, _, event, window, cx| {
                if let TextInputEvent::Change(text) = event {
                    this.set_query(text.clone(), window, cx);
                }
            }),
        ];
        let mut this = Self {
            open: false,
            active: None,
            page: None,
            switches: 0,
            scroll: Default::default(),
            nav_scroll: ScrollHandle::new(),
            search,
            query: String::new(),
            has_query,
            locale: i18n::locale(),
            overlay_clicks: (0, None),
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = Modals::global(cx).read(cx).settings_open;
        if open == self.open {
            return;
        }
        self.open = open;
        set_toasts_in_settings(cx, open);
        if open {
            let signed_in = YoutubeAuth::global(cx).read(cx).is_signed_in();
            let tab = *self.active.get_or_insert(if signed_in {
                TabId::Account
            } else {
                TabId::Playback
            });
            self.show(tab, window, cx);
        } else {
            self.page = None;
            self.query.clear();
            self.has_query.set(false);
            self.scroll = Default::default();
            self.search.update(cx, |search, cx| search.set_text("", cx));
        }
        cx.notify();
    }

    fn show(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.active = Some(tab);
        self.switches += 1;
        self.page = Some(match tab {
            TabId::Account => cx.new(|cx| tabs::AccountTab::new(window, cx)).into(),
            TabId::Playback => cx.new(|cx| tabs::PlaybackTab::new(window, cx)).into(),
            TabId::Lyrics => cx.new(|cx| tabs::LyricsTab::new(window, cx)).into(),
            TabId::Shortcuts => cx.new(|cx| tabs::ShortcutsTab::new(window, cx)).into(),
            TabId::Overlay => cx.new(|cx| tabs::OverlayTab::new(window, cx)).into(),
            TabId::Discord => cx.new(|cx| tabs::DiscordTab::new(window, cx)).into(),
            TabId::Youtube => cx.new(|cx| tabs::YoutubeTab::new(window, cx)).into(),
            TabId::Appearance => cx.new(|cx| tabs::AppearanceTab::new(window, cx)).into(),
            TabId::Storage => cx.new(|cx| tabs::StorageTab::new(window, cx)).into(),
            TabId::About => cx.new(|cx| tabs::AboutTab::new(window, cx)).into(),
        });
        cx.notify();
    }

    /// A click in the sidebar; five quick ones on the overlay tab unlock the pixel mascot.
    fn select(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if tab == TabId::Overlay {
            let now = Instant::now();
            let (count, at) = self.overlay_clicks;
            let quick = at.is_some_and(|at| now.duration_since(at) < MASCOT_CLICK_GAP);
            let count = if quick { count + 1 } else { 1 };
            self.overlay_clicks = (count % MASCOT_CLICKS, Some(now));
            if count >= MASCOT_CLICKS {
                OverlaySettings::global(cx).update(cx, |overlay, cx| overlay.unlock_mascot(cx));
            }
        } else {
            self.overlay_clicks = (0, None);
        }
        if self.active != Some(tab) {
            self.show(tab, window, cx);
        }
    }

    /// Filters the sidebar and leaves a tab that no longer matches for the first that does.
    fn set_query(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        self.has_query.set(!query.is_empty());
        self.query = query;
        if !self.query.trim().is_empty() && !self.active.is_some_and(|t| t.matches(&self.query)) {
            let first = TAB_GROUPS
                .iter()
                .flat_map(|group| group.1)
                .find(|tab| tab.matches(&self.query));
            if let Some(&tab) = first {
                self.show(tab, window, cx);
            }
        }
        cx.notify();
    }

    fn close_button(cx: &Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        let (rest, hover, fill) = (colors.text_tertiary, colors.text_primary, colors.fill);
        div()
            .id("settings-close")
            .group("settings-close")
            .flex()
            .items_center()
            .justify_center()
            .size(px(30.))
            .mt(px(-2.))
            .mr(px(-6.))
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |style| style.bg(fill))
            .child(
                svg()
                    .path("icons/mingcute/close-line.svg")
                    .size(px(17.))
                    .text_color(rest)
                    .group_hover("settings-close", move |style| style.text_color(hover)),
            )
            .on_click(|_, _, cx| close(cx))
    }
}

fn close(cx: &mut gpui::App) {
    Modals::global(cx).update(cx, |modals, cx| modals.close_settings(cx));
}

impl Render for SettingsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        controls::set_search_query(SharedString::from(self.query.clone()));
        let dialog = Dialog::new("settings-dialog").open(self.open);
        let (true, Some(active), Some(page)) = (self.open, self.active, self.page.clone()) else {
            return dialog;
        };
        if self.locale != i18n::locale() {
            self.locale = i18n::locale();
            self.search.update(cx, |search, cx| {
                search.set_placeholder(t("settings.search_placeholder"), cx)
            });
        }

        let viewport = window.viewport_size();
        let height = px(HEIGHT).min(viewport.height * 0.9);
        let entity = cx.entity();
        let sidebar = Sidebar {
            search: self.search.clone(),
            query: self.query.clone(),
            active,
            scroll: self.nav_scroll.clone(),
        }
        .element(
            move |tab, window, cx| {
                entity.update(cx, |this, cx| this.select(tab, window, cx));
            },
            window,
            cx,
        );

        let colors = cx.colors();
        let surface = if cx.theme().is_dark {
            colors.bg_elevated
        } else {
            colors.bg_surface
        };
        let canvas = colors.bg_canvas;
        let scroll = &self.scroll[active as usize];
        let scroller = div()
            .id(("settings-content", active as usize))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .w_full()
                    .min_h_full()
                    .px(px(20.))
                    .pt(px(2.))
                    .pb(px(20.))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .child(page)
                            .with_animation(
                                ("settings-tab", self.switches),
                                Animation::new(Duration::from_millis(160))
                                    .with_easing(ease::out_quint_ui()),
                                |tab, delta| tab.top(px(6. * (1. - delta))).opacity(delta),
                            ),
                    ),
            );

        let card = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .my(px(8.))
            .mr(px(8.))
            .overflow_hidden()
            .rounded(crate::theme::radius::XL2)
            .rounded_l(crate::theme::radius::CONTROL)
            .bg(surface)
            .child(
                DialogHeader::new(t(active.label_key()))
                    .description(t(active.description_key()))
                    .trailing(Self::close_button(cx))
                    .flex_shrink_0()
                    .px(px(20.))
                    .pt(px(20.))
                    .pb(px(16.)),
            )
            .child(faded(scroller, scroll, surface, (px(8.), px(14.))));

        dialog
            .bare()
            .max_width(px(WIDTH))
            .max_height(height)
            .bg(canvas)
            .on_close(|_, cx| close(cx))
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(height)
                    .font_family(theme::font::SANS)
                    .line_height(relative(1.5))
                    .child(sidebar)
                    .child(card),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use gpui::{AppContext as _, Entity, Keystroke};

    use super::{SettingsModal, TabId, tabs};
    use crate::{
        snapshot::Snapshot,
        state::{Modals, Shortcuts, shortcuts_store::ShortcutScope},
        theme::ThemeMode,
    };

    fn shot(mode: ThemeMode) -> (Snapshot, Entity<SettingsModal>) {
        let modal = Rc::new(RefCell::new(None));
        let held = modal.clone();
        let mut shot = Snapshot::open(1200., 780., mode, move |window, cx| {
            let view = cx.new(|cx| SettingsModal::new(window, cx));
            *held.borrow_mut() = Some(view.clone());
            view
        });
        shot.update(|_, cx| {
            Modals::global(cx).update(cx, |modals, cx| modals.open_settings(cx));
        });
        let modal = modal.borrow().clone().expect("the view was built");
        (shot, modal)
    }

    fn show(shot: &mut Snapshot, modal: &Entity<SettingsModal>, tab: TabId, name: &str) {
        shot.update(|window, cx| {
            modal.update(cx, |modal, cx| modal.select(tab, window, cx));
        });
        shot.settle(Duration::from_millis(900));
        shot.save(name);
    }

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_settings_dark() {
        let (mut shot, modal) = shot(ThemeMode::Dark);
        show(
            &mut shot,
            &modal,
            TabId::Appearance,
            "settings-appearance-dark",
        );
        show(&mut shot, &modal, TabId::Playback, "settings-playback-dark");
        show(
            &mut shot,
            &modal,
            TabId::Shortcuts,
            "settings-shortcuts-dark",
        );
    }

    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_settings_light() {
        let (mut shot, modal) = shot(ThemeMode::Light);
        shot.update(|_, cx| {
            crate::state::set_theme_mode(ThemeMode::Light, gpui::WindowAppearance::Light, cx)
        });
        show(
            &mut shot,
            &modal,
            TabId::Appearance,
            "settings-appearance-light",
        );
        shot.update(|window, cx| {
            modal.update(cx, |modal, cx| {
                modal.set_query("language".into(), window, cx)
            });
        });
        shot.settle(Duration::from_millis(900));
        shot.save("settings-search-light");
    }

    /// Records over the real key dispatch: a conflict, Escape, then a new binding.
    #[test]
    #[ignore = "draws pictures"]
    fn snapshot_settings_recording() {
        let (mut shot, modal) = shot(ThemeMode::Dark);
        shot.update(|window, cx| {
            modal.update(cx, |modal, cx| modal.select(TabId::Shortcuts, window, cx));
        });
        shot.settle(Duration::from_millis(600));
        let tab = shot.update(|_, cx| {
            modal
                .read(cx)
                .page
                .clone()
                .and_then(|page| page.downcast::<tabs::ShortcutsTab>().ok())
                .expect("the shortcuts tab is open")
        });
        let press = |shot: &mut Snapshot, keys: &'static str| {
            shot.update(|window, cx| {
                window.dispatch_keystroke(Keystroke::parse(keys).expect("a keystroke"), cx);
            });
            shot.settle(Duration::from_millis(300));
        };
        let record = |shot: &mut Snapshot| {
            shot.update(|window, cx| {
                tab.update(cx, |tab, cx| {
                    tab.record(ShortcutScope::MainApp, "playPause", window, cx)
                });
            });
            shot.settle(Duration::from_millis(300));
        };
        let bound = |shot: &mut Snapshot| {
            shot.update(|_, cx| {
                Shortcuts::global(cx)
                    .read(cx)
                    .get(ShortcutScope::MainApp, "playPause")
                    .to_owned()
            })
        };
        record(&mut shot);
        press(&mut shot, "m");
        shot.save("settings-recording-conflict");
        assert_eq!(bound(&mut shot), "Space");
        press(&mut shot, "escape");
        assert!(shot.update(|_, cx| Modals::global(cx).read(cx).settings_open));
        record(&mut shot);
        press(&mut shot, "ctrl-p");
        assert_eq!(bound(&mut shot), "Control+P");
        press(&mut shot, "escape");
        assert!(!shot.update(|_, cx| Modals::global(cx).read(cx).settings_open));
    }
}
