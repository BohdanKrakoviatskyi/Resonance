//! Port of `MenuSelect.tsx`: a filled trigger whose options open as a dropdown menu.

use std::{f32::consts::PI, rc::Rc};

use gpui::{
    App, ElementId, FontWeight, IntoElement, Refineable, RenderOnce, StyleRefinement,
    Transformation, Window, div, img, prelude::*, px, radians, svg,
};

use super::{DropdownMenu, MenuAlign, MenuIcon, MenuItem, MenuSide, SelectOption};
use crate::theme::{self, ActiveTheme};

type ChangeHandler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// A compact select built on [`DropdownMenu`]. `Styled` methods restyle the trigger.
#[derive(IntoElement)]
pub struct MenuSelect<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<SelectOption<T>>,
    value: T,
    on_change: Option<ChangeHandler<T>>,
    side: MenuSide,
    align: MenuAlign,
    disabled: bool,
    style: StyleRefinement,
}

impl<T: Clone + PartialEq + 'static> MenuSelect<T> {
    /// A select showing `value`, opening below and aligned to its end.
    pub fn new(id: impl Into<ElementId>, value: T) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            value,
            on_change: None,
            side: MenuSide::Bottom,
            align: MenuAlign::End,
            disabled: false,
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

    /// Dims the trigger and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<T: Clone + PartialEq + 'static> Styled for MenuSelect<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for MenuSelect<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let open = *state.read(cx) && !self.disabled;
        let colors = cx.colors();
        let selected = self.options.iter().find(|o| o.value == self.value);
        let icon = selected
            .and_then(|o| o.icon.clone())
            .map(|icon| match icon {
                MenuIcon::Svg(path) => svg()
                    .path(path)
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(colors.text_primary)
                    .into_any_element(),
                MenuIcon::Image(path) => img(path).size(px(14.)).flex_shrink_0().into_any_element(),
                MenuIcon::Text(text) => div().flex_shrink_0().child(text).into_any_element(),
            });
        let hover = colors.fill_hover;
        let mut trigger = div()
            .id("menu-select-trigger")
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(34.))
            .min_w_0()
            .pl(px(12.))
            .pr(px(10.))
            .rounded(crate::theme::radius::ITEM)
            .bg(if open { hover } else { colors.fill })
            .text_size(theme::text::BODY)
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.text_primary);
        trigger.style().refine(&self.style);
        trigger = if self.disabled {
            trigger.opacity(0.5)
        } else {
            trigger.cursor_pointer().hover(move |s| s.bg(hover))
        };
        let trigger = trigger
            .children(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(selected.map(|o| o.label.clone()).unwrap_or_default()),
            )
            .child(
                svg()
                    .path("icons/mingcute/down-line.svg")
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(colors.text_tertiary)
                    .with_transformation(Transformation::rotate(radians(if open {
                        PI
                    } else {
                        0.
                    }))),
            );

        if self.disabled {
            return trigger.into_any_element();
        }

        let items = self.options.into_iter().enumerate().map(|(ix, option)| {
            let on_change = self.on_change.clone();
            let picked = option.value.clone();
            MenuItem::new(format!("option-{ix}"), option.label)
                .leading(option.icon)
                .active(option.value == self.value)
                .on_click(move |window, cx| {
                    if let Some(on_change) = &on_change {
                        on_change(&picked, window, cx);
                    }
                })
        });
        DropdownMenu::new(self.id)
            .trigger(trigger)
            .open(open)
            .on_open_change(move |open, _, cx| {
                state.update(cx, |state, cx| {
                    *state = open;
                    cx.notify();
                })
            })
            .side(self.side)
            .align(self.align)
            .match_trigger_width()
            .items(items)
            .into_any_element()
    }
}
