//! `DiscordAccountCard.tsx`: whether Rich Presence is on.

use gpui::{AnyElement, App, IntoElement};

use crate::{
    features::settings::controls::matches_search,
    i18n::t,
    state::DiscordSettings,
    ui::{AccountCard, ToggleSwitch},
};

const SEARCH_KEYS: [&str; 5] = [
    "settings.discord.enable.title",
    "settings.discord.enable.description",
    "settings.discord.app.title",
    "settings.discord.app.on",
    "settings.discord.app.off",
];

/// The card with the main switch, `None` when the search rules it out.
pub fn discord_card(query: &str, cx: &App) -> Option<AnyElement> {
    let enabled = DiscordSettings::global(cx).read(cx).values().enabled;
    let title = t("settings.discord.app.title");
    let subtitle = t(if enabled {
        "settings.discord.app.on"
    } else {
        "settings.discord.app.off"
    });
    matches_search(query, &[&title, &subtitle], &SEARCH_KEYS).then(|| {
        AccountCard::new("icons/mingcute/discord-fill.svg", title)
            .subtitle(subtitle)
            .action(
                ToggleSwitch::new("discord-enabled", enabled).on_change(|on, _, cx| {
                    DiscordSettings::global(cx).update(cx, |settings, cx| {
                        settings.update_values(|values| values.enabled = on, cx)
                    })
                }),
            )
            .into_any_element()
    })
}
