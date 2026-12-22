//! The overlay shortcut: its reset button and the field that records a new one.

use gpui::{
    App, Context, FocusHandle, FontWeight, IntoElement, Modifiers, ModifiersChangedEvent, Render,
    SharedString, Subscription, Window, div, prelude::*, px, svg,
};

use crate::{
    i18n::t,
    state::{
        OverlaySettings, Shortcuts,
        shortcut_matching::{
            accelerator_from_keystroke, format_accelerator_for_display, has_modifier,
        },
    },
    theme::{self, ActiveTheme as _, radius},
    ui::{set_escape_guard, tooltip},
};

const DEFAULT_SHORTCUT: &str = "Alt+Shift+O";
const ACTION: &str = "toggleOverlay";

fn store(shortcut: &str, cx: &mut App) {
    Shortcuts::global(cx).update(cx, |shortcuts, cx| {
        shortcuts.commit_global_shortcut(ACTION, shortcut, cx)
    });
    OverlaySettings::global(cx).update(cx, |settings, cx| {
        settings.update_values(|values| values.shortcut = shortcut.into(), cx)
    });
}

/// The held modifiers, named as the recorder shows them.
fn held(modifiers: &Modifiers) -> Vec<&'static str> {
    [
        (modifiers.control, "Ctrl"),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
        (modifiers.platform, if cfg!(target_os = "macos") { "Cmd" } else { "Win" }),
    ]
    .into_iter()
    .filter_map(|(down, name)| down.then_some(name))
    .collect()
}

/// A function key may be bound alone.
fn is_function_key(accelerator: &str) -> bool {
    accelerator
        .strip_prefix('F')
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

pub struct ShortcutRecorder {
    focus: FocusHandle,
    keys: Option<Subscription>,
    modifiers: Vec<&'static str>,
    _subscriptions: [Subscription; 4],
}

impl ShortcutRecorder {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let subscriptions = [
            cx.observe(
                &OverlaySettings::global(cx),
                |this: &mut Self, settings, cx| {
                    if !settings.read(cx).values().enabled {
                        this.stop(cx);
                    }
                    cx.notify();
                },
            ),
            cx.on_blur(&focus, window, |this, _, cx| this.stop(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop(cx);
                }
            }),
            cx.on_release(|this, cx| {
                if this.keys.take().is_some() {
                    set_escape_guard(cx, false);
                    Shortcuts::global(cx)
                        .update(cx, |shortcuts, cx| shortcuts.set_is_recording(false, cx));
                }
            }),
        ];
        Self {
            focus,
            keys: None,
            modifiers: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Waits for a key combination; the global shortcuts are suspended meanwhile.
    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.keys.is_some() {
            return;
        }
        let this = cx.weak_entity();
        self.keys = Some(cx.intercept_keystrokes(move |event, _, cx| {
            cx.stop_propagation();
            let keystroke = event.keystroke.clone();
            let _ = this.update(cx, |this, cx| {
                if keystroke.key == "escape" {
                    this.stop(cx);
                    return;
                }
                let Some(accelerator) = accelerator_from_keystroke(&keystroke) else {
                    return;
                };
                if has_modifier(&accelerator) || is_function_key(&accelerator) {
                    store(&accelerator, cx);
                    this.stop(cx);
                }
            });
        }));
        self.modifiers.clear();
        window.focus(&self.focus, cx);
        set_escape_guard(cx, true);
        Shortcuts::global(cx).update(cx, |shortcuts, cx| shortcuts.set_is_recording(true, cx));
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.keys.take().is_none() {
            return;
        }
        self.modifiers.clear();
        set_escape_guard(cx, false);
        Shortcuts::global(cx).update(cx, |shortcuts, cx| shortcuts.set_is_recording(false, cx));
        cx.notify();
    }
}

impl Render for ShortcutRecorder {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values = OverlaySettings::global(cx).read(cx).values();
        let enabled = values.enabled;
        let shortcut = values.shortcut.clone();
        let recording = self.keys.is_some();
        let colors = cx.colors().clone();
        let (strong, primary) = (colors.border_alpha_33, colors.text_primary);
        let label: SharedString = if !recording {
            format_accelerator_for_display(&shortcut).into()
        } else if self.modifiers.is_empty() {
            "···".into()
        } else {
            format!("{} + ...", self.modifiers.join(" + ")).into()
        };
        // `border-alpha-20` sits between the two tokens
        let pressed = colors
            .border_alpha_14
            .opacity(1.)
            .alpha((colors.border_alpha_14.a + strong.a) / 2.);
        let reset = (shortcut != DEFAULT_SHORTCUT && enabled).then(|| {
            div()
                .id("overlay-shortcut-reset")
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.))
                .rounded(radius::CONTROL)
                .cursor_pointer()
                .bg(colors.border_alpha_14)
                .hover(move |s| s.bg(pressed))
                .tooltip(tooltip(t("settings.overlay.shortcut.reset")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stop(cx);
                    store(DEFAULT_SHORTCUT, cx);
                }))
                .child(
                    svg()
                        .path("icons/mingcute/refresh1-line.svg")
                        .size(px(15.))
                        .text_color(colors.text_secondary),
                )
        });
        let field = div()
            .id("overlay-shortcut-record")
            .track_focus(&self.focus)
            .flex()
            .items_center()
            .justify_center()
            .h(px(28.))
            .px(px(12.))
            .rounded(radius::CONTROL)
            .text_size(theme::text::CAPTION)
            .font_weight(FontWeight::MEDIUM)
            .map(|field| {
                if !enabled {
                    field
                        .bg(colors.border_alpha_14.opacity(0.75))
                        .text_color(colors.text_tertiary)
                        .opacity(0.5)
                } else if recording {
                    field
                        .cursor_pointer()
                        .bg(pressed)
                        .text_color(if self.modifiers.is_empty() {
                            colors.text_secondary
                        } else {
                            primary
                        })
                } else {
                    field
                        .cursor_pointer()
                        .bg(colors.border_alpha_14)
                        .text_color(primary)
                        .hover(move |s| s.bg(pressed))
                }
            })
            .when(enabled, |field| {
                field.on_click(cx.listener(|this, _, window, cx| {
                    if this.keys.is_some() {
                        this.stop(cx);
                    } else {
                        this.start(window, cx);
                    }
                }))
            })
            .when(recording, |field| {
                field
                    .on_modifiers_changed(cx.listener(
                        |this, event: &ModifiersChangedEvent, _, cx| {
                            this.modifiers = held(&event.modifiers);
                            cx.notify();
                        },
                    ))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| this.stop(cx)))
            })
            .child(label);
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .children(reset)
            .child(field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_function_keys_bind_alone() {
        assert!(is_function_key("F5"));
        assert!(!is_function_key("F"));
        assert!(!is_function_key("O"));
    }
}
