//! `UsageOverview.tsx`: a big number, a segment bar and its legend.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ElementId, FontWeight, Hsla, IntoElement,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::{
    theme::{ActiveTheme as _, font, text},
    util::ease::out_quint_ui,
};

const MIN_SHARE: f32 = 0.015;

#[derive(Clone, Debug)]
pub struct UsageSegment {
    pub key: SharedString,
    pub value: f64,
    /// Color of the bar segment and its legend dot.
    pub color: Hsla,
    /// Segments without one stay out of the legend.
    pub label: Option<SharedString>,
}

/// Flex weight of each segment; tiny non-zero values keep a sliver.
fn shares(segments: &[UsageSegment]) -> Vec<f32> {
    let total: f64 = segments.iter().map(|segment| segment.value).sum();
    segments
        .iter()
        .map(|segment| {
            if total > 0. && segment.value > 0. {
                ((segment.value / total) as f32).max(MIN_SHARE)
            } else {
                0.
            }
        })
        .collect()
}

#[derive(Default)]
struct BarState {
    from: Vec<f32>,
    to: Vec<f32>,
    changes: usize,
}

/// Segments sized by their share, moving as the values change.
#[derive(IntoElement)]
pub struct SegmentBar {
    id: ElementId,
    segments: Vec<UsageSegment>,
}

impl SegmentBar {
    pub fn new(id: impl Into<ElementId>, segments: Vec<UsageSegment>) -> Self {
        Self {
            id: id.into(),
            segments,
        }
    }
}

impl RenderOnce for SegmentBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let grow = shares(&self.segments);
        let state = window.use_keyed_state(self.id, cx, |_, _| BarState {
            from: grow.clone(),
            to: grow.clone(),
            changes: 0,
        });
        if state.read(cx).to != grow {
            state.update(cx, |state, _| {
                state.from = std::mem::replace(&mut state.to, grow);
                state.changes += 1;
            });
        }
        let state = state.read(cx);
        let (from, to, changes) = (state.from.clone(), state.to.clone(), state.changes);
        let empty = to.iter().all(|share| *share == 0.);
        let fill = cx.colors().fill;
        let segments = self.segments;
        let draw = move |progress: f32| {
            let bar = div().flex().w_full().h(px(8.)).gap(px(3.));
            if empty {
                return bar.child(div().h_full().flex_1().rounded_full().bg(fill));
            }
            bar.children(
                segments
                    .iter()
                    .zip(&to)
                    .enumerate()
                    .map(|(i, (segment, to))| {
                        let start = from.get(i).copied().unwrap_or(0.);
                        let now = start + (to - start) * progress;
                        let mut piece = div()
                            .h_full()
                            .flex_basis(px(0.))
                            .rounded_full()
                            .bg(segment.color);
                        piece.style().flex_grow = Some(now);
                        piece.opacity(if now > 0. { 1. } else { 0. })
                    }),
            )
        };
        div().w_full().with_animation(
            ("segment-bar", changes),
            Animation::new(Duration::from_millis(700)).with_easing(out_quint_ui()),
            move |holder, delta| holder.child(draw(delta)),
        )
    }
}

/// The storage summary: number and unit, a note on the right, the bar, the legend.
#[derive(IntoElement)]
pub struct UsageOverview {
    id: ElementId,
    value: SharedString,
    unit: Option<SharedString>,
    meta: Option<AnyElement>,
    segments: Vec<UsageSegment>,
}

impl UsageOverview {
    pub fn new(
        id: impl Into<ElementId>,
        value: impl Into<SharedString>,
        segments: Vec<UsageSegment>,
    ) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            unit: None,
            meta: None,
            segments,
        }
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    pub fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta = Some(meta.into_any_element());
        self
    }
}

impl RenderOnce for UsageOverview {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors().clone();
        let legend: Vec<_> = self
            .segments
            .iter()
            .filter_map(|segment| segment.label.clone().map(|label| (segment.color, label)))
            .collect();
        div()
            .flex()
            .flex_col()
            .px(px(2.))
            .pt(px(4.))
            .font_family(font::SANS)
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(5.))
                            .child(
                                div()
                                    .font_family(font::DISPLAY)
                                    .text_size(px(36.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(relative(1.))
                                    .text_color(colors.text_primary)
                                    .child(self.value),
                            )
                            .children(self.unit.map(|unit| {
                                div()
                                    .text_size(text::TITLE)
                                    .line_height(relative(1.2))
                                    .text_color(colors.text_tertiary)
                                    .child(unit)
                            })),
                    )
                    .children(self.meta),
            )
            .child(
                div()
                    .mt(px(14.))
                    .child(SegmentBar::new(self.id, self.segments)),
            )
            .when(!legend.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(12.))
                        .flex()
                        .gap(px(20.))
                        .text_size(text::BODY)
                        .text_color(colors.text_tertiary)
                        .children(legend.into_iter().map(|(color, label)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .child(div().size(px(7.)).rounded_full().bg(color))
                                .child(label)
                        })),
                )
            })
    }
}
