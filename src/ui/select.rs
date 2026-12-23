//! Port of `Select.tsx`: a bordered trigger with a list of options under it.

use std::{f32::consts::PI, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    Anchor, Animation, AnimationExt, App, Bounds, ElementId, FontWeight, IntoElement, MouseButton,
    Pixels, Refineable, RenderOnce, SharedString, StyleRefinement, Window, anchored, canvas,
    deferred, div, img, point, prelude::*, px, svg,
};

use super::{
    MENU_PRIORITY, MenuIcon, control_focus, focus_ring, stroke_glyph, sync_layer, use_layer,
};
use crate::theme::{self, ActiveTheme, radius};

/// One choice of a [`Select`] or `MenuSelect`.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectOption<T> {
    /// What `on_change` receives.
    pub value: T,
    /// Visible text.
    pub label: SharedString,
    /// Mark before the label.
    pub icon: Option<MenuIcon>,
}

impl<T> SelectOption<T> {
    /// An option without icon.
    pub fn new(value: T, label: impl Into<SharedString>) -> Self {
        Self {
            value,
            label: label.into(),
            icon: None,
        }
    }

    /// Adds a mark before the label.
    pub fn icon(mut self, icon: MenuIcon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// Which edge of the list lines up with the trigger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectAlign {
    /// `bottom-left`.
    #[default]
    Left,
    /// `bottom-right`.
    Right,
}

struct SelectState {
    open: bool,
    trigger: Bounds<Pixels>,
}

type ChangeHandler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A dropdown choice between options. `Styled` methods restyle the trigger.
#[derive(IntoElement)]
pub struct Select<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<SelectOption<T>>,
    value: T,
    on_change: Option<ChangeHandler<T>>,
    align: SelectAlign,
    placeholder: SharedString,
    disabled: bool,
    transparent: bool,
    style: StyleRefinement,
}

impl<T: Clone + PartialEq + 'static> Select<T> {
    /// A select showing `value`.
    pub fn new(id: impl Into<ElementId>, value: T) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            value,
            on_change: None,
            align: SelectAlign::default(),
            placeholder: "…".into(),
            disabled: false,
            transparent: false,
            style: StyleRefinement::default(),
        }
    }

    /// The choices.
    pub fn options(mut self, options: impl IntoIterator<Item = SelectOption<T>>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    /// Runs when an option is picked.
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Edge the list lines up with.
    pub fn align(mut self, align: SelectAlign) -> Self {
        self.align = align;
        self
    }

    /// Shown when no option matches the value.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Dims the trigger and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `variant="transparent"`.
    pub fn transparent(mut self) -> Self {
        self.transparent = true;
        self
    }
}

impl<T: Clone + PartialEq + 'static> Styled for Select<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn mark(icon: &MenuIcon, color: gpui::Hsla) -> gpui::AnyElement {
    match icon {
        MenuIcon::Svg(path) => svg()
            .path(path.clone())
            .size(px(14.))
            .flex_shrink_0()
            .text_color(color)
            .into_any_element(),
        MenuIcon::Image(path) => img(path.clone())
            .size(px(14.))
            .flex_shrink_0()
            .into_any_element(),
        MenuIcon::Text(text) => div().flex_shrink_0().child(text.clone()).into_any_element(),
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for Select<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| SelectState {
            open: false,
            trigger: Bounds::default(),
        });
        let open = state.read(cx).open && !self.disabled;
        let trigger_bounds = state.read(cx).trigger;
        let focus = control_focus(&self.id, window, cx);
        let close: CloseHandler = {
            let state = state.clone();
            Rc::new(move |_, cx| {
                state.update(cx, |state, cx| {
                    state.open = false;
                    cx.notify();
                })
            })
        };
        let layer = use_layer(
            ElementId::NamedChild(Arc::new(self.id.clone()), "layer".into()),
            window,
            cx,
        );
        sync_layer(&layer, open.then(|| close.clone()), cx);

        let colors = cx.colors().clone();
        let selected = self.options.iter().find(|o| o.value == self.value);
        let label = selected.map_or(self.placeholder.clone(), |o| o.label.clone());
        let selected_icon = selected.and_then(|o| o.icon.clone());
        let (bg, hover_bg) = if self.transparent {
            // no backdrop blur: the elevated fill is denser
            (colors.bg_elevated.opacity(0.9), colors.bg_elevated)
        } else {
            (colors.bg_primary, colors.border_alpha_14)
        };
        let turn = if open { PI } else { 0. };
        let tertiary = colors.text_tertiary;
        let chevron = stroke_glyph(px(12.), 12., 1.5, tertiary, move |path, map| {
            let spin = |x: f32, y: f32| {
                let (sin, cos) = turn.sin_cos();
                let (dx, dy) = (x - 6., y - 6.);
                map(6. + dx * cos - dy * sin, 6. + dx * sin + dy * cos)
            };
            path.move_to(spin(2.5, 4.5));
            path.line_to(spin(6., 8.));
            path.line_to(spin(9.5, 4.5));
        });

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
            .top_0()
            .left_0()
            .size_full()
        };

        let toggle = state.clone();
        let mut trigger = div()
            .id("select-trigger")
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .h(px(36.))
            .px(px(12.))
            .rounded(radius::CONTROL)
            .border_1()
            .border_color(colors.border_primary)
            .bg(bg)
            .text_size(theme::text::BODY)
            .text_color(colors.text_primary);
        trigger.style().refine(&self.style);
        trigger = if self.disabled {
            trigger.opacity(0.5)
        } else {
            trigger
                .cursor_pointer()
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .hover(move |s| s.bg(hover_bg))
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |state, cx| {
                        state.open = !state.open;
                        cx.notify();
                    })
                })
        };
        let trigger = trigger
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .min_w_0()
                    .children(
                        selected_icon
                            .as_ref()
                            .map(|icon| mark(icon, colors.text_primary)),
                    )
                    .child(div().min_w_0().truncate().child(label)),
            )
            .child(chevron)
            .child(measure)
            .children(focus_ring(
                &focus,
                window,
                radius::CONTROL,
                colors.text_primary.opacity(0.7),
            ));

        let menu = open.then(|| {
            let viewport = window.viewport_size();
            let count = self.options.len() as f32;
            let height = px(14. + count * 30. + (count - 1.).max(0.) * 2.);
            let max_height = height.min(viewport.height - px(16.));
            let below = trigger_bounds.bottom() + px(6.);
            let top = if below + max_height > viewport.height {
                trigger_bounds.top() - max_height - px(6.)
            } else {
                below
            };
            let (x, anchor) = match self.align {
                SelectAlign::Left => (trigger_bounds.left(), Anchor::TopLeft),
                SelectAlign::Right => (trigger_bounds.right(), Anchor::TopRight),
            };
            let value = self.value.clone();
            let on_change = self.on_change.clone();
            let rows = self.options.iter().enumerate().map(|(ix, option)| {
                let active = option.value == value;
                let picked = option.value.clone();
                let on_change = on_change.clone();
                let close = close.clone();
                let group: SharedString = "select-option".into();
                div()
                    .id(("select-option", ix))
                    .group(group)
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .w_full()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(radius::CONTROL)
                    .cursor_pointer()
                    .map(|row| {
                        if active {
                            row.bg(colors.border_alpha_14)
                                .text_color(colors.text_primary)
                                .font_weight(FontWeight::MEDIUM)
                        } else {
                            let (bg, text) = (colors.border_alpha_14, colors.text_primary);
                            row.text_color(colors.text_secondary)
                                .hover(move |s| s.bg(bg).text_color(text))
                        }
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(on_change) = &on_change {
                            on_change(&picked, window, cx);
                        }
                        close(window, cx);
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .min_w_0()
                            .children(option.icon.as_ref().map(|icon| {
                                mark(
                                    icon,
                                    if active {
                                        colors.text_primary
                                    } else {
                                        colors.text_secondary
                                    },
                                )
                            }))
                            .child(div().whitespace_nowrap().child(option.label.clone())),
                    )
                    .when(active, |row| {
                        row.child(stroke_glyph(
                            px(12.),
                            12.,
                            1.6,
                            colors.text_primary,
                            |path, map| {
                                path.move_to(map(2., 6.5));
                                path.line_to(map(4.5, 9.));
                                path.line_to(map(10., 3.));
                            },
                        ))
                    })
            });
            let outside = close.clone();
            let list = div()
                .id("select-menu")
                .occlude()
                .flex()
                .flex_col()
                .gap(px(2.))
                .min_w(trigger_bounds.size.width.max(px(150.)))
                .max_w(viewport.width - px(32.))
                .max_h(max_height)
                .overflow_y_scroll()
                .p(px(6.))
                .rounded(radius::CONTROL)
                .border_1()
                .border_color(colors.border_primary)
                .bg(colors.bg_primary)
                .font_family(theme::font::SANS)
                .text_size(theme::text::BODY)
                .on_mouse_down_out(move |event, window, cx| {
                    if !trigger_bounds.contains(&event.position) {
                        outside(window, cx);
                    }
                })
                .children(rows)
                .with_animation(
                    "select-enter",
                    Animation::new(Duration::from_millis(130)).with_easing(gpui::ease_out_quint()),
                    |list, t| list.opacity(t).mt(px(-4. * (1. - t))),
                );
            deferred(
                anchored()
                    .position(point(x, top))
                    .anchor(anchor)
                    .snap_to_window_with_margin(px(8.))
                    .child(list),
            )
            .with_priority(MENU_PRIORITY)
        });

        div().id(self.id).flex().child(trigger).children(menu)
    }
}
