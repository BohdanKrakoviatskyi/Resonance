//! Port of `SegmentedControl.tsx`, and the sliding selection pill shared by the tab-like controls.

use std::rc::Rc;

use gpui::{
    AnimationExt, AnyElement, App, Div, ElementId, Entity, FontWeight, IntoElement, Pixels,
    RenderOnce, SharedString, SpringAnimation, SpringConfig, Window, canvas, div, prelude::*, px,
};

use crate::theme::{self, ActiveTheme, radius};

/// Where each option of a track was last laid out, relative to the track.
#[derive(Default)]
pub(crate) struct PillTrack {
    origin: gpui::Point<Pixels>,
    items: Vec<gpui::Bounds<Pixels>>,
}

/// The measurements kept for the control with this id.
pub(crate) fn use_pill_track(
    id: &ElementId,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PillTrack> {
    let key = ElementId::NamedChild(std::sync::Arc::new(id.clone()), "pill".into());
    window.use_keyed_state(key, cx, |_, _| PillTrack::default())
}

/// Child of the track that records where the track starts.
pub(crate) fn measure_track(track: &Entity<PillTrack>) -> impl IntoElement {
    let track = track.clone();
    canvas(
        move |bounds, _, cx| {
            track.update(cx, |track, cx| {
                if track.origin != bounds.origin {
                    track.origin = bounds.origin;
                    cx.notify();
                }
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Child of option `ix` that records where it is.
pub(crate) fn measure_item(track: &Entity<PillTrack>, ix: usize) -> impl IntoElement {
    let track = track.clone();
    canvas(
        move |bounds, _, cx| {
            track.update(cx, |track, cx| {
                if track.items.len() <= ix {
                    track.items.resize(ix + 1, gpui::Bounds::default());
                }
                if track.items[ix] != bounds {
                    track.items[ix] = bounds;
                    cx.notify();
                }
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The pill behind the active option, gliding on a spring. `None` until it has been measured.
pub(crate) fn sliding_pill(
    track: &Entity<PillTrack>,
    active: Option<usize>,
    spring: SpringConfig,
    pill: Div,
    cx: &App,
) -> Option<AnyElement> {
    let track = track.read(cx);
    let item = *track.items.get(active?)?;
    let left = item.left() - track.origin.x;
    let top = item.top() - track.origin.y;
    let width = item.size.width;
    let inner = pill.h_full().with_spring(
        "pill-width",
        SpringAnimation::new(spring).to(width),
        |pill, width| pill.w(width),
    );
    Some(
        div()
            .absolute()
            .top(top)
            .h(item.size.height)
            .child(inner)
            .with_spring(
                "pill-left",
                SpringAnimation::new(spring).to(left),
                |holder, left| holder.left(left),
            )
            .into_any_element(),
    )
}

type ChangeHandler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// A row of exclusive options with a gliding highlight.
#[derive(IntoElement)]
pub struct SegmentedControl<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<(T, SharedString)>,
    value: T,
    on_change: Option<ChangeHandler<T>>,
    disabled: bool,
}

impl<T: Clone + PartialEq + 'static> SegmentedControl<T> {
    /// A control showing `value` as picked.
    pub fn new(id: impl Into<ElementId>, value: T) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            value,
            on_change: None,
            disabled: false,
        }
    }

    /// Adds an option.
    pub fn option(mut self, value: T, label: impl Into<SharedString>) -> Self {
        self.options.push((value, label.into()));
        self
    }

    /// Runs when an option is clicked.
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Dims the control and ignores the pointer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for SegmentedControl<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let track = use_pill_track(&self.id, window, cx);
        let colors = cx.colors();
        let active = self.options.iter().position(|o| o.0 == self.value);
        let pill = sliding_pill(
            &track,
            active,
            SpringConfig::new(500., 38., 1.),
            div().bg(colors.btn_primary_bg),
            cx,
        );
        let measured = pill.is_some();
        let options = self
            .options
            .into_iter()
            .enumerate()
            .map(|(ix, (value, label))| {
                let is_active = active == Some(ix);
                let on_change = self.on_change.clone();
                let hover = if is_active {
                    colors.btn_primary_text
                } else {
                    colors.text_primary
                };
                div()
                    .id(("segment", ix))
                    .relative()
                    .flex()
                    .items_center()
                    .h_full()
                    .px(px(12.))
                    .rounded(radius::CONTROL)
                    .whitespace_nowrap()
                    .text_color(if is_active {
                        colors.btn_primary_text
                    } else {
                        colors.text_secondary
                    })
                    .when(is_active && !measured, |this| {
                        this.bg(colors.btn_primary_bg)
                    })
                    .when(!self.disabled, |this| {
                        this.cursor_pointer()
                            .hover(move |s| s.text_color(hover))
                            .on_click(move |_, window, cx| {
                                if let Some(on_change) = &on_change {
                                    on_change(&value, window, cx);
                                }
                            })
                    })
                    .child(measure_item(&track, ix))
                    .child(label)
            });
        let options: Vec<_> = options.collect();

        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(34.))
            .p(px(3.))
            .rounded(radius::ITEM)
            .bg(colors.fill)
            .text_size(theme::text::BODY)
            .line_height(theme::text::BODY)
            .font_weight(FontWeight::MEDIUM)
            .when(self.disabled, |this| this.opacity(0.5))
            .child(measure_track(&track))
            .children(pill)
            .children(options)
    }
}
