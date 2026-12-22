//! `ProfileModules.tsx`, `HiddenModules.tsx` and `useModuleDrag.ts`: the two columns, the hidden
//! section and dragging between them.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, DragMoveEvent, Empty, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, StatefulInteractiveElement as _, Styled as _, Task, anchored, canvas, deferred, div,
    prelude::FluentBuilder as _, px, svg,
};

use super::{
    data::{self, MODULES},
    layout::{
        DragTarget, MODULE_COLUMNS, ModuleLayout, PointerOver, Rect, find_drag_target, is_hidden,
        reconcile, toggled,
    },
    modal::{ProfileModal, card_surface},
};
use crate::{
    i18n::t,
    state::{Profile, profile::ProfileRange},
    theme::{self, ActiveTheme as _, font, radius, text},
    ui::{DropdownMenu, MenuItem},
};

const HOVER_DELAY: Duration = Duration::from_millis(90);

const RANGES: [(ProfileRange, &str); 3] = [
    (ProfileRange::Week, "profile.menu.range_week"),
    (ProfileRange::Month, "profile.menu.range_month"),
    (ProfileRange::All, "profile.menu.range_all"),
];

/// Where the cards were drawn last, for the drag targets.
#[derive(Default)]
pub(super) struct Zones {
    cards: Vec<(String, Rect)>,
    grid: Rect,
    hidden: Option<Rect>,
}

/// A module in the person's hand.
pub(super) struct Drag {
    key: String,
    /// Where in the card it was taken hold of.
    grab: Point<Pixels>,
    pointer: Point<Pixels>,
    start: ModuleLayout,
    swapped_with: Option<String>,
    hovered: Option<String>,
    pending: Option<(DragTarget, Task<()>)>,
}

/// The value GPUI carries for a dragged module.
struct DraggedModule(String);

fn rect(bounds: Bounds<Pixels>) -> Rect {
    Rect {
        left: f32::from(bounds.left()),
        top: f32::from(bounds.top()),
        right: f32::from(bounds.right()),
        bottom: f32::from(bounds.bottom()),
    }
}

/// An invisible layer that reports where its parent was drawn.
fn record(zones: Rc<RefCell<Zones>>, write: impl FnOnce(&mut Zones, Rect) + 'static) -> AnyElement {
    canvas(
        move |bounds, _, _| write(&mut zones.borrow_mut(), rect(bounds)),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

impl ProfileModal {
    /// The layout on screen.
    pub(super) fn layout(&self, cx: &App) -> ModuleLayout {
        self.shown_layout
            .clone()
            .unwrap_or_else(|| self.saved_layout(cx))
    }

    fn saved_layout(&self, cx: &App) -> ModuleLayout {
        reconcile(&Profile::global(cx).read(cx).layout, &MODULES)
    }

    fn begin_drag(&mut self, key: &str, grab: Point<Pixels>, cx: &mut Context<Self>) {
        self.card_menu = None;
        self.track_menu = None;
        self.drag = Some(Drag {
            key: key.to_owned(),
            grab,
            pointer: Point::default(),
            start: self.layout(cx),
            swapped_with: None,
            hovered: None,
            pending: None,
        });
        cx.notify();
    }

    fn drag_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let current = self.layout(cx);
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.pointer = position;
        let target = {
            let zones = self.zones.borrow();
            find_drag_target(&PointerOver {
                dragged: &drag.key,
                x: f32::from(position.x),
                y: f32::from(position.y),
                start: &drag.start,
                current: &current,
                swapped_with: drag.swapped_with.as_deref(),
                cards: &zones.cards,
                grid: zones.grid,
                hidden_zone: zones.hidden,
            })
        };
        let id = target.as_ref().map(|target| target.id.clone());
        if id != drag.hovered {
            drag.hovered = id;
            drag.pending = target.map(|target| {
                let timer = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(HOVER_DELAY).await;
                    this.update(cx, |this, cx| this.apply_pending(cx)).ok();
                });
                (target, timer)
            });
        }
        cx.notify();
    }

    fn apply_pending(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if let Some((target, _)) = drag.pending.take() {
            drag.swapped_with = target.swapped_with;
            self.shown_layout = Some(target.layout);
            cx.notify();
        }
    }

    /// Commits the order once GPUI's drag has ended.
    pub(super) fn settle_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_none() || cx.has_active_drag() {
            return;
        }
        self.apply_pending(cx);
        self.drag = None;
        cx.defer_in_view(|this, cx| {
            if let Some(next) = this.shown_layout.take() {
                this.apply_layout(next, cx);
            }
        });
    }

    /// Saves new columns. A module that needs a pick waits where it was put while its picker is
    /// open.
    pub(super) fn apply_layout(&mut self, next: ModuleLayout, cx: &mut Context<Self>) {
        let before = self.saved_layout(cx);
        let unset = MODULES.iter().find(|key| {
            data::is_configurable(key)
                && self.data.is_empty(key)
                && is_hidden(&before, key)
                && !is_hidden(&next, key)
        });
        match unset {
            Some(key) => {
                self.awaiting = Some(((*key).to_owned(), before));
                self.shown_layout = Some(next);
                self.open_picker(key, cx);
            }
            None => {
                self.shown_layout = None;
                Profile::global(cx).update(cx, |profile, cx| profile.set_layout(next, cx));
            }
        }
        cx.notify();
    }

    /// Moves a module between the profile and the hidden section.
    fn toggle_hidden(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(next) = toggled(&self.layout(cx), key) {
            self.apply_layout(next, cx);
        }
    }

    fn card(
        &mut self,
        key: &str,
        width: f32,
        editable: bool,
        hidden: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dragged = self.drag.as_ref().is_some_and(|drag| drag.key == key);
        // a live card with nothing to show leaves the profile; the hidden section keeps it
        let Some(content) = self.module(key, width, !hidden && !dragged, editable, cx) else {
            self.zones.borrow_mut().cards.retain(|(k, _)| k != key);
            return None;
        };
        let can_drag = editable && (!self.data.is_empty(key) || data::is_configurable(key));
        let zones = self.zones.clone();
        let owned = key.to_owned();
        let recorder = record(zones, move |zones, rect| {
            match zones.cards.iter_mut().find(|(k, _)| *k == owned) {
                Some(entry) => entry.1 = rect,
                None => zones.cards.push((owned, rect)),
            }
        });
        let drag_key = key.to_owned();
        let menu_key = key.to_owned();
        let view = cx.weak_entity();
        Some(
            div()
                .id(gpui::SharedString::from(format!("module-{key}")))
                .relative()
                .rounded(radius::ITEM)
                .when(hidden && !dragged, |card| card.opacity(0.6))
                .when(dragged, |card| card.opacity(0.))
                .child(content)
                .child(recorder)
                .when(editable, |card| {
                    card.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.track_menu = None;
                            this.card_menu = Some((menu_key.clone(), event.position));
                            cx.notify();
                        }),
                    )
                })
                .when(can_drag, |card| {
                    card.cursor_grab().on_drag(
                        DraggedModule(drag_key),
                        move |dragged, offset, _, cx| {
                            view.update(cx, |this, cx| this.begin_drag(&dragged.0, offset, cx))
                                .ok();
                            cx.new(|_| Empty)
                        },
                    )
                })
                .into_any_element(),
        )
    }

    /// The card under the pointer, above everything.
    pub(super) fn floating_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drag = self.drag.as_ref()?;
        if drag.pointer == Point::default() {
            return None;
        }
        let (key, position) = (drag.key.clone(), drag.pointer - drag.grab);
        let width = self
            .zones
            .borrow()
            .cards
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, rect)| rect.right - rect.left)?;
        let content = self.module(&key, width, false, false, cx)?;
        Some(
            deferred(
                anchored().position(position).child(
                    div()
                        .w(px(width))
                        .rounded(radius::ITEM)
                        .bg(if cx.theme().is_dark {
                            card_surface(cx)
                        } else {
                            theme::white(1.)
                        })
                        .shadow(theme::shadow(16., 40., 0.35))
                        .child(content),
                ),
            )
            .with_priority(250)
            .into_any_element(),
        )
    }

    /// The module cards: two columns and, outside the editor, the hidden section.
    pub(super) fn modules(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.colors().clone();
        let editable = self.editor.is_none();
        let dragging = self.drag.is_some();
        let layout = self.layout(cx);
        let inner = self.card_width - 40.;
        let width = (inner - 12.) / 2.;
        let hidden_width = (inner - 26. - 12.) / 2.;

        let columns = |this: &mut Self, from: usize, width: f32, cx: &mut Context<Self>| {
            let mut row = div().flex().items_start().gap(px(12.));
            for column in layout.iter().skip(from).take(MODULE_COLUMNS) {
                let cards: Vec<AnyElement> = column
                    .iter()
                    .filter_map(|key| this.card(key, width, editable, from >= MODULE_COLUMNS, cx))
                    .collect();
                row = row.child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(width))
                        .gap(px(12.))
                        .children(cards),
                );
            }
            row
        };

        let nothing_shown = layout.iter().take(MODULE_COLUMNS).all(Vec::is_empty);
        let shown = columns(self, 0, width, cx);
        let zones = self.zones.clone();
        let grid = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(record(zones, |zones, rect| zones.grid = rect))
            .child(shown)
            .when(editable && nothing_shown, |grid| {
                grid.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .min_h(px(96.))
                        .px(px(24.))
                        .rounded(radius::ITEM)
                        .border_1()
                        .border_dashed()
                        .border_color(if dragging {
                            colors.text_tertiary
                        } else {
                            colors.border_primary
                        })
                        .text_center()
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary)
                        .child(t("profile.shown_empty")),
                )
            });

        let hidden = editable.then(|| {
            let empty = layout.iter().skip(MODULE_COLUMNS).all(Vec::is_empty);
            let zones = self.zones.clone();
            let cards = columns(self, MODULE_COLUMNS, hidden_width, cx);
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(12.))
                .p(px(12.))
                .rounded(radius::ITEM)
                .border_1()
                .border_dashed()
                .border_color(if dragging {
                    colors.text_tertiary
                } else {
                    colors.border_primary
                })
                .child(record(zones, |zones, rect| zones.hidden = Some(rect)))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    svg()
                                        .path("icons/ph/eye-slash.svg")
                                        .size(px(20.))
                                        .flex_none()
                                        .text_color(colors.text_primary.opacity(0.8)),
                                )
                                .child(
                                    div()
                                        .font_family(font::DISPLAY)
                                        .text_size(px(20.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(colors.text_primary.opacity(0.8))
                                        .child(t("profile.hidden_title")),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(text::TITLE)
                                .text_color(colors.text_tertiary)
                                .child(t("profile.hidden_caption")),
                        ),
                )
                .child(if empty {
                    div()
                        .py(px(24.))
                        .text_center()
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary)
                        .child(t("profile.hidden_empty"))
                        .into_any_element()
                } else {
                    cards.into_any_element()
                })
        });
        if !editable {
            self.zones.borrow_mut().hidden = None;
        }

        div()
            .id("profile-modules")
            .flex()
            .flex_col()
            .gap(px(20.))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DraggedModule>, _, cx| {
                    this.drag_moved(event.event.position, cx)
                }),
            )
            .child(grid)
            .children(hidden)
            .into_any_element()
    }

    /// The right-click menus of a module card and of a track.
    pub(super) fn menus(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut menus = Vec::new();
        if let Some((key, position)) = self.card_menu.clone() {
            let view = cx.weak_entity();
            menus.push(
                DropdownMenu::new("profile-card-menu")
                    .trigger(div())
                    .position(Some(position))
                    .open(true)
                    .items(self.card_items(&key, cx))
                    .on_open_change(move |open, _, cx| {
                        if !open {
                            view.update(cx, |this, cx| {
                                this.card_menu = None;
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .into_any_element(),
            );
        }
        if let Some((track, position)) = self.track_menu.clone() {
            let view = cx.weak_entity();
            let items = crate::features::player::song_menu_items(&track, None, cx);
            if !items.is_empty() {
                menus.push(
                    DropdownMenu::new("profile-track-menu")
                        .trigger(div())
                        .position(Some(position))
                        .open(true)
                        .items(items)
                        .on_open_change(move |open, _, cx| {
                            if !open {
                                view.update(cx, |this, cx| {
                                    this.track_menu = None;
                                    cx.notify();
                                })
                                .ok();
                            }
                        })
                        .into_any_element(),
                );
            }
        }
        menus
    }

    fn card_items(&self, key: &str, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let mut items = Vec::new();
        if data::is_ranged(key) {
            for (range, label) in RANGES {
                let active = self.data.range == range;
                let item = MenuItem::new(label, t(label))
                    .active(active)
                    .on_click(move |_, cx| {
                        Profile::global(cx).update(cx, |profile, cx| profile.set_range(range, cx));
                    });
                items.push(if active {
                    item.icon("icons/mingcute/check-line.svg")
                        .icon_size(px(14.))
                } else {
                    item
                });
            }
        }
        if data::is_configurable(key) {
            let playlists = key == data::PINNED;
            let view = cx.weak_entity();
            let owned = key.to_owned();
            items.push(
                MenuItem::new(
                    "pick",
                    t(if playlists {
                        "profile.menu.pick_playlists"
                    } else {
                        "profile.menu.pick_albums"
                    }),
                )
                .icon(if playlists {
                    "icons/mingcute/playlist-line.svg"
                } else {
                    "icons/mingcute/album2-line.svg"
                })
                .icon_size(px(14.))
                .on_click(move |_, cx| {
                    view.update(cx, |this, cx| this.open_picker(&owned, cx))
                        .ok();
                }),
            );
        }
        let hidden = is_hidden(&self.layout(cx), key);
        if !hidden || !self.data.is_empty(key) || data::is_configurable(key) {
            let view = cx.weak_entity();
            let owned = key.to_owned();
            items.push(
                MenuItem::new(
                    "hide",
                    t(if hidden {
                        "profile.menu.show"
                    } else {
                        "profile.menu.hide"
                    }),
                )
                .icon(if hidden {
                    "icons/mingcute/eye-line.svg"
                } else {
                    "icons/mingcute/eye-close-line.svg"
                })
                .icon_size(px(14.))
                .on_click(move |_, cx| {
                    view.update(cx, |this, cx| this.toggle_hidden(&owned, cx))
                        .ok();
                }),
            );
        }
        items
    }
}

/// `cx.defer` that comes back to the view.
trait DeferInView {
    fn defer_in_view(
        &mut self,
        run: impl FnOnce(&mut ProfileModal, &mut Context<ProfileModal>) + 'static,
    );
}

impl DeferInView for Context<'_, ProfileModal> {
    fn defer_in_view(
        &mut self,
        run: impl FnOnce(&mut ProfileModal, &mut Context<ProfileModal>) + 'static,
    ) {
        let view = self.weak_entity();
        App::defer(self, move |cx| {
            view.update(cx, run).ok();
        });
    }
}
