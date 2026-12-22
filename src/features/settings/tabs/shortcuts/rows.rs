//! The actions of a section: names, icons and what the search looks through.

use crate::{
    i18n::t,
    state::{Shortcuts, shortcuts_store::ShortcutScope},
};

/// One bindable action as the tab lists it.
pub struct Row {
    pub scope: ShortcutScope,
    pub action: &'static str,
    pub value: String,
}

/// The sections GPUI can serve: it registers no system-wide shortcuts, so there is no global one.
pub const SCOPES: [ShortcutScope; 2] = [ShortcutScope::MainApp, ShortcutScope::Miniplayer];

/// Every row of every section, in order.
pub fn rows(shortcuts: &Shortcuts) -> Vec<Row> {
    SCOPES
        .into_iter()
        .flat_map(|scope| {
            shortcuts
                .bindings(scope)
                .iter()
                .map(move |(action, value)| Row {
                    scope,
                    action,
                    value: value.clone(),
                })
        })
        .collect()
}

/// The i18n key of an action: `toggleQueue` is `settings.shortcuts.toggle_queue`.
pub fn title_key(action: &str) -> String {
    let mut key = String::from("settings.shortcuts.");
    for letter in action.chars() {
        if letter.is_ascii_uppercase() {
            key.push('_');
        }
        key.push(letter.to_ascii_lowercase());
    }
    key
}

pub fn scope_label_key(scope: ShortcutScope) -> &'static str {
    match scope {
        ShortcutScope::Miniplayer => "settings.shortcuts.scope_overlay",
        _ => "settings.shortcuts.scope_main_app",
    }
}

pub fn icon(action: &str) -> &'static str {
    match action {
        "playPause" => "icons/solar/play.svg",
        "nextTrack" => "icons/solar/skip-next.svg",
        "prevTrack" => "icons/solar/skip-previous.svg",
        "seekForward" => "icons/mingcute/fast-forward-line.svg",
        "seekBackward" => "icons/mingcute/fast-rewind-line.svg",
        "volumeUp" => "icons/solar/volume-loud.svg",
        "volumeDown" => "icons/solar/volume-small.svg",
        "toggleMute" => "icons/solar/volume-cross.svg",
        "search" => "icons/mingcute/search2-line.svg",
        "toggleQueue" => "icons/mingcute/playlist-fill.svg",
        "toggleFullscreen" => "icons/solar/maximize-square.svg",
        "likeTrack" => "icons/mingcute/heart-line.svg",
        _ => "icons/mingcute/external-link-line.svg",
    }
}

impl Row {
    pub fn title(&self) -> gpui::SharedString {
        t(&title_key(self.action))
    }

    /// Whether the title, description, section or binding holds `query`.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        let description = t(&format!("{}_desc", title_key(self.action)));
        [
            self.title().as_ref(),
            description.as_ref(),
            t(scope_label_key(self.scope)).as_ref(),
            self.value.as_str(),
        ]
        .iter()
        .any(|text| text.to_lowercase().contains(&query))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn actions_name_their_keys() {
        assert_eq!(
            super::title_key("toggleFullscreen"),
            "settings.shortcuts.toggle_fullscreen"
        );
    }
}
