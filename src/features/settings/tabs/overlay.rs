//! `OverlayTab.tsx`: the miniplayer overlay's switches, position and shortcut.

mod mascot;
mod recorder;

use gpui::{Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*, px};

use self::{mascot::Mascot, recorder::ShortcutRecorder};
use crate::{
    features::settings::controls::{SettingRow, SettingSection, search_query},
    i18n::t,
    state::{
        OverlaySettings,
        overlay_settings_store::{OverlayPosition, OverlayValues},
    },
    ui::{SegmentedControl, ToggleSwitch},
};

/// The overlay settings.
pub struct OverlayTab {
    recorder: Entity<ShortcutRecorder>,
    mascot: Option<Entity<Mascot>>,
    _settings: Subscription,
}

impl OverlayTab {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = OverlaySettings::global(cx);
        let mut this = Self {
            recorder: cx.new(|cx| ShortcutRecorder::new(window, cx)),
            mascot: None,
            _settings: cx.observe(&settings, |this: &mut Self, _, cx| {
                this.unlock(cx);
                cx.notify();
            }),
        };
        this.unlock(cx);
        this
    }

    /// The mascot is there once the easter egg was found.
    fn unlock(&mut self, cx: &mut Context<Self>) {
        let unlocked = OverlaySettings::global(cx)
            .read(cx)
            .values()
            .mascot_unlocked;
        if unlocked && self.mascot.is_none() {
            self.mascot = Some(cx.new(Mascot::new));
        }
    }
}

/// A switch writing one flag of the stored settings.
fn flag(id: &'static str, checked: bool, change: fn(&mut OverlayValues, bool)) -> ToggleSwitch {
    ToggleSwitch::new(id, checked).on_change(move |on, _, cx| {
        OverlaySettings::global(cx).update(cx, |settings, cx| {
            settings.update_values(|values| change(values, on), cx)
        })
    })
}

fn position_control(values: &OverlayValues) -> impl IntoElement {
    SegmentedControl::new("overlay-position", values.position)
        .option(
            OverlayPosition::TopLeft,
            t("settings.overlay.position.top_left"),
        )
        .option(
            OverlayPosition::TopCenter,
            t("settings.overlay.position.top_center"),
        )
        .option(
            OverlayPosition::TopRight,
            t("settings.overlay.position.top_right"),
        )
        .disabled(!values.enabled)
        .on_change(|position, _, cx| {
            let position = *position;
            OverlaySettings::global(cx).update(cx, |settings, cx| {
                settings.update_values(|values| values.position = position, cx)
            })
        })
}

impl Render for OverlayTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values = OverlaySettings::global(cx).read(cx).values().clone();
        let enabled = values.enabled;
        let toggle = |id: &'static str,
                      title: &'static str,
                      description: &'static str,
                      checked: bool,
                      change: fn(&mut OverlayValues, bool)| {
            SettingRow::keyed(title, description)
                .control(flag(id, checked, change).disabled(!enabled))
        };

        let dependent: Vec<SettingRow> = [
            SettingRow::keyed(
                "settings.overlay.position.title",
                "settings.overlay.position.description",
            )
            .control(position_control(&values)),
            SettingRow::keyed(
                "settings.overlay.shortcut.title",
                "settings.overlay.shortcut.description",
            )
            .control(self.recorder.clone()),
            toggle(
                "overlay-on-minimize",
                "settings.overlay.auto_show_on_minimize.title",
                "settings.overlay.auto_show_on_minimize.description",
                values.auto_show_on_minimize,
                |values, on| values.auto_show_on_minimize = on,
            ),
            toggle(
                "overlay-on-top",
                "settings.overlay.always_on_top.title",
                "settings.overlay.always_on_top.description",
                values.always_on_top,
                |values, on| values.always_on_top = on,
            ),
            toggle(
                "overlay-on-blur",
                "settings.overlay.auto_show_on_blur.title",
                "settings.overlay.auto_show_on_blur.description",
                values.auto_show_on_blur,
                |values, on| values.auto_show_on_blur = on,
            ),
            toggle(
                "overlay-remember",
                "settings.overlay.remember_position.title",
                "settings.overlay.remember_position.description",
                values.remember_position,
                |values, on| values.remember_position = on,
            ),
            toggle(
                "overlay-lyrics",
                "settings.overlay.show_lyrics.title",
                "settings.overlay.show_lyrics.description",
                values.show_lyrics,
                |values, on| values.show_lyrics = on,
            ),
            toggle(
                "overlay-double-click",
                "settings.overlay.open_main_on_double_click.title",
                "settings.overlay.open_main_on_double_click.description",
                values.open_main_on_double_click,
                |values, on| values.open_main_on_double_click = on,
            ),
        ]
        .into_iter()
        .filter(SettingRow::visible)
        .collect();

        let mut section = SettingSection::new().row(
            SettingRow::keyed(
                "settings.overlay.enabled.title",
                "settings.overlay.enabled.description",
            )
            .control(flag("overlay-enabled", enabled, |values, on| {
                values.enabled = on
            })),
        );
        if !dependent.is_empty() {
            section.extend([div()
                .flex()
                .flex_col()
                .when(!enabled, |rows| rows.opacity(0.4))
                .children(dependent)
                .into_any_element()]);
        }

        let mascot = self
            .mascot
            .clone()
            .filter(|_| search_query().trim().is_empty())
            .map(|mascot| {
                div()
                    .relative()
                    .pt(px(8. * mascot::PIXEL))
                    .child(
                        SettingSection::new().row(
                            SettingRow::keyed(
                                "settings.overlay.mascot.title",
                                "settings.overlay.mascot.description",
                            )
                            .search("")
                            .control(flag(
                                "overlay-mascot",
                                values.mascot,
                                |values, on| values.mascot = on,
                            )),
                        ),
                    )
                    .child(div().absolute().top_0().left(px(18.)).child(mascot))
            });
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(28.))
            .child(section)
            .children(mascot)
    }
}

#[cfg(test)]
mod tests;
