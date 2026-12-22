//! `ShortcutRecorder.tsx`: the keycaps of a binding, and the field that records a new one.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Div, FocusHandle, FontWeight, IntoElement, Modifiers,
    ModifiersChangedEvent, SharedString, Window, deferred, div, prelude::*, px, rgb, svg,
};

use crate::{
    i18n::t,
    state::shortcut_matching::accelerator_keycaps,
    theme::{self, ActiveTheme, radius},
    util::ease,
};

/// The held modifiers as the field spells them: `Ctrl + Shift`.
pub fn held_modifiers(modifiers: &Modifiers) -> String {
    let mac = cfg!(target_os = "macos");
    [
        (modifiers.control, "Ctrl"),
        (modifiers.alt, if mac { "Opt" } else { "Alt" }),
        (modifiers.shift, "Shift"),
        (modifiers.platform, if mac { "Cmd" } else { "Win" }),
    ]
    .into_iter()
    .filter_map(|(held, name)| held.then_some(name))
    .collect::<Vec<_>>()
    .join(" + ")
}

fn cap() -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.))
        .px(px(10.))
        .rounded(radius::CONTROL)
        .text_size(theme::text::BODY)
        .line_height(theme::text::BODY)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
}

/// The binding of a card at rest; `group` is the card's hover group.
pub fn keycaps(value: &str, group: SharedString, cx: &App) -> Div {
    let dark = cx.theme().is_dark;
    let colors = cx.colors();
    let field = div().flex().flex_shrink_0().items_center().gap(px(4.));
    if value.is_empty() {
        return field.child(
            cap()
                .bg(theme::black(if dark { 0.25 } else { 0.05 }))
                .text_color(colors.text_tertiary)
                .child(t("settings.shortcuts.not_set")),
        );
    }
    let (rest, hover) = if dark { (0.4, 0.5) } else { (0.08, 0.12) };
    let primary = colors.text_primary;
    field.children(accelerator_keycaps(value).into_iter().map(|key| {
        cap()
            .min_w(px(30.))
            .bg(theme::black(rest))
            .group_hover(group.clone(), move |style| style.bg(theme::black(hover)))
            .text_color(primary)
            .child(SharedString::from(key))
    }))
}

/// The field while it waits for keys, with the refusal under it.
pub fn recording(
    held: &str,
    error: Option<SharedString>,
    focus: &FocusHandle,
    on_modifiers: impl Fn(&ModifiersChangedEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let dark = cx.theme().is_dark;
    let colors = cx.colors();
    let (bg, text) = if error.is_some() {
        (
            gpui::Hsla::from(rgb(0xbe123c)).opacity(0.9),
            theme::white(1.),
        )
    } else if !held.is_empty() {
        (
            theme::black(if dark { 0.5 } else { 0.12 }),
            colors.text_primary,
        )
    } else {
        (
            theme::black(if dark { 0.4 } else { 0.08 }),
            colors.text_secondary,
        )
    };
    let label: SharedString = if held.is_empty() {
        t("settings.shortcuts.press_keys")
    } else {
        format!("{held} + ...").into()
    };
    div()
        .relative()
        .flex_shrink_0()
        .child(
            cap()
                .id("shortcut-recording")
                .track_focus(focus)
                .on_modifiers_changed(on_modifiers)
                .gap(px(8.))
                .px(px(12.))
                .bg(bg)
                .text_color(text)
                .child(label)
                .children(error.is_some().then(|| {
                    svg()
                        .path("icons/mingcute/close-circle-fill.svg")
                        .size(px(15.))
                        .flex_shrink_0()
                        .text_color(theme::white(0.8))
                })),
        )
        .children(error.map(|error| {
            deferred(
                div()
                    .absolute()
                    .top(px(36.))
                    .right_0()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(radius::CONTROL)
                    .bg(rgb(0xe11d48))
                    .shadow(theme::shadow(20., 25., 0.1))
                    .text_size(theme::text::CAPTION)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::white(1.))
                    .whitespace_nowrap()
                    .child(error)
                    .with_animation(
                        "shortcut-error",
                        Animation::new(Duration::from_millis(120))
                            .with_easing(ease::cubic_bezier(0., 0., 0.58, 1.)),
                        |tip, delta| tip.opacity(delta).mt(px(4. * (1. - delta))),
                    ),
            )
            .with_priority(8000)
        }))
}
