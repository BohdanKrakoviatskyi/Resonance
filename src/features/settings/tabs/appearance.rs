//! `AppearanceTab.tsx`.

mod accent_picker;
mod theme_picker;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*,
    px,
};

use self::{accent_picker::AccentPicker, theme_picker::ThemePicker};
use crate::{
    window_state,
    features::settings::controls::{SettingBlock, SettingRow, SettingSection},
    i18n::{self, t},
    state::{self, MotionPrefs, SidebarPrefs},
    ui::{MenuIcon, MenuSelect, SelectOption, ToggleSwitch},
};

/// Language, theme, accent, motion and what the sidebar shows.
pub struct AppearanceTab {
    accent: Entity<AccentPicker>,
    _subscriptions: [Subscription; 2],
}

impl AppearanceTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            accent: cx.new(AccentPicker::new),
            _subscriptions: [
                cx.observe(&MotionPrefs::global(cx), |_, _, cx| cx.notify()),
                cx.observe(&SidebarPrefs::global(cx), |_, _, cx| cx.notify()),
            ],
        }
    }
}

fn sidebar_section(cx: &gpui::App) -> SettingSection {
    let prefs = SidebarPrefs::global(cx).read(cx);
    let (cached, local, pinned) = (prefs.show_cached(), prefs.show_local(), prefs.pinned_only());
    SettingSection::new()
        .label(t("settings.sidebar.title"))
        .row(
            SettingRow::keyed(
                "settings.sidebar.show_cached.title",
                "settings.sidebar.show_cached.description",
            )
            .control(ToggleSwitch::new("sidebar-cached", cached).on_change(
                |on, _, cx| {
                    SidebarPrefs::global(cx).update(cx, |prefs, cx| prefs.set_show_cached(on, cx))
                },
            )),
        )
        .row(
            SettingRow::keyed(
                "settings.sidebar.show_local.title",
                "settings.sidebar.show_local.description",
            )
            .control(ToggleSwitch::new("sidebar-local", local).on_change(
                |on, _, cx| {
                    SidebarPrefs::global(cx).update(cx, |prefs, cx| prefs.set_show_local(on, cx))
                },
            )),
        )
        .row(
            SettingRow::keyed(
                "settings.sidebar.pinned_only.title",
                "settings.sidebar.pinned_only.description",
            )
            .control(ToggleSwitch::new("sidebar-pinned", pinned).on_change(
                |on, _, cx| {
                    SidebarPrefs::global(cx).update(cx, |prefs, cx| prefs.set_pinned_only(on, cx))
                },
            )),
        )
}

impl Render for AppearanceTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let languages = i18n::LOCALES.map(|(code, name, flag)| {
            SelectOption::new(code, name).icon(MenuIcon::Text(flag.into()))
        });
        let popup_morph = MotionPrefs::global(cx).read(cx).popup_morph();
        // the modal, less its sidebar, card margin, page padding and row padding
        let picker_width =
            px(940.).min(window.viewport_size().width - px(32.)) - px(240. + 8. + 40. + 32.);

        let general = SettingSection::new()
            .row(
                SettingRow::keyed("settings.language.label", "settings.language.description")
                    .control(
                        MenuSelect::new("language", i18n::locale())
                            .options(languages)
                            .on_change(|code, _, cx| {
                                i18n::set_locale(code);
                                cx.refresh_windows();
                            })
                            .min_w(px(130.)),
                    ),
            )
            .block(
                SettingBlock::keyed("settings.theme.title", "settings.theme.description")
                    .child(ThemePicker::new(state::stored_theme_mode(), picker_width)),
            )
            .row(
                SettingRow::keyed("settings.accent.title", "settings.accent.description")
                    .control(self.accent.clone()),
            )
            .row(
                SettingRow::keyed(
                    "settings.popup_morph.title",
                    "settings.popup_morph.description",
                )
                .control(ToggleSwitch::new("popup-morph", popup_morph).on_change(
                    |on, _, cx| {
                        MotionPrefs::global(cx)
                            .update(cx, |prefs, cx| prefs.set_popup_morph(on, cx))
                    },
                )),
            )
            .row(
                SettingRow::keyed(
                    "settings.remember_window_bounds.title",
                    "settings.remember_window_bounds.description",
                )
                .control(
                    ToggleSwitch::new("remember-window", window_state::remembers()).on_change(
                        |on, window, _| {
                            window_state::set_remember(on, window);
                            window.refresh();
                        },
                    ),
                ),
            );

        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(general)
            .child(sidebar_section(cx))
    }
}
