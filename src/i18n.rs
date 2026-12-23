//! Port of `src/languages`: flattened json dictionaries with an English fallback.

use std::{
    collections::HashMap,
    sync::{LazyLock, RwLock},
};

use gpui::SharedString;
use serde_json::Value;

use crate::{assets::Assets, storage};

const STORAGE_KEY: &str = "resonance_locale";

/// Locale code, its own name, and the regional flag emoji, in the picker's order.
pub const LOCALES: [(&str, &str, &str); 11] = [
    ("en", "English", "🇬🇧"),
    ("es", "Español", "🇪🇸"),
    ("ru", "Русский", "🇷🇺"),
    ("uk", "Українська", "🇺🇦"),
    ("de", "Deutsch", "🇩🇪"),
    ("it", "Italiano", "🇮🇹"),
    ("fr", "Français", "🇫🇷"),
    ("pl", "Polski", "🇵🇱"),
    ("tr", "Türkçe", "🇹🇷"),
    ("pt", "Português (Brasil)", "🇧🇷"),
    ("id", "Bahasa Indonesia", "🇮🇩"),
];

type Dictionary = HashMap<String, SharedString>;

static ENGLISH: LazyLock<Dictionary> = LazyLock::new(|| dictionary("en"));
static ACTIVE: LazyLock<RwLock<(&'static str, Dictionary)>> = LazyLock::new(|| {
    let code = stored_locale();
    RwLock::new((code, dictionary(code)))
});

fn flatten(prefix: &str, value: &Value, out: &mut Dictionary) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                flatten(&path, value, out);
            }
        }
        Value::String(text) => {
            out.insert(prefix.to_owned(), text.clone().into());
        }
        _ => {}
    }
}

fn dictionary(code: &str) -> Dictionary {
    let mut out = Dictionary::new();
    match Assets::get(&format!("locales/{code}.json")).map(|file| serde_json::from_slice(&file.data)) {
        Some(Ok(value)) => flatten("", &value, &mut out),
        Some(Err(error)) => log::error!("locale {code}: {error}"),
        None => log::error!("locale {code} is missing"),
    }
    out
}

fn known(code: &str) -> Option<&'static str> {
    let code = if code == "ua" { "uk" } else { code };
    LOCALES.iter().map(|locale| locale.0).find(|locale| *locale == code)
}

fn stored_locale() -> &'static str {
    storage::load::<String>(STORAGE_KEY)
        .and_then(|code| known(&code))
        .or_else(|| {
            let system = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).ok()?;
            known(&system.get(..2)?.to_lowercase())
        })
        .unwrap_or("en")
}

pub fn locale() -> &'static str {
    ACTIVE.read().map_or("en", |active| active.0)
}

/// Switches the language; the caller refreshes windows (`cx.refresh_windows()`).
pub fn set_locale(code: &str) {
    let Some(code) = known(code) else { return };
    storage::save(STORAGE_KEY, &code);
    if let Ok(mut active) = ACTIVE.write() {
        *active = (code, dictionary(code));
    }
}

/// `t("library.liked_songs")`: the active locale, then English, then the key.
pub fn t(key: &str) -> SharedString {
    ACTIVE
        .read()
        .ok()
        .and_then(|active| active.1.get(key).cloned())
        .or_else(|| ENGLISH.get(key).cloned())
        .unwrap_or_else(|| key.to_owned().into())
}

/// `t` with `{name}` placeholders filled in.
pub fn t_with(key: &str, values: &[(&str, &str)]) -> SharedString {
    let mut text = t(key).to_string();
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text.into()
}
