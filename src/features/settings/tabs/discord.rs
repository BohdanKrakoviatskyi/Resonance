//! `DiscordTab.tsx`: what Rich Presence shows.

mod card;

use gpui::{Context, IntoElement, Render, Subscription, Window, div, prelude::*, px};

use self::card::discord_card;
use crate::{
    features::settings::controls::{SettingRow, SettingSection, search_query},
    i18n::t,
    state::{
        DiscordSettings,
        discord_settings_store::{DiscordValues, StatusDisplayType},
    },
    ui::{MenuSelect, SelectOption, ToggleSwitch},
};

/// The Discord settings.
pub struct DiscordTab {
    _settings: Subscription,
}

impl DiscordTab {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _settings: cx.observe(&DiscordSettings::global(cx), |_, _, cx| cx.notify()),
        }
    }
}

/// A switch writing one flag of the stored settings.
fn flag(id: &'static str, checked: bool, change: fn(&mut DiscordValues, bool)) -> ToggleSwitch {
    ToggleSwitch::new(id, checked).on_change(move |on, _, cx| {
        DiscordSettings::global(cx).update(cx, |settings, cx| {
            settings.update_values(|values| change(values, on), cx)
        })
    })
}

fn status_select(values: &DiscordValues) -> impl IntoElement {
    let options = [
        (StatusDisplayType::Artist, "artist"),
        (StatusDisplayType::Title, "song"),
        (StatusDisplayType::ArtistTitle, "artist_song"),
        (StatusDisplayType::TitleArtist, "song_artist"),
        (StatusDisplayType::App, "app"),
    ]
    .map(|(value, key)| {
        SelectOption::new(value, t(&format!("settings.discord.status_display.{key}")))
    });
    MenuSelect::new("discord-status-display", values.status_display_type)
        .options(options)
        .disabled(!values.enabled)
        .w(px(210.))
        .on_change(|value, _, cx| {
            let value = *value;
            DiscordSettings::global(cx).update(cx, |settings, cx| {
                settings.update_values(|values| values.status_display_type = value, cx)
            })
        })
}

impl Render for DiscordTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values = DiscordSettings::global(cx).read(cx).values().clone();
        let enabled = values.enabled;
        let buttons = [
            values.show_button,
            values.show_profile_link,
            values.show_download_button,
        ]
        .into_iter()
        .filter(|shown| *shown)
        .count();
        // Discord shows two buttons at most
        let button = |id: &'static str,
                      title: &'static str,
                      description: &'static str,
                      shown: bool,
                      change: fn(&mut DiscordValues, bool)| {
            SettingRow::keyed(title, description)
                .control(flag(id, shown, change).disabled(!enabled || (!shown && buttons >= 2)))
        };
        let toggle = |id: &'static str,
                      title: &'static str,
                      description: &'static str,
                      checked: bool,
                      change: fn(&mut DiscordValues, bool)| {
            SettingRow::keyed(title, description)
                .control(flag(id, checked, change).disabled(!enabled))
        };

        let display = SettingSection::new()
            .label(t("settings.discord.section_display"))
            .row(
                SettingRow::keyed(
                    "settings.discord.status_display.title",
                    "settings.discord.status_display.description",
                )
                .control(status_select(&values)),
            )
            .row(toggle(
                "discord-time",
                "settings.discord.show_timeline.title",
                "settings.discord.show_timeline.description",
                values.show_time,
                |values, on| values.show_time = on,
            ))
            .row(toggle(
                "discord-artwork",
                "settings.discord.show_artwork.title",
                "settings.discord.show_artwork.description",
                values.show_artwork,
                |values, on| values.show_artwork = on,
            ))
            .row(toggle(
                "discord-artist-image",
                "settings.discord.show_artist_image.title",
                "settings.discord.show_artist_image.description",
                values.show_artist_small_image,
                |values, on| values.show_artist_small_image = on,
            ))
            .row(toggle(
                "discord-paused",
                "settings.discord.show_paused.title",
                "settings.discord.show_paused.description",
                values.show_paused,
                |values, on| values.show_paused = on,
            ))
            .row(toggle(
                "discord-idle",
                "settings.discord.show_idle.title",
                "settings.discord.show_idle.description",
                values.show_idle,
                |values, on| values.show_idle = on,
            ));
        let profile = SettingSection::new()
            .label(t("settings.discord.section_buttons"))
            .row(button(
                "discord-listen",
                "settings.discord.show_button.title",
                "settings.discord.show_button.description",
                values.show_button,
                |values, on| values.show_button = on,
            ))
            .row(button(
                "discord-profile-link",
                "settings.discord.show_profile_link.title",
                "settings.discord.show_profile_link.description",
                values.show_profile_link,
                |values, on| values.show_profile_link = on,
            ))
            .row(button(
                "discord-download",
                "settings.discord.show_download_button.title",
                "settings.discord.show_download_button.description",
                values.show_download_button,
                |values, on| values.show_download_button = on,
            ));

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(28.))
            .children(discord_card(&search_query(), cx))
            .child(display)
            .child(profile)
    }
}

#[cfg(test)]
mod tests;
