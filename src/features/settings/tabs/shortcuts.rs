//! `ShortcutsTab.tsx`: the key bindings of the app and the miniplayer, and the volume keys.

mod recorder;
mod rows;

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt, AppContext as _, Context, Div, ElementId, Entity, FocusHandle,
    FontWeight, IntoElement, KeystrokeEvent, Render, SharedString, SpringConfig, Subscription,
    Task, Window, div, prelude::*, px, rgb, svg,
};

use self::rows::{Row, SCOPES};
use crate::{
    features::settings::controls::{self, SegmentedControl, SettingRow, SettingSection},
    i18n::{self, t, t_with},
    state::{
        Shortcuts,
        shortcut_matching::{VOLUME_STEP_OPTIONS, accelerator_from_keystroke},
        shortcuts_store::ShortcutScope,
    },
    theme::{self, ActiveTheme, radius},
    ui::{
        ConfirmPill, InputSize, TextInput, TextInputEvent, ToastAction, ToastOptions, ToastVariant,
        measure_item, measure_track, set_escape_guard, show_toast, sliding_pill, use_pill_track,
    },
    util::ease,
};

const ERROR_TIME: Duration = Duration::from_millis(2500);

/// The binding being recorded.
struct Recording {
    scope: ShortcutScope,
    action: &'static str,
    held: String,
    error: Option<SharedString>,
    /// Takes every key press while this lives.
    _keys: Subscription,
    expiry: Option<Task<()>>,
}

/// Recorders for every binding, a search over them, and the volume key options.
pub struct ShortcutsTab {
    scope: ShortcutScope,
    search: Entity<TextInput>,
    query: String,
    has_query: Rc<Cell<bool>>,
    recording: Option<Recording>,
    focus: FocusHandle,
    _subscriptions: [Subscription; 3],
}

impl ShortcutsTab {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let has_query = Rc::new(Cell::new(false));
        let shown = has_query.clone();
        let tab = cx.weak_entity();
        let search = cx.new(|cx| {
            TextInput::new(cx)
                .placeholder(t("settings.shortcuts.search_placeholder"))
                .input_size(InputSize::Sm)
                .prefix(|_, cx| {
                    svg()
                        .path("icons/mingcute/search2-line.svg")
                        .size(px(15.))
                        .text_color(cx.colors().text_tertiary)
                        .into_any_element()
                })
                .suffix(move |_, cx| {
                    if !shown.get() {
                        return div().into_any_element();
                    }
                    let colors = cx.colors();
                    let (rest, hover) = (colors.text_tertiary, colors.text_primary);
                    let tab = tab.clone();
                    div()
                        .id("shortcuts-search-clear")
                        .group("shortcuts-search-clear")
                        .cursor_pointer()
                        .child(
                            svg()
                                .path("icons/mingcute/close-line.svg")
                                .size(px(14.))
                                .text_color(rest)
                                .group_hover("shortcuts-search-clear", move |style| {
                                    style.text_color(hover)
                                }),
                        )
                        .on_click(move |_, _, cx| {
                            let _ = tab.update(cx, |this, cx| this.clear_search(cx));
                        })
                        .into_any_element()
                })
                .h(px(34.))
                .gap(px(8.))
                .rounded(radius::LG)
        });
        cx.on_release(|this, cx| {
            if this.recording.take().is_some() {
                set_escape_guard(cx, false);
                Shortcuts::global(cx)
                    .update(cx, |shortcuts, cx| shortcuts.set_is_recording(false, cx));
            }
        })
        .detach();
        let subscriptions = [
            cx.observe(&Shortcuts::global(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&search, |this, _, event, cx| {
                if let TextInputEvent::Change(text) = event {
                    this.query = text.clone();
                    this.has_query.set(!text.is_empty());
                    cx.notify();
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop(cx);
                }
            }),
        ];
        Self {
            scope: ShortcutScope::MainApp,
            search,
            query: String::new(),
            has_query,
            recording: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.has_query.set(false);
        self.search.update(cx, |search, cx| search.set_text("", cx));
        cx.notify();
    }

    fn is_recording(&self, scope: ShortcutScope, action: &str) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|r| r.scope == scope && r.action == action)
    }

    /// A click on a card starts recording its binding, or stops it.
    pub(in crate::features::settings) fn record(
        &mut self,
        scope: ShortcutScope,
        action: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let again = self.is_recording(scope, action);
        self.stop(cx);
        if again {
            return;
        }
        // Escape cancels the recording instead of closing the dialog
        set_escape_guard(cx, true);
        Shortcuts::global(cx).update(cx, |shortcuts, cx| shortcuts.set_is_recording(true, cx));
        let tab = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            cx.stop_propagation();
            let _ = tab.update(cx, |this, cx| this.press(event, cx));
        });
        self.recording = Some(Recording {
            scope,
            action,
            held: String::new(),
            error: None,
            _keys: keys,
            expiry: None,
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.recording.take().is_some() {
            set_escape_guard(cx, false);
            Shortcuts::global(cx).update(cx, |shortcuts, cx| shortcuts.set_is_recording(false, cx));
            cx.notify();
        }
    }

    fn press(&mut self, event: &KeystrokeEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "escape" {
            self.stop(cx);
            return;
        }
        let Some(recording) = &mut self.recording else {
            return;
        };
        recording.held = recorder::held_modifiers(&keystroke.modifiers);
        cx.notify();
        let Some(candidate) = accelerator_from_keystroke(keystroke) else {
            return;
        };
        let (scope, action) = (recording.scope, recording.action);
        let conflict = Shortcuts::global(cx)
            .read(cx)
            .conflict(scope, action, &candidate);
        if let Some(other) = conflict {
            let other = t(&rows::title_key(other));
            recording.error = Some(t_with(
                "settings.shortcuts.conflict_error",
                &[("action", &other)],
            ));
            recording.expiry = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ERROR_TIME).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(recording) = &mut this.recording {
                        recording.error = None;
                        cx.notify();
                    }
                });
            }));
            return;
        }
        Shortcuts::global(cx).update(cx, |shortcuts, cx| {
            shortcuts.set_shortcut(scope, action, &candidate, cx)
        });
        self.stop(cx);
    }

    /// Back to the defaults, with a toast that undoes it.
    fn reset_all(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        let store = Shortcuts::global(cx);
        let previous: Vec<(ShortcutScope, &'static str, String)> = ShortcutScope::ALL
            .into_iter()
            .flat_map(|scope| {
                store
                    .read(cx)
                    .bindings(scope)
                    .iter()
                    .map(move |(action, value)| (scope, *action, value.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        store.update(cx, |shortcuts, cx| shortcuts.reset_all(cx));
        // the original has these two sentences inline, without a locale key
        let message = if i18n::locale() == "ru" {
            "Все горячие клавиши сброшены"
        } else {
            "All shortcuts have been reset"
        };
        let undo = ToastAction::new(t("common.undo"), move |_, cx| {
            Shortcuts::global(cx).update(cx, |shortcuts, cx| {
                for (scope, action, value) in &previous {
                    shortcuts.set_shortcut(*scope, action, value, cx);
                }
            })
        });
        show_toast(
            cx,
            message,
            ToastVariant::Info,
            ToastOptions::default().action(undo),
        );
    }

    fn scope_tabs(
        &self,
        all: &[Row],
        searching: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let track = use_pill_track(&ElementId::from("shortcut-scopes"), window, cx);
        let colors = cx.colors().clone();
        let active = (!searching)
            .then(|| SCOPES.iter().position(|scope| *scope == self.scope))
            .flatten();
        let pill = sliding_pill(
            &track,
            active,
            SpringConfig::new(500., 35., 0.7),
            div().rounded(radius::CONTROL).bg(colors.fill_hover),
            cx,
        );
        let measured = pill.is_some();
        let pad = if i18n::locale() == "ru" { 11. } else { 12. };
        let labels = [
            "settings.shortcuts.tab_main_app",
            "settings.shortcuts.tab_overlay",
        ];
        let tabs = SCOPES
            .into_iter()
            .zip(labels)
            .enumerate()
            .map(|(ix, (scope, label))| {
                let is_active = active == Some(ix);
                let count = all.iter().filter(|row| row.scope == scope).count();
                let primary = colors.text_primary;
                div()
                    .id(("shortcut-scope", ix))
                    .relative()
                    .flex()
                    .items_center()
                    .h_full()
                    .gap(px(6.))
                    .px(px(pad))
                    .rounded(radius::CONTROL)
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .text_color(if is_active {
                        primary
                    } else {
                        colors.text_secondary
                    })
                    .hover(move |style| style.text_color(primary))
                    .when(is_active && !measured, |tab| tab.bg(colors.fill_hover))
                    .child(measure_item(&track, ix))
                    .child(t(label))
                    .child(
                        div()
                            .text_size(theme::text::CAPTION)
                            .font_weight(FontWeight::NORMAL)
                            .text_color(if is_active {
                                colors.text_secondary
                            } else {
                                colors.text_tertiary
                            })
                            .child(SharedString::from(count.to_string())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.query.is_empty() {
                            this.clear_search(cx);
                        }
                        this.scope = scope;
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        div()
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
            .child(measure_track(&track))
            .children(pill)
            .children(tabs)
    }

    fn card(&self, ix: usize, row: &Row, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        let (scope, action) = (row.scope, row.action);
        let group: SharedString = format!("shortcut-{ix}").into();
        let tag = if scope == ShortcutScope::Miniplayer {
            rgb(0xd8b4fe).into()
        } else {
            colors.text_tertiary
        };
        let hover = colors.fill_hover;
        let recording = self
            .recording
            .as_ref()
            .filter(|_| self.is_recording(scope, action));
        let field = match recording {
            Some(recording) => {
                let tab = cx.entity();
                recorder::recording(
                    &recording.held,
                    recording.error.clone(),
                    &self.focus,
                    move |event, _, cx| {
                        tab.update(cx, |this, cx| {
                            if let Some(recording) = &mut this.recording {
                                recording.held = recorder::held_modifiers(&event.modifiers);
                                cx.notify();
                            }
                        })
                    },
                    cx,
                )
            }
            None => recorder::keycaps(&row.value, group.clone(), cx),
        };
        div()
            .id(("shortcut-card", ix))
            .group(group)
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(14.))
            .max_w_full()
            .min_h(px(50.))
            .py(px(8.))
            .pl(px(12.))
            .pr(px(8.))
            .rounded(crate::theme::radius::XL2)
            .bg(colors.fill)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .when(recording.is_some(), |card| {
                card.on_mouse_down_out(cx.listener(|this, _, _, cx| this.stop(cx)))
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.record(scope, action, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .size(px(22.))
                            .child(
                                svg()
                                    .path(rows::icon(action))
                                    .size(px(20.))
                                    .text_color(colors.text_primary),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme::text::LABEL)
                                    .line_height(px(17.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.text_primary)
                                    .child(row.title()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tag)
                                    .child(t(rows::scope_label_key(scope))),
                            ),
                    ),
            )
            .child(field)
    }

    fn volume_section(cx: &mut Context<Self>) -> SettingSection {
        let shortcuts = Shortcuts::global(cx).read(cx);
        let (step, repeats) = (shortcuts.volume_step(), shortcuts.volume_hold_repeats());
        let steps = VOLUME_STEP_OPTIONS.into_iter().fold(
            SegmentedControl::new("volume-step", step),
            |control, option| {
                control.option(option, format!("{}%", (option * 100.).round() as u32))
            },
        );
        SettingSection::new()
            .label(t("settings.shortcuts.volume_section"))
            .row(
                SettingRow::keyed(
                    "settings.shortcuts.volume_hold.title",
                    "settings.shortcuts.volume_hold.description",
                )
                .control(
                    SegmentedControl::new("volume-hold", repeats)
                        .option(true, t("settings.shortcuts.volume_hold.hold"))
                        .option(false, t("settings.shortcuts.volume_hold.press"))
                        .on_change(|&repeats, _, cx| {
                            Shortcuts::global(cx).update(cx, |shortcuts, cx| {
                                shortcuts.set_volume_hold_repeats(repeats, cx)
                            })
                        }),
                ),
            )
            .row(
                SettingRow::keyed(
                    "settings.shortcuts.volume_step.title",
                    "settings.shortcuts.volume_step.description",
                )
                .control(steps.on_change(|&step, _, cx| {
                    Shortcuts::global(cx)
                        .update(cx, |shortcuts, cx| shortcuts.set_volume_step(step, cx))
                })),
            )
    }
}

impl Render for ShortcutsTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar_query = controls::search_query();
        let query = if self.query.is_empty() {
            sidebar_query.trim().to_owned()
        } else {
            self.query.trim().to_owned()
        };
        let searching = !query.is_empty();
        let all = rows::rows(Shortcuts::global(cx).read(cx));
        let tabs = self.scope_tabs(&all, searching, window, cx);
        let cards = all
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                if searching {
                    row.matches(&query)
                } else {
                    row.scope == self.scope
                }
            })
            .map(|(ix, row)| self.card(ix, row, cx).into_any_element())
            .collect::<Vec<_>>();
        let empty = cards.is_empty();
        let list_key: SharedString = if searching {
            format!("search:{query}").into()
        } else {
            format!("scope:{:?}", self.scope).into()
        };
        let tertiary = cx.colors().text_tertiary;
        let tab = cx.entity();

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .w_full()
            .min_w_0()
            .mt(px(8.))
            .mb(px(6.))
            .child(tabs)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(220.))
                            .child(self.search.clone()),
                    )
                    .child(
                        ConfirmPill::new(
                            "shortcuts-reset",
                            t("settings.shortcuts.reset_all_button"),
                            t("settings.shortcuts.reset_all"),
                            t("common.confirm"),
                        )
                        .on_confirm(move |_, cx| tab.update(cx, |this, cx| this.reset_all(cx)))
                        .h(px(34.)),
                    ),
            );

        let list = div()
            .relative()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .pt(px(10.))
            .children(cards)
            .children(empty.then(|| {
                div()
                    .w_full()
                    .py(px(32.))
                    .text_center()
                    .text_size(theme::text::BODY)
                    .text_color(tertiary)
                    .child(t("search.no_results"))
            }))
            .with_animation(
                ElementId::Name(list_key),
                Animation::new(Duration::from_millis(120))
                    .with_easing(ease::cubic_bezier(0., 0., 0.58, 1.)),
                |list, delta| list.opacity(delta).top(px(7. * (1. - delta))),
            );

        div()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(list)
            .children((!searching).then(|| div().mt(px(18.)).child(Self::volume_section(cx))))
    }
}
