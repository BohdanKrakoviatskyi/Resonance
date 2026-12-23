//! Port of `PresetPills.tsx`: a track of preset values with the picked one lifted.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FontWeight, IntoElement, Refineable, RenderOnce, SharedString,
    SpringConfig, StyleRefinement, Window, div, prelude::*, px,
};

use super::{TOOLTIP_DELAY, measure_item, measure_track, sliding_pill, tooltip, use_pill_track};
use crate::theme::{self, ActiveTheme, radius};

/// The height preset of [`PresetPills`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetSize {
    /// 24px pills.
    #[default]
    Sm,
    /// 28px pills.
    Md,
}

type Handler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
type Matcher<T> = Rc<dyn Fn(&T, &T) -> bool>;

/// A radio row of presets. `Styled` methods restyle the track.
#[derive(IntoElement)]
pub struct PresetPills<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<(T, SharedString, Option<SharedString>)>,
    value: T,
    on_change: Option<Handler<T>>,
    is_active: Option<Matcher<T>>,
    size: PresetSize,
    fill: bool,
    disabled: bool,
    style: StyleRefinement,
}

impl<T: Clone + PartialEq + 'static> PresetPills<T> {
    /// A track showing `value`.
    pub fn new(id: impl Into<ElementId>, value: T) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            value,
            on_change: None,
            is_active: None,
            size: PresetSize::default(),
            fill: true,
            disabled: false,
            style: StyleRefinement::default(),
        }
    }

    /// Adds a preset.
    pub fn option(mut self, value: T, label: impl Into<SharedString>) -> Self {
        self.options.push((value, label.into(), None));
        self
    }

    /// Adds a preset with a tooltip.
    pub fn option_titled(
        mut self,
        value: T,
        label: impl Into<SharedString>,
        title: impl Into<SharedString>,
    ) -> Self {
        self.options.push((value, label.into(), Some(title.into())));
        self
    }

    /// Runs when a preset is clicked.
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Replaces equality as the test of which preset is picked: `(option, value)`.
    // a consuming builder setter, like every other `on_*` of this builder
    #[allow(clippy::wrong_self_convention)]
    pub fn is_active(mut self, matcher: impl Fn(&T, &T) -> bool + 'static) -> Self {
        self.is_active = Some(Rc::new(matcher));
        self
    }

    /// Height preset.
    pub fn preset_size(mut self, size: PresetSize) -> Self {
        self.size = size;
        self
    }

    /// `false` sizes each pill to its label instead of sharing the width.
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// Dims the track and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<T: Clone + PartialEq + 'static> Styled for PresetPills<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for PresetPills<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let track = use_pill_track(&self.id, window, cx);
        let colors = cx.colors();
        let (track_corner, track_pad, height, corner, text, pad_x) = match self.size {
            PresetSize::Sm => (radius::CONTROL, 2., 24., px(6.), px(11.), 0.),
            PresetSize::Md => (
                radius::ITEM,
                3.,
                28.,
                radius::CONTROL,
                theme::text::CAPTION,
                12.,
            ),
        };
        let active = self.options.iter().position(|o| match &self.is_active {
            Some(matcher) => matcher(&o.0, &self.value),
            None => o.0 == self.value,
        });
        let pill = sliding_pill(
            &track,
            active,
            SpringConfig::new(450., 32., 1.),
            div().rounded(corner).bg(colors.fill_hover),
            cx,
        );
        let measured = pill.is_some();
        let pills: Vec<AnyElement> = self
            .options
            .into_iter()
            .enumerate()
            .map(|(ix, (value, label, title))| {
                let is_active = active == Some(ix);
                let on_change = self.on_change.clone();
                let primary = colors.text_primary;
                div()
                    .id(("preset", ix))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(height))
                    .px(px(pad_x))
                    .rounded(corner)
                    .whitespace_nowrap()
                    .when(self.fill, |this| this.flex_1().min_w_0())
                    .text_color(if is_active {
                        colors.text_primary
                    } else {
                        colors.text_secondary
                    })
                    .when(is_active && !measured, |this| this.bg(colors.fill_hover))
                    .when(!self.disabled, |this| {
                        this.cursor_pointer()
                            .hover(move |s| s.text_color(primary))
                            .on_click(move |_, window, cx| {
                                if let Some(on_change) = &on_change {
                                    on_change(&value, window, cx);
                                }
                            })
                    })
                    .when_some(title, |this, title| {
                        this.tooltip(tooltip(title))
                            .tooltip_show_delay(TOOLTIP_DELAY)
                    })
                    .child(measure_item(&track, ix))
                    .child(label)
                    .into_any_element()
            })
            .collect();

        let mut bar = div()
            .id(self.id)
            .relative()
            .flex()
            .gap(px(2.))
            .p(px(track_pad))
            .rounded(track_corner)
            .bg(colors.fill)
            .text_size(text)
            .font_weight(FontWeight::SEMIBOLD)
            .map(|bar| {
                if self.fill {
                    bar.w_full()
                } else {
                    bar.flex_shrink_0()
                }
            })
            .when(self.disabled, |bar| bar.opacity(0.5));
        bar.style().refine(&self.style);
        bar.child(measure_track(&track))
            .children(pill)
            .children(pills)
    }
}
