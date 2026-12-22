//! Port of `shortcuts/utils/{shortcutMatching,volumeStep}.ts` and `overlay/lib/shortcutUtils.ts`.

use gpui::Keystroke;

const MAC: bool = cfg!(target_os = "macos");

pub const VOLUME_STEP_OPTIONS: [f32; 4] = [0.01, 0.02, 0.05, 0.1];
pub const DEFAULT_VOLUME_STEP: f32 = 0.05;

pub fn is_volume_step(value: f32) -> bool {
    VOLUME_STEP_OPTIONS.contains(&value)
}

pub fn step_volume_level(level: f32, direction: i8, step: f32) -> f32 {
    let next = (level + f32::from(direction) * step).clamp(0., 1.);
    (next * 100.).round() / 100.
}

/// Cyrillic keys (ЙЦУКЕН, with the Ukrainian additions) to the QWERTY key at the same place.
fn qwerty(key: &str) -> Option<&'static str> {
    const PAIRS: [(char, &str); 37] = [
        ('й', "Q"),
        ('ц', "W"),
        ('у', "E"),
        ('к', "R"),
        ('е', "T"),
        ('н', "Y"),
        ('г', "U"),
        ('ш', "I"),
        ('щ', "O"),
        ('з', "P"),
        ('х', "["),
        ('ъ', "]"),
        ('ф', "A"),
        ('ы', "S"),
        ('в', "D"),
        ('а', "F"),
        ('п', "G"),
        ('р', "H"),
        ('о', "J"),
        ('л', "K"),
        ('д', "L"),
        ('ж', ";"),
        ('э', "'"),
        ('я', "Z"),
        ('ч', "X"),
        ('с', "C"),
        ('м', "V"),
        ('и', "B"),
        ('т', "N"),
        ('ь', "M"),
        ('б', ","),
        ('ю', "."),
        ('ё', "`"),
        ('і', "S"),
        ('ї', "]"),
        ('є', "'"),
        ('ґ', "\\"),
    ];
    let mut chars = key.chars();
    let (first, rest) = (chars.next()?, chars.next());
    if rest.is_some() {
        return None;
    }
    PAIRS.iter().find(|pair| pair.0 == first).map(|pair| pair.1)
}

pub fn split_shortcut_parts(shortcut: &str) -> Vec<&str> {
    shortcut
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn modifier(lower: &str) -> Option<&'static str> {
    match lower {
        "control" | "ctrl" | "commandorcontrol" => Some("Control"),
        "alt" | "option" => Some("Alt"),
        "shift" => Some("Shift"),
        "command" | "cmd" | "meta" | "super" => Some("Command"),
        _ => None,
    }
}

/// Canonical English accelerator: modifiers in the order typed, then the key.
pub fn normalize_shortcut_to_english(shortcut: &str) -> String {
    let mut modifiers: Vec<String> = Vec::new();
    let mut main = None;
    for part in split_shortcut_parts(shortcut) {
        let lower = part.to_lowercase();
        if let Some(name) = modifier(&lower) {
            if !modifiers.iter().any(|m| m == name) {
                modifiers.push(name.into());
            }
        } else {
            main = Some(match qwerty(&lower) {
                Some(key) => key.to_owned(),
                None if lower == "space" => "Space".into(),
                None if lower == "plus" => "Plus".into(),
                None => part.to_uppercase(),
            });
        }
    }
    modifiers.extend(main);
    modifiers.join("+")
}

pub fn has_modifier(shortcut: &str) -> bool {
    split_shortcut_parts(shortcut)
        .iter()
        .any(|part| modifier(&part.to_lowercase()).is_some())
}

fn english_key(key: &str) -> Option<String> {
    let named = match key {
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "enter" => "Return",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "space" | " " => "Space",
        "+" => "Plus",
        "control" | "shift" | "alt" | "platform" | "function" | "" => return None,
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    if let Some(mapped) = qwerty(&key.to_lowercase()) {
        return Some(mapped.into());
    }
    let is_function =
        key.len() > 1 && key.starts_with('f') && key[1..].bytes().all(|byte| byte.is_ascii_digit());
    let is_single = key.len() == 1 && key.bytes().all(|byte| byte.is_ascii_graphic());
    (is_function || is_single).then(|| key.to_uppercase())
}

/// The accelerator a key press spells; `None` for a lone modifier or an unsupported key.
pub fn accelerator_from_keystroke(keystroke: &Keystroke) -> Option<String> {
    let key = english_key(&keystroke.key)?;
    let modifiers = &keystroke.modifiers;
    let mut parts = Vec::new();
    for (held, name) in [
        (modifiers.control, "Control"),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
        (modifiers.platform, "Command"),
    ] {
        if held {
            parts.push(name.to_owned());
        }
    }
    parts.push(key);
    Some(normalize_shortcut_to_english(&parts.join("+")))
}

/// Layout independent, modifiers must match exactly.
pub fn matches_shortcut(keystroke: &Keystroke, target: &str) -> bool {
    let target = normalize_shortcut_to_english(target);
    !target.is_empty()
        && accelerator_from_keystroke(keystroke)
            .is_some_and(|pressed| pressed.eq_ignore_ascii_case(&target))
}

pub fn format_accelerator_for_display(accelerator: &str) -> String {
    if accelerator.is_empty() {
        return "None".into();
    }
    split_shortcut_parts(accelerator)
        .into_iter()
        .map(|part| match modifier(&part.to_lowercase()) {
            Some("Control") => "Ctrl",
            Some("Command") if MAC => "Cmd",
            Some("Command") => "Win",
            Some("Alt") if MAC => "Opt",
            Some(name) => name,
            None if part.eq_ignore_ascii_case("space") => "Space",
            None => part,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Keycap labels, e.g. `["⇧", "Ctrl", "L"]`.
pub fn accelerator_keycaps(accelerator: &str) -> Vec<String> {
    if accelerator.is_empty() {
        return vec!["None".into()];
    }
    split_shortcut_parts(accelerator)
        .into_iter()
        .map(|part| {
            let lower = part.to_lowercase();
            match modifier(&lower) {
                Some("Control") => "Ctrl",
                Some("Command") if MAC => "⌘",
                Some("Command") => "Win",
                Some("Alt") if MAC => "⌥",
                Some("Shift") if MAC => "⇧",
                Some(name) => name,
                None => match lower.as_str() {
                    "space" => "Space",
                    "right" | "arrowright" => "Right",
                    "left" | "arrowleft" => "Left",
                    "up" | "arrowup" => "Up",
                    "down" | "arrowdown" => "Down",
                    _ => part,
                },
            }
            .to_owned()
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyCapDisplay {
    pub label: String,
    pub symbol: Option<&'static str>,
    pub is_modifier: bool,
}

/// Label and symbol of one accelerator part, for the recorder's keycaps.
pub fn key_display(part: &str) -> KeyCapDisplay {
    let cap = |label: &str, symbol, is_modifier| KeyCapDisplay {
        label: label.into(),
        symbol,
        is_modifier,
    };
    match part.to_lowercase().as_str() {
        "control" | "ctrl" | "commandorcontrol" => {
            cap(if MAC { "Control" } else { "Ctrl" }, Some("⌃"), true)
        }
        "alt" | "option" => cap(if MAC { "Option" } else { "Alt" }, Some("⌥"), true),
        "shift" => cap("Shift", Some("⇧"), true),
        "command" | "cmd" | "meta" => cap(
            if MAC { "Cmd" } else { "Win" },
            Some(if MAC { "⌘" } else { "⊞" }),
            true,
        ),
        "return" | "enter" => cap("Enter", Some("↵"), false),
        "space" => cap("Space", Some("␣"), false),
        "plus" => cap("+", None, false),
        _ => cap(&part.to_uppercase(), None, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(source: &'static str) -> Keystroke {
        Keystroke::parse(source).unwrap()
    }

    #[test]
    fn matches_keys_and_modifiers_exactly() {
        assert!(matches_shortcut(&press("space"), "Space"));
        assert!(!matches_shortcut(&press("ctrl-space"), "Space"));
        assert!(matches_shortcut(&press("m"), "M"));
        assert!(matches_shortcut(
            &press("ctrl-shift-up"),
            "Control+Shift+Up"
        ));
        assert!(matches_shortcut(&press("ctrl-right"), "Control+Right"));
        assert!(!matches_shortcut(&press("right"), "Control+Right"));
        assert!(!matches_shortcut(&press("m"), ""));
    }

    #[test]
    fn maps_cyrillic_to_qwerty() {
        assert_eq!(normalize_shortcut_to_english("Alt+Shift+Щ"), "Alt+Shift+O");
        assert_eq!(normalize_shortcut_to_english("Ctrl+Alt+L"), "Control+Alt+L");
        assert!(has_modifier("Alt+L") && !has_modifier("L"));
    }

    #[test]
    fn formats_for_display() {
        assert_eq!(format_accelerator_for_display(""), "None");
        assert_eq!(
            format_accelerator_for_display("Control+Space"),
            "Ctrl + Space"
        );
        assert_eq!(accelerator_keycaps("Control+Right"), ["Ctrl", "Right"]);
    }

    #[test]
    fn steps_volume_within_bounds() {
        assert_eq!(step_volume_level(0.98, 1, 0.05), 1.);
        assert_eq!(step_volume_level(0.5, -1, 0.1), 0.4);
    }
}
