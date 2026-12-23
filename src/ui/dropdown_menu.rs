//! Port of `DropdownMenu.tsx`: a menu under its trigger, or at a point of the window.

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, Bounds, ElementId, Entity, IntoElement,
    MouseButton, Pixels, Point, RenderOnce, SharedString, Size, Window, anchored, canvas, deferred,
    div, img, point, prelude::*, px, svg,
};

use super::{ScrollableText, sync_layer, use_layer};
use crate::theme::{self, ActiveTheme, radius};

/// Draw priority of menus, above dialogs.
pub(crate) const MENU_PRIORITY: usize = 9000;

const ITEM_HEIGHT: f32 = 30.;
const ITEM_GAP: f32 = 1.;
const PADDING: f32 = 4.;
const EDGE: f32 = 8.;

/// What stands before the label of a menu item or select option.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuIcon {
    /// A monochrome svg asset, colored by the menu.
    Svg(SharedString),
    /// A colored image asset or url.
    Image(SharedString),
    /// A glyph or emoji.
    Text(SharedString),
}

/// One row of a [`DropdownMenu`].
#[derive(Clone)]
pub struct MenuItem {
    /// Stable id.
    pub id: SharedString,
    /// Visible text.
    pub label: SharedString,
    icon: Option<MenuIcon>,
    icon_size: Pixels,
    danger: bool,
    disabled: bool,
    active: bool,
    on_click: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl MenuItem {
    /// A plain item.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            icon_size: px(16.),
            danger: false,
            disabled: false,
            active: false,
            on_click: None,
        }
    }

    /// A monochrome icon.
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
        self.icon = Some(MenuIcon::Svg(path.into()));
        self
    }

    /// Any kind of leading mark.
    pub fn leading(mut self, icon: Option<MenuIcon>) -> Self {
        self.icon = icon;
        self
    }

    /// Side of the icon, 16px by default.
    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = size;
        self
    }

    /// Red, destructive styling.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    /// Dimmed and inert.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Persistent highlight of the selected option.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Runs after the menu closes.
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

/// Which side of the trigger or point the menu opens to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuSide {
    /// Above.
    Top,
    /// Below.
    #[default]
    Bottom,
}

/// Which edge of the menu lines up with the trigger or point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuAlign {
    /// Left edges.
    #[default]
    Start,
    /// Right edges.
    End,
}

/// Vertical placement of a menu of `height` at the anchor `y`: its top and the height it may take.
/// A menu that does not fit below opens upward from `flip_y` when there is more room there, and
/// scrolls.
pub(crate) fn place_menu(
    y: f32,
    flip_y: f32,
    height: f32,
    viewport: f32,
    side: MenuSide,
) -> (f32, f32) {
    let below = viewport - y - EDGE;
    let above = flip_y - 2. * EDGE;
    let (mut top, max) = match side {
        MenuSide::Bottom if height > below && above > below => {
            let max = height.min(above);
            (flip_y - max - EDGE, max)
        }
        MenuSide::Bottom => (y, height.min(below)),
        MenuSide::Top if height > above + EDGE => (EDGE, above + EDGE),
        MenuSide::Top => (y - height, height),
    };
    if top < EDGE {
        top = EDGE;
    }
    (top, max.max(ITEM_HEIGHT))
}

struct MenuState {
    open: bool,
    trigger: Bounds<Pixels>,
}

type OpenHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A popup list of actions. Controlled with `open`/`on_open_change`, or left to itself.
#[derive(IntoElement)]
pub struct DropdownMenu {
    id: ElementId,
    trigger: Option<AnyElement>,
    items: Vec<MenuItem>,
    open: Option<bool>,
    on_open_change: Option<OpenHandler>,
    position: Option<Point<Pixels>>,
    side: MenuSide,
    align: MenuAlign,
    match_trigger_width: bool,
}

impl DropdownMenu {
    /// A closed menu without trigger.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            trigger: None,
            items: Vec::new(),
            open: None,
            on_open_change: None,
            position: None,
            side: MenuSide::default(),
            align: MenuAlign::default(),
            match_trigger_width: false,
        }
    }

    /// The element that toggles the menu.
    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    /// The rows.
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Takes over the open state.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Told when the menu wants to open or close.
    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(handler));
        self
    }

    /// Opens at a point of the window (context menus) instead of by the trigger.
    pub fn position(mut self, position: Option<Point<Pixels>>) -> Self {
        self.position = position;
        self
    }

    /// Above or below.
    pub fn side(mut self, side: MenuSide) -> Self {
        self.side = side;
        self
    }

    /// Start or end edge.
    pub fn align(mut self, align: MenuAlign) -> Self {
        self.align = align;
        self
    }

    /// Makes the menu exactly as wide as its trigger.
    pub fn match_trigger_width(mut self) -> Self {
        self.match_trigger_width = true;
        self
    }
}

fn set_open(
    state: &Entity<MenuState>,
    controlled: bool,
    handler: &Option<OpenHandler>,
    open: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if !controlled {
        state.update(cx, |state, cx| {
            state.open = open;
            cx.notify();
        });
    }
    if let Some(handler) = handler {
        handler(open, window, cx);
    }
}

fn leading(item: &MenuItem, color: gpui::Hsla, hover: gpui::Hsla) -> Option<AnyElement> {
    Some(match item.icon.clone()? {
        MenuIcon::Svg(path) => svg()
            .path(path)
            .size(item.icon_size)
            .flex_shrink_0()
            .text_color(color)
            .group_hover("menu-item", move |s| s.text_color(hover))
            .into_any_element(),
        MenuIcon::Image(path) => img(path)
            .size(item.icon_size)
            .flex_shrink_0()
            .into_any_element(),
        MenuIcon::Text(text) => div()
            .flex_shrink_0()
            .text_size(theme::text::TITLE)
            .child(text)
            .into_any_element(),
    })
}

impl RenderOnce for DropdownMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| MenuState {
            open: false,
            trigger: Bounds::default(),
        });
        let controlled = self.open.is_some();
        let open = self.open.unwrap_or(state.read(cx).open);
        let trigger_bounds = state.read(cx).trigger;
        let handler = self.on_open_change;

        let layer = use_layer(
            ElementId::NamedChild(Arc::new(self.id.clone()), "layer".into()),
            window,
            cx,
        );
        let close: Rc<dyn Fn(&mut Window, &mut App)> = {
            let (state, handler) = (state.clone(), handler.clone());
            Rc::new(move |window, cx| set_open(&state, controlled, &handler, false, window, cx))
        };
        sync_layer(&layer, open.then(|| close.clone()), cx);

        let menu = open.then(|| {
            let viewport: Size<Pixels> = window.viewport_size();
            let count = self.items.len() as f32;
            let height = 2. * PADDING + count * ITEM_HEIGHT + (count - 1.).max(0.) * ITEM_GAP;
            let anchor_point = self.position.unwrap_or_else(|| {
                let x = match self.align {
                    MenuAlign::Start => trigger_bounds.left(),
                    MenuAlign::End => trigger_bounds.right(),
                };
                let y = match self.side {
                    MenuSide::Top => trigger_bounds.top() - px(4.),
                    MenuSide::Bottom => trigger_bounds.bottom() + px(4.),
                };
                point(x, y)
            });
            // a menu under a trigger flips to the other side of it, not over it
            let flip_y = if self.position.is_none() && self.side == MenuSide::Bottom {
                trigger_bounds.top() + px(EDGE - 4.)
            } else {
                anchor_point.y
            };
            let (top, max_height) = place_menu(
                f32::from(anchor_point.y),
                f32::from(flip_y),
                height,
                f32::from(viewport.height),
                self.side,
            );
            let colors = cx.colors();
            let has_trigger = self.trigger.is_some();
            let outside = close.clone();
            let width = self
                .match_trigger_width
                .then_some(trigger_bounds.size.width);
            let match_width = self.match_trigger_width;
            let slide = if self.side == MenuSide::Top { 2. } else { -2. };

            let rows = self.items.into_iter().map(|item| {
                let close = close.clone();
                let (text, hover_bg, icon_color, icon_hover) = if item.danger {
                    let red: gpui::Hsla = gpui::rgb(0xf87171).into();
                    let tint: gpui::Hsla = gpui::rgba(0xef44441a).into();
                    (red, tint, red, red)
                } else {
                    (
                        colors.text_primary,
                        colors.fill,
                        colors.text_secondary,
                        colors.text_primary,
                    )
                };
                let icon = leading(&item, icon_color, icon_hover);
                let label = if match_width {
                    ScrollableText::new(
                        SharedString::from(format!("menu-label-{}", item.id)),
                        item.label.clone(),
                    )
                    .fade_color(colors.bg_panel)
                    .flex_1()
                    .min_w_0()
                    .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .whitespace_nowrap()
                        .child(item.label.clone())
                        .into_any_element()
                };
                let handler = item.on_click.clone();
                div()
                    .id(ElementId::Name(item.id.clone()))
                    .group("menu-item")
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.))
                    .w_full()
                    .h(px(ITEM_HEIGHT))
                    .px(px(9.))
                    .rounded(radius::CONTROL)
                    .text_size(theme::text::BODY)
                    .text_color(text)
                    .when(item.active, |row| row.bg(colors.fill))
                    .map(|row| {
                        if item.disabled {
                            row.opacity(0.4)
                        } else {
                            row.cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    close(window, cx);
                                    if let Some(handler) = &handler {
                                        handler(window, cx);
                                    }
                                })
                        }
                    })
                    .children(icon)
                    .child(label)
            });

            let list = div()
                .id("dropdown-menu")
                .occlude()
                .flex()
                .flex_col()
                .gap(px(ITEM_GAP))
                .p(px(PADDING))
                .max_h(px(max_height))
                .overflow_y_scroll()
                .rounded(crate::theme::radius::ITEM)
                // no backdrop blur: the panel color stays solid
                .bg(colors.bg_panel)
                .font_family(theme::font::SANS)
                .map(|list| match width {
                    Some(width) => list.w(width),
                    None => list.min_w(px(160.)),
                })
                .on_mouse_down_out(move |event, window, cx| {
                    // the trigger toggles by itself
                    if !(has_trigger && trigger_bounds.contains(&event.position)) {
                        outside(window, cx);
                    }
                })
                .children(rows)
                .with_animation(
                    "dropdown-enter",
                    Animation::new(Duration::from_millis(100)).with_easing(gpui::ease_out_quint()),
                    move |list, t| list.opacity(t).mt(px(slide * (1. - t))),
                );

            deferred(
                anchored()
                    .position(point(anchor_point.x, px(top)))
                    .anchor(match self.align {
                        MenuAlign::Start => Anchor::TopLeft,
                        MenuAlign::End => Anchor::TopRight,
                    })
                    .snap_to_window_with_margin(px(EDGE))
                    .child(list),
            )
            .with_priority(MENU_PRIORITY)
        });

        let trigger = self.trigger.map(|trigger| {
            let measure = {
                let state = state.clone();
                canvas(
                    move |bounds, _, cx| {
                        state.update(cx, |state, cx| {
                            if state.trigger != bounds {
                                state.trigger = bounds;
                                if state.open {
                                    cx.notify();
                                }
                            }
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full()
            };
            let toggle_state = state.clone();
            let toggle_handler = handler.clone();
            let toggles = self.position.is_none();
            div()
                .id("dropdown-trigger")
                .relative()
                .flex()
                .on_click(move |_, window, cx| {
                    if toggles {
                        cx.stop_propagation();
                        set_open(
                            &toggle_state,
                            controlled,
                            &toggle_handler,
                            !open,
                            window,
                            cx,
                        );
                    }
                })
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(trigger)
                .child(measure)
        });

        div().id(self.id).flex().children(trigger).children(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuSide, place_menu};

    #[test]
    fn menu_stays_below_when_it_fits() {
        assert_eq!(
            place_menu(100., 100., 200., 600., MenuSide::Bottom),
            (100., 200.)
        );
    }

    #[test]
    fn menu_flips_up_and_scrolls() {
        let (top, max) = place_menu(500., 500., 200., 600., MenuSide::Bottom);
        assert_eq!((top, max), (292., 200.));
        let (top, max) = place_menu(300., 300., 900., 600., MenuSide::Bottom);
        assert_eq!((top, max), (300., 292.));
        let (top, max) = place_menu(100., 100., 300., 600., MenuSide::Top);
        assert_eq!((top, max), (8., 92.));
    }
}
