//! Port of `PillTabs.tsx`: tabs with a pill that glides to the active one.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FontWeight, Hsla, IntoElement, Refineable, RenderOnce,
    SharedString, SpringConfig, StyleRefinement, Window, div, prelude::*, px, svg,
};

use super::{measure_item, measure_track, sliding_pill, use_pill_track};
use crate::theme::{self, ActiveTheme};

/// The container style of [`PillTabs`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PillVariant {
    /// Elevated fill.
    Solid,
    /// Light glass.
    Glass,
    /// Dark glass.
    #[default]
    Expressive,
}

/// The height preset of [`PillTabs`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PillSize {
    /// 30px tabs.
    Sm,
    /// 36px tabs.
    #[default]
    Md,
    /// 42px tabs.
    Lg,
}

/// One tab.
#[derive(Clone, Debug)]
pub struct PillTab<T> {
    id: T,
    label: SharedString,
    icon: Option<SharedString>,
    badge: Option<SharedString>,
    disabled: bool,
}

impl<T> PillTab<T> {
    /// A tab with a label.
    pub fn new(id: T, label: impl Into<SharedString>) -> Self {
        Self {
            id,
            label: label.into(),
            icon: None,
            badge: None,
            disabled: false,
        }
    }

    /// A monochrome icon before the label.
    pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// Text after the label, such as a count.
    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// Dims the tab and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

type ChangeHandler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// A tab bar. `Styled` methods restyle the container.
#[derive(IntoElement)]
pub struct PillTabs<T: Clone + PartialEq + 'static> {
    id: ElementId,
    tabs: Vec<PillTab<T>>,
    active: T,
    variant: PillVariant,
    size: PillSize,
    style: StyleRefinement,
    on_change: Option<ChangeHandler<T>>,
}

impl<T: Clone + PartialEq + 'static> PillTabs<T> {
    /// A bar with `active` selected.
    pub fn new(id: impl Into<ElementId>, active: T) -> Self {
        Self {
            id: id.into(),
            tabs: Vec::new(),
            active,
            variant: PillVariant::default(),
            size: PillSize::default(),
            style: StyleRefinement::default(),
            on_change: None,
        }
    }

    /// Adds a tab.
    pub fn tab(mut self, tab: PillTab<T>) -> Self {
        self.tabs.push(tab);
        self
    }

    /// Container style.
    pub fn variant(mut self, variant: PillVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Height preset.
    pub fn pill_size(mut self, size: PillSize) -> Self {
        self.size = size;
        self
    }

    /// Runs when a tab is clicked.
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl<T: Clone + PartialEq + 'static> Styled for PillTabs<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for PillTabs<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let track = use_pill_track(&self.id, window, cx);
        let dark = cx.theme().is_dark;
        let colors = cx.colors();
        let (height, pad_x, text, gap, corner) = match self.size {
            PillSize::Sm => (30., 12., theme::text::CAPTION, 6., 10.),
            PillSize::Md => (36., 16., theme::text::BODY, 8., 12.),
            PillSize::Lg => (42., 20., theme::text::LABEL, 10., 14.),
        };
        let pad = if self.size == PillSize::Sm { 3. } else { 4. };
        let indicator: Hsla = gpui::rgb(if dark { 0xb4c5ff } else { 0xadc6ff }).into();
        let active_text: Hsla = if dark {
            gpui::rgb(0x0b101b).into()
        } else {
            theme::black(1.)
        };
        let (idle_text, hover_text) = if dark {
            (theme::white(0.5), theme::white(0.9))
        } else {
            (colors.text_secondary, colors.text_primary)
        };

        let active = self.tabs.iter().position(|t| t.id == self.active);
        let pill = sliding_pill(
            &track,
            active,
            SpringConfig::new(450., 32., 0.8),
            div()
                .rounded(px(corner))
                .bg(indicator)
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::rgba(0xb4c6ff40).into(),
                    offset: gpui::point(px(0.), px(2.)),
                    blur_radius: px(12.),
                    spread_radius: px(0.),
                    inset: false,
                }]),
            cx,
        );
        let measured = pill.is_some();

        let tabs: Vec<AnyElement> = self
            .tabs
            .into_iter()
            .enumerate()
            .map(|(ix, tab)| {
                let is_active = active == Some(ix);
                let color = if is_active { active_text } else { idle_text };
                let hover = if is_active { active_text } else { hover_text };
                let on_change = self.on_change.clone();
                let value = tab.id;
                let group: SharedString = "pill-tab".into();
                div()
                    .id(("pill-tab", ix))
                    .group(group.clone())
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(gap))
                    .h(px(height))
                    .px(px(pad_x))
                    .rounded(px(corner))
                    .text_size(text)
                    .line_height(text)
                    .whitespace_nowrap()
                    .font_weight(if is_active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(color)
                    .when(is_active && !measured, |this| this.bg(indicator))
                    .map(|this| {
                        if tab.disabled {
                            this.opacity(0.4)
                        } else {
                            this.cursor_pointer()
                                .hover(move |s| s.text_color(hover))
                                .on_click(move |_, window, cx| {
                                    if let Some(on_change) = &on_change {
                                        on_change(&value, window, cx);
                                    }
                                })
                        }
                    })
                    .child(measure_item(&track, ix))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .children(tab.icon.map(|path| {
                                svg()
                                    .path(path)
                                    .size(px(14.))
                                    .flex_shrink_0()
                                    .text_color(color)
                                    .group_hover(group, move |s| s.text_color(hover))
                            }))
                            .child(tab.label)
                            .children(tab.badge.map(|badge| div().flex_shrink_0().child(badge))),
                    )
                    .into_any_element()
            })
            .collect();

        let mut bar = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .p(px(pad))
            .gap(px(pad))
            .rounded(px(14.));
        // no backdrop blur: the glass tints are a little denser
        bar = match self.variant {
            PillVariant::Solid => bar.bg(colors.bg_elevated),
            PillVariant::Glass => bar
                .bg(if dark {
                    theme::white(0.08)
                } else {
                    theme::black(0.24)
                })
                .border_1()
                .border_color(theme::white(0.08)),
            PillVariant::Expressive => bar
                .bg(theme::black(if dark { 0.35 } else { 0.12 }))
                .border_1()
                .border_color(theme::white(0.05)),
        };
        bar.style().refine(&self.style);
        bar.child(measure_track(&track))
            .children(pill)
            .children(tabs)
    }
}
