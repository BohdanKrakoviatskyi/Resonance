//! Port of `Panel.tsx`: the two surfaces everything sits on, and the track list panel.

use gpui::{
    AnyElement, App, IntoElement, Refineable, RenderOnce, StyleRefinement, Window, div, prelude::*,
    px,
};

use crate::theme::{ActiveTheme, radius};

/// A glass container (dialogs, popovers) or a quiet filled block inside one.
#[derive(IntoElement)]
pub struct Panel {
    glass: bool,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Panel {
    /// `variant="glass"`.
    pub fn glass() -> Self {
        Self {
            glass: true,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    /// `variant="fill"`, the default of the original.
    pub fn fill() -> Self {
        Self {
            glass: false,
            ..Self::glass()
        }
    }
}

impl Styled for Panel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Panel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Panel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let mut panel = if self.glass {
            // no backdrop blur: the glass is made nearly opaque
            div()
                .rounded(radius::PANEL)
                .bg(colors.surface_glass.opacity(1.).alpha(0.97))
        } else {
            div().rounded(radius::ITEM).bg(colors.fill)
        };
        panel.style().refine(&self.style);
        panel.children(self.children)
    }
}

/// The rounded block of track rows under an entity hero.
#[derive(IntoElement)]
pub struct ListPanel {
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ListPanel {
    /// An empty list panel with the page margins of the original.
    pub fn new() -> Self {
        Self {
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }
}

impl Default for ListPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for ListPanel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ListPanel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ListPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut panel = div()
            .mx(px(24.))
            .mt(px(20.))
            .mb(px(24.))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(crate::theme::radius::XL2)
            .bg(cx.colors().fill_subtle)
            .p(px(4.));
        panel.style().refine(&self.style);
        panel.children(self.children)
    }
}
