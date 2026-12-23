//! Port of `DialogActions.tsx`: the shared title block, action row and action button of dialogs.

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, IntoElement, Refineable, RenderOnce,
    SharedString, StyleRefinement, Window, div, prelude::*, px, svg,
};

use super::{Button, ButtonVariant, ClickHandler, ring_spinner};
use crate::theme::{self, ActiveTheme, radius};

/// Title and description of a dialog, with an optional element on the right.
#[derive(IntoElement)]
pub struct DialogHeader {
    title: SharedString,
    description: Option<SharedString>,
    trailing: Option<AnyElement>,
    style: StyleRefinement,
}

impl DialogHeader {
    /// A header with a title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            trailing: None,
            style: StyleRefinement::default(),
        }
    }

    /// The muted line under the title.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An element kept at the right edge.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }
}

impl Styled for DialogHeader {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for DialogHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let mut header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(theme::text::HEADING)
                            .font_family(theme::font::DISPLAY)
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .line_height(px(32.))
                            .text_color(colors.text_primary)
                            .child(self.title),
                    )
                    .children(self.description.map(|description| {
                        div()
                            .text_size(theme::text::BODY)
                            .line_height(px(18.85))
                            .text_color(colors.text_tertiary)
                            .child(description)
                    })),
            )
            .children(
                self.trailing
                    .map(|trailing| div().flex_shrink_0().child(trailing)),
            );
        header.style().refine(&self.style);
        header
    }
}

/// A row of dialog buttons that wraps when a label would not fit.
#[derive(IntoElement)]
pub struct DialogActions {
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl DialogActions {
    /// An empty row.
    pub fn new() -> Self {
        Self {
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }
}

impl Default for DialogActions {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for DialogActions {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for DialogActions {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for DialogActions {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut row = div().flex().flex_wrap().gap(px(8.)).w_full();
        row.style().refine(&self.style);
        row.children(self.children)
    }
}

/// The role of a [`DialogButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogButtonVariant {
    /// The confirming action.
    Primary,
    /// Cancel and the like.
    #[default]
    Secondary,
    /// A destructive action.
    Danger,
}

/// A full-height button that shares its row with its siblings.
#[derive(IntoElement)]
pub struct DialogButton {
    id: ElementId,
    variant: DialogButtonVariant,
    loading: bool,
    disabled: bool,
    icon: Option<SharedString>,
    style: StyleRefinement,
    on_click: Option<ClickHandler>,
    children: Vec<AnyElement>,
}

impl DialogButton {
    /// A secondary dialog button.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            variant: DialogButtonVariant::default(),
            loading: false,
            disabled: false,
            icon: None,
            style: StyleRefinement::default(),
            on_click: None,
            children: Vec::new(),
        }
    }

    /// Replaces the element id.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Sets the role.
    pub fn variant(mut self, variant: DialogButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// `variant="primary"`.
    pub fn primary(self) -> Self {
        self.variant(DialogButtonVariant::Primary)
    }

    /// `variant="danger"`.
    pub fn danger(self) -> Self {
        self.variant(DialogButtonVariant::Danger)
    }

    /// Shows a spinner next to the label and blocks clicks.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Dims the button and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Adds a text child.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.children.push(label.into().into_any_element());
        self
    }

    /// A monochrome icon before the label.
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// Runs on click.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Styled for DialogButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for DialogButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for DialogButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let (variant, text) = match self.variant {
            DialogButtonVariant::Primary => (ButtonVariant::Primary, colors.btn_primary_text),
            DialogButtonVariant::Secondary => (ButtonVariant::Secondary, colors.text_primary),
            DialogButtonVariant::Danger => (ButtonVariant::Secondary, colors.bg_canvas),
        };
        let mut button = Button::new(self.id.clone())
            .variant(variant)
            .disabled(self.disabled || self.loading)
            .flex_1()
            .h(px(44.))
            .rounded(radius::ITEM)
            .border_0()
            .px(px(16.))
            .text_size(theme::text::LABEL)
            .font_weight(FontWeight::MEDIUM);
        match self.variant {
            DialogButtonVariant::Primary => {}
            DialogButtonVariant::Secondary => {
                button = button
                    .bg(colors.fill)
                    .hover_bg(colors.fill_hover)
                    .text_color(colors.text_primary);
            }
            DialogButtonVariant::Danger => {
                let red = colors.accent_secondary;
                button = button
                    .bg(red)
                    .hover_bg(red.opacity(0.9))
                    .text_color(colors.bg_canvas);
            }
        }
        button.style().refine(&self.style);
        if let Some(on_click) = self.on_click {
            button = button.on_click(move |event, window, cx| on_click(event, window, cx));
        }

        button
            .when(self.loading, |button| {
                button.child(div().opacity(0.7).child(ring_spinner(
                    ElementId::NamedChild(Arc::new(self.id.clone()), "spinner".into()),
                    px(14.),
                    text,
                )))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .py(px(2.))
                    .children(self.icon.map(|path| {
                        svg()
                            .path(path)
                            .size(px(16.))
                            .flex_shrink_0()
                            .text_color(text)
                    }))
                    .children(self.children),
            )
    }
}
