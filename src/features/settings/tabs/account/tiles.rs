//! `AccountTiles.tsx`: the icon tile rows, the rolling text and the plain pill.

use std::{rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ElementId, FontWeight, IntoElement, RenderOnce,
    SharedString, Window, div, prelude::*, px, relative, rgb, rgba, svg,
};

use crate::{
    theme::{self, ActiveTheme as _, radius},
    util::ease::out_quint_ui,
};

const SWAP: Duration = Duration::from_millis(280);

#[derive(Default)]
struct Roll {
    text: SharedString,
    previous: SharedString,
    swaps: usize,
}

/// A line that rolls upward when its text changes (`RollText`). Text styles are inherited.
pub fn roll(
    id: impl Into<ElementId>,
    text: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Roll {
        text: text.clone(),
        ..Default::default()
    });
    state.update(cx, |state, _| {
        if state.text != text {
            state.previous = std::mem::replace(&mut state.text, text.clone());
            state.swaps += 1;
        }
    });
    let (previous, swaps) = {
        let state = state.read(cx);
        (state.previous.clone(), state.swaps)
    };
    let layer = |text: SharedString| div().w_full().truncate().child(text);
    let base = div().relative().min_w_0().overflow_hidden();
    if swaps == 0 {
        return base.child(layer(text)).into_any_element();
    }
    let ease = out_quint_ui();
    let leaving_ease = ease.clone();
    base.child(layer(text).relative().with_animation(
        ("roll-in", swaps),
        Animation::new(SWAP).with_easing(ease),
        |line, t| line.top(relative(1. - t)).opacity(t),
    ))
    .child(layer(previous).absolute().left_0().with_animation(
        ("roll-out", swaps),
        Animation::new(SWAP),
        move |line, t| {
            line.top(relative(-leaving_ease(t)))
                .opacity((1. - t * 280. / 120.).max(0.))
        },
    ))
    .into_any_element()
}

/// The 36px square with an icon that starts a row.
pub fn tile(icon: &'static str, cx: &App) -> impl IntoElement {
    let colors = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(radius::CONTROL)
        .bg(colors.fill)
        .child(
            svg()
                .path(icon)
                .size(px(18.))
                .text_color(colors.text_secondary),
        )
}

/// Tile, title over description, and a control (`TileRow`).
#[derive(IntoElement)]
pub struct TileRow {
    icon: &'static str,
    title: SharedString,
    description: Option<AnyElement>,
    control: Option<AnyElement>,
}

impl TileRow {
    pub fn new(icon: &'static str, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            control: None,
        }
    }

    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
}

impl RenderOnce for TileRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let (primary, tertiary) = (colors.text_primary, colors.text_tertiary);
        div()
            .flex()
            .w_full()
            .min_h(px(52.))
            .items_center()
            .gap(px(14.))
            .px(px(16.))
            .py(px(10.))
            .child(tile(self.icon, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::text::LABEL)
                            .line_height(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(primary)
                            .child(self.title),
                    )
                    .children(self.description.map(|description| {
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .text_size(theme::text::CAPTION)
                            .line_height(px(17.))
                            .text_color(tertiary)
                            .child(description)
                    })),
            )
            .children(self.control.map(|control| div().flex_none().child(control)))
    }
}

/// Runs when the pill is clicked.
type ClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A grey pill that turns green and rolls its label under the pointer (`PlainPill`).
#[derive(IntoElement)]
pub struct PlainPill {
    id: &'static str,
    label: SharedString,
    on_click: ClickHandler,
}

impl PlainPill {
    pub fn new(
        id: &'static str,
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            on_click: Rc::new(on_click),
        }
    }
}

impl RenderOnce for PlainPill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| (false, 0usize));
        let (hovered, swaps) = *state.read(cx);
        let dark = cx.theme().is_dark;
        let colors = cx.colors();
        let (background, text) = if hovered {
            (
                rgba(0x10b98126).into(),
                rgb(if dark { 0x34d399 } else { 0x059669 }).into(),
            )
        } else {
            (colors.fill, colors.text_secondary)
        };
        let line = div().absolute().left_0().w_full().flex().justify_center();
        let label = self.label.clone();
        let rolling = if swaps == 0 {
            line.top_0().child(label).into_any_element()
        } else {
            line.child(label)
                .with_animation(
                    ("pill-roll", swaps),
                    Animation::new(SWAP).with_easing(out_quint_ui()),
                    |line, t| line.top(relative(1. - t)).opacity(t),
                )
                .into_any_element()
        };
        let on_click = self.on_click;
        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(30.))
            .px(px(12.))
            .rounded_full()
            .overflow_hidden()
            .cursor_pointer()
            .bg(background)
            .text_color(text)
            .text_size(theme::text::BODY)
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .on_hover(move |hovered, _, cx| {
                state.update(cx, |state, cx| {
                    *state = (*hovered, state.1 + 1);
                    cx.notify();
                })
            })
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(
                div()
                    .relative()
                    .h(px(18.))
                    .child(div().invisible().child(self.label))
                    .child(rolling),
            )
    }
}
