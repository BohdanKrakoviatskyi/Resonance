//! Port of `shortcuts/store/shortcutsStore.ts` and the defaults of `shortcuts/types.ts`.

use serde_json::{Map, Value};

use super::{
    Notify, field,
    shortcut_matching::{DEFAULT_VOLUME_STEP, is_volume_step, normalize_shortcut_to_english},
    stored_map,
};
use crate::storage;

const STORAGE_KEY: &str = "resonance_shortcuts_settings_v1";

type Defaults = &'static [(&'static str, &'static str)];

const GLOBAL: Defaults = &[("toggleOverlay", "Alt+Shift+O")];

const MAIN_APP: Defaults = &[
    ("playPause", "Space"),
    ("nextTrack", "Control+Right"),
    ("prevTrack", "Control+Left"),
    ("seekForward", "Right"),
    ("seekBackward", "Left"),
    ("volumeUp", "Up"),
    ("volumeDown", "Down"),
    ("toggleMute", "M"),
    ("search", "/"),
    ("toggleQueue", "Q"),
    ("toggleFullscreen", "F"),
];

const MINIPLAYER: Defaults = &[
    ("playPause", "Space"),
    ("nextTrack", "]"),
    ("prevTrack", "["),
    ("likeTrack", "L"),
    ("seekForward", "Right"),
    ("seekBackward", "Left"),
    ("volumeUp", "Up"),
    ("volumeDown", "Down"),
    ("focusMainWindow", "F"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutScope {
    Global,
    MainApp,
    Miniplayer,
}

impl ShortcutScope {
    pub const ALL: [Self; 3] = [Self::Global, Self::MainApp, Self::Miniplayer];

    /// `(action, default)` in the settings order; action names double as i18n keys.
    pub fn defaults(self) -> Defaults {
        match self {
            Self::Global => GLOBAL,
            Self::MainApp => MAIN_APP,
            Self::Miniplayer => MINIPLAYER,
        }
    }

    pub fn default_for(self, action: &str) -> Option<&'static str> {
        self.defaults().iter().find(|d| d.0 == action).map(|d| d.1)
    }

    fn key(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::MainApp => "mainApp",
            Self::Miniplayer => "miniplayer",
        }
    }
}

type Bindings = Vec<(&'static str, String)>;

/// Keyboard shortcuts and the volume key settings.
pub struct Shortcuts {
    bindings: [Bindings; 3],
    is_recording: bool,
    volume_step: f32,
    volume_hold_repeats: bool,
}

global_store!(Shortcuts);

fn default_bindings(scope: ShortcutScope) -> Bindings {
    scope
        .defaults()
        .iter()
        .map(|d| (d.0, d.1.to_owned()))
        .collect()
}

fn normalized(raw: &str, fallback: &str) -> String {
    let value = normalize_shortcut_to_english(raw);
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value
    }
}

impl Shortcuts {
    fn from_stored(saved: &Map<String, Value>) -> Self {
        let bindings = ShortcutScope::ALL.map(|scope| {
            let stored: Map<String, Value> = field(saved, scope.key()).unwrap_or_default();
            scope
                .defaults()
                .iter()
                .map(|(action, default)| {
                    let value = field::<String>(&stored, action)
                        .map_or_else(|| (*default).to_owned(), |raw| normalized(&raw, default));
                    (*action, value)
                })
                .collect()
        });
        Self {
            bindings,
            is_recording: false,
            volume_step: field(saved, "volumeStep")
                .filter(|step| is_volume_step(*step))
                .unwrap_or(DEFAULT_VOLUME_STEP),
            volume_hold_repeats: field(saved, "volumeHoldRepeats").unwrap_or(true),
        }
    }

    pub(super) fn load() -> Self {
        Self::from_stored(&stored_map(STORAGE_KEY))
    }

    /// `(action, accelerator)` of a section, in order.
    pub fn bindings(&self, scope: ShortcutScope) -> &[(&'static str, String)] {
        &self.bindings[scope as usize]
    }

    /// The accelerator of an action; empty when unbound or unknown.
    pub fn get(&self, scope: ShortcutScope, action: &str) -> &str {
        self.bindings(scope)
            .iter()
            .find(|binding| binding.0 == action)
            .map_or("", |binding| binding.1.as_str())
    }

    pub fn toggle_overlay(&self) -> &str {
        self.get(ShortcutScope::Global, "toggleOverlay")
    }

    /// Another action of the same section already bound to `candidate`.
    pub fn conflict(
        &self,
        scope: ShortcutScope,
        action: &str,
        candidate: &str,
    ) -> Option<&'static str> {
        let candidate = normalize_shortcut_to_english(candidate);
        self.bindings(scope)
            .iter()
            .find(|(other, value)| {
                *other != action && !candidate.is_empty() && value.eq_ignore_ascii_case(&candidate)
            })
            .map(|binding| binding.0)
    }

    pub fn is_recording(&self) -> bool {
        self.is_recording
    }

    pub fn volume_step(&self) -> f32 {
        self.volume_step
    }

    pub fn volume_hold_repeats(&self) -> bool {
        self.volume_hold_repeats
    }

    pub fn set_is_recording(&mut self, recording: bool, cx: &mut impl Notify) {
        self.is_recording = recording;
        cx.changed();
    }

    pub fn set_volume_step(&mut self, step: f32, cx: &mut impl Notify) {
        if is_volume_step(step) {
            self.volume_step = step;
            self.save(cx);
        }
    }

    pub fn set_volume_hold_repeats(&mut self, repeats: bool, cx: &mut impl Notify) {
        self.volume_hold_repeats = repeats;
        self.save(cx);
    }

    /// Binds an action; an empty value goes back to the default.
    pub fn set_shortcut(
        &mut self,
        scope: ShortcutScope,
        action: &str,
        raw: &str,
        cx: &mut impl Notify,
    ) {
        let Some(default) = scope.default_for(action) else {
            return;
        };
        if let Some(binding) = self.bindings[scope as usize]
            .iter_mut()
            .find(|b| b.0 == action)
        {
            binding.1 = normalized(raw, default);
        }
        self.save(cx);
    }

    /// Stores the overlay shortcut the recorder captured.
    pub fn commit_global_shortcut(&mut self, action: &str, raw: &str, cx: &mut impl Notify) {
        if GLOBAL.iter().any(|(name, _)| *name == action) {
            self.set_shortcut(ShortcutScope::Global, action, raw, cx);
        }
    }

    pub fn reset_shortcut(&mut self, scope: ShortcutScope, action: &str, cx: &mut impl Notify) {
        if let Some(default) = scope.default_for(action) {
            self.set_shortcut(scope, action, default, cx);
        }
    }

    pub fn reset_section(&mut self, scope: ShortcutScope, cx: &mut impl Notify) {
        self.bindings[scope as usize] = default_bindings(scope);
        self.save(cx);
    }

    pub fn reset_all(&mut self, cx: &mut impl Notify) {
        self.bindings = ShortcutScope::ALL.map(default_bindings);
        self.save(cx);
    }

    fn save(&self, cx: &mut impl Notify) {
        let mut out = Map::new();
        for scope in ShortcutScope::ALL {
            let section: Map<String, Value> = self
                .bindings(scope)
                .iter()
                .map(|(action, value)| ((*action).to_owned(), Value::from(value.as_str())))
                .collect();
            out.insert(scope.key().into(), section.into());
        }
        out.insert("volumeStep".into(), self.volume_step.into());
        out.insert("volumeHoldRepeats".into(), self.volume_hold_repeats.into());
        storage::save(STORAGE_KEY, &out);
        cx.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::{ShortcutScope::*, *};

    fn store() -> Shortcuts {
        super::super::test_data_dir();
        Shortcuts::from_stored(&Map::new())
    }

    #[test]
    fn initializes_with_defaults() {
        let store = store();
        assert_eq!(store.get(Global, "toggleOverlay"), "Alt+Shift+O");
        assert_eq!(store.get(MainApp, "nextTrack"), "Control+Right");
        assert_eq!(store.get(Miniplayer, "likeTrack"), "L");
    }

    #[test]
    fn sets_normalizes_and_resets() {
        let mut store = store();
        store.set_shortcut(Global, "toggleOverlay", "Ctrl+Alt+O", &mut ());
        assert_eq!(store.get(Global, "toggleOverlay"), "Control+Alt+O");
        store.set_shortcut(MainApp, "playPause", "P", &mut ());
        store.reset_shortcut(MainApp, "playPause", &mut ());
        assert_eq!(store.get(MainApp, "playPause"), "Space");
        store.set_shortcut(Miniplayer, "nextTrack", "N", &mut ());
        assert_eq!(
            store.conflict(Miniplayer, "likeTrack", "n"),
            Some("nextTrack")
        );
        store.reset_section(Miniplayer, &mut ());
        assert_eq!(store.get(Miniplayer, "nextTrack"), "]");
        store.reset_all(&mut ());
        assert_eq!(store.get(Global, "toggleOverlay"), "Alt+Shift+O");
    }

    #[test]
    fn stores_the_recorded_overlay_shortcut() {
        let mut store = store();
        store.commit_global_shortcut("toggleOverlay", "Control+Shift+O", &mut ());
        assert_eq!(store.get(Global, "toggleOverlay"), "Control+Shift+O");
    }

    #[test]
    fn accepts_only_offered_volume_steps() {
        let mut store = store();
        store.set_volume_step(0.1, &mut ());
        store.set_volume_step(0.3, &mut ());
        assert_eq!(store.volume_step(), 0.1);
    }
}
