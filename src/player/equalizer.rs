//! Port of `engine/equalizer.ts`: band layout, presets and helpers of the 10-band equalizer.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const EQ_BANDS: [f32; 10] = [
    32., 64., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.,
];
pub const EQ_MIN_DB: f32 = -12.0;
pub const EQ_MAX_DB: f32 = 12.0;
pub const EQ_BAND_Q: f32 = 1.4;
pub const EQ_MAX_CUSTOM_PRESETS: usize = 12;
pub const EQ_PRESET_NAME_MAX: usize = 24;
pub const FLAT_EQ: [f32; 10] = [0.0; 10];

/// `Enhance` improves the whole mix, `Genre` tunes for a style, `Accent` pushes one part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqPresetCategory {
    Enhance,
    Genre,
    Accent,
}

pub const EQ_PRESET_CATEGORIES: [EqPresetCategory; 3] = [
    EqPresetCategory::Enhance,
    EqPresetCategory::Genre,
    EqPresetCategory::Accent,
];

/// A built-in curve.
#[derive(Debug)]
pub struct EqPreset {
    pub id: &'static str,
    pub category: EqPresetCategory,
    pub gains: [f32; 10],
}

/// A curve the user saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqCustomPreset {
    pub id: String,
    pub name: String,
    pub gains: Vec<f32>,
}

macro_rules! presets {
    ($($category:ident $id:literal [$($gain:expr),*];)*) => {
        /// Gains are listed for 32, 64, 125, 250, 500, 1k, 2k, 4k, 8k, 16k.
        pub const EQ_PRESETS: &[EqPreset] = &[
            $(EqPreset { id: $id, category: EqPresetCategory::$category, gains: [$($gain as f32),*] },)*
        ];
    };
}

presets! {
    Enhance "hifi" [2, 1.5, 0.5, 0, -0.5, 0, 0.5, 1.5, 2, 2.5];
    Enhance "clarity" [0, 0, -0.5, -1.5, -1, 0, 1.5, 2, 1.5, 1];
    Enhance "warmth" [1.5, 2, 1.5, 0.5, 0, 0, -0.5, -1, -1, -1.5];
    Enhance "spacious" [1, 1, 0, -1, -1.5, -1, 0, 1, 2, 2.5];
    Enhance "headphones" [2.5, 2, 1, 0, -0.5, 0, 1, 1.5, 0.5, -0.5];
    Enhance "laptop" [-4, -1, 2, 2.5, 1, 0, 1, 1.5, 1, 0];
    Enhance "night" [-2, -1.5, -0.5, 0, 0.5, 1, 1, 0, -1, -2];
    Enhance "punch" [1, 2, 1.5, 0, -1.5, -0.5, 1, 1.5, 0.5, 0];
    Enhance "smooth" [0.5, 0.5, 0.5, 0, 0, 0, -1, -2, -1, 0];
    Genre "pop" [-1, 0, 1.5, 2.5, 2, 0.5, -0.5, 0, 1, 1.5];
    Genre "rock" [3, 2.5, 1, -0.5, -1, -0.5, 1, 2, 2.5, 2.5];
    Genre "hiphop" [4, 3.5, 1.5, 0.5, -0.5, -0.5, 0.5, 0, 1, 1.5];
    Genre "electronic" [3.5, 3, 1, 0, -1.5, 0, 1, 1, 2.5, 3];
    Genre "jazz" [2, 1.5, 0.5, 1, -1, -1, 0, 1, 1.5, 2];
    Genre "classical" [2, 1.5, 1, 0.5, 0, 0, 0, 1, 1.5, 2];
    Genre "acoustic" [1.5, 1, 1, 1.5, 0.5, 0.5, 1, 1.5, 1, 0.5];
    Genre "rnb" [3, 3, 1.5, 0, -1, 0, 1, 1, 1.5, 2];
    Genre "lofi" [1, 1.5, 2, 1, 0, -0.5, -1.5, -2.5, -4, -6];
    Accent "bass" [6, 5, 4, 2, 0, 0, 0, 0, 0, 0];
    Accent "deep_bass" [9, 8, 5, 1, -1, 0, 0, 0, 0, 0];
    Accent "less_bass" [-6, -5, -3, -1, 0, 0, 0, 0, 0, 0];
    Accent "vocal" [-2, -2, -1, 0, 2, 4, 4, 2, 0, -1];
    Accent "treble" [0, 0, 0, 0, 0, 0, 2, 4, 5, 6];
    Accent "loudness" [5, 4, 2, 0, -1, 0, 0, 2, 4, 5];
}

/// Ten clamped gains; flat when the input does not have exactly ten.
pub fn normalize_eq_gains(gains: &[f32]) -> Vec<f32> {
    if gains.len() != EQ_BANDS.len() {
        return FLAT_EQ.to_vec();
    }
    gains
        .iter()
        .map(|gain| {
            if gain.is_finite() {
                clamp_eq_gain(*gain)
            } else {
                0.0
            }
        })
        .collect()
}

/// [`normalize_eq_gains`] of a stored json value.
pub fn eq_gains_from_json(value: &Value) -> Vec<f32> {
    match value.as_array() {
        Some(items) => normalize_eq_gains(
            &items
                .iter()
                .map(|item| item.as_f64().map_or(0.0, |gain| gain as f32))
                .collect::<Vec<_>>(),
        ),
        None => FLAT_EQ.to_vec(),
    }
}

fn normalize_preset(id: &str, name: &str, gains: Vec<f32>) -> Option<EqCustomPreset> {
    let name = name.trim();
    (!name.is_empty()).then(|| EqCustomPreset {
        id: id.to_owned(),
        name: name.chars().take(EQ_PRESET_NAME_MAX).collect(),
        gains,
    })
}

/// Drops unnamed presets, trims names and caps the list.
pub fn normalize_eq_custom_presets(presets: &[EqCustomPreset]) -> Vec<EqCustomPreset> {
    presets
        .iter()
        .filter_map(|p| normalize_preset(&p.id, &p.name, normalize_eq_gains(&p.gains)))
        .take(EQ_MAX_CUSTOM_PRESETS)
        .collect()
}

/// [`normalize_eq_custom_presets`] of a stored json value; broken entries are dropped.
pub fn eq_presets_from_json(value: &Value) -> Vec<EqCustomPreset> {
    value.as_array().map_or_else(Vec::new, |items| {
        items
            .iter()
            .filter_map(|item| {
                normalize_preset(
                    item.get("id")?.as_str()?,
                    item.get("name")?.as_str()?,
                    eq_gains_from_json(item.get("gains").unwrap_or(&Value::Null)),
                )
            })
            .take(EQ_MAX_CUSTOM_PRESETS)
            .collect()
    })
}

/// Snaps to half a dB inside the range.
pub fn clamp_eq_gain(db: f32) -> f32 {
    ((db * 2.0 + 0.5).floor() / 2.0).clamp(EQ_MIN_DB, EQ_MAX_DB)
}

pub fn is_eq_flat(gains: &[f32]) -> bool {
    gains.iter().all(|gain| gain.abs() < 0.01)
}

pub fn is_eq_active(enabled: bool, gains: &[f32]) -> bool {
    enabled && !is_eq_flat(gains)
}

pub fn same_eq_gains(a: &[f32], b: &[f32]) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, gain)| (gain - b.get(i).copied().unwrap_or(0.0)).abs() < 0.01)
}

pub fn find_eq_preset(gains: &[f32]) -> Option<&'static EqPreset> {
    EQ_PRESETS
        .iter()
        .find(|preset| same_eq_gains(&preset.gains, gains))
}

pub fn find_eq_custom_preset<'a>(
    presets: &'a [EqCustomPreset],
    gains: &[f32],
) -> Option<&'a EqCustomPreset> {
    presets
        .iter()
        .find(|preset| same_eq_gains(&preset.gains, gains))
}

/// Boosts would clip a mastered track: the chain is pulled down by the loudest one.
pub fn eq_preamp_db(gains: &[f32]) -> f32 {
    -gains.iter().copied().fold(0.0, f32::max)
}

/// "32", "1k", "16k".
pub fn format_eq_frequency(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{}k", hz / 1000.0)
    } else {
        format!("{hz}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn preset(id: &str) -> Vec<f32> {
        EQ_PRESETS
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .gains
            .to_vec()
    }

    fn flat_with(first: f32) -> Vec<f32> {
        let mut gains = FLAT_EQ.to_vec();
        gains[0] = first;
        gains
    }

    #[test]
    fn preset_ids_are_unique_and_curves_stay_in_range() {
        let ids: std::collections::HashSet<_> = EQ_PRESETS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), EQ_PRESETS.len());
        for preset in EQ_PRESETS {
            assert_eq!(normalize_eq_gains(&preset.gains), preset.gains.to_vec());
            if preset.category == EqPresetCategory::Enhance {
                assert!(preset.gains.iter().all(|g| g.abs() <= 4.0));
            }
        }
    }

    #[test]
    fn drops_broken_custom_presets_and_caps_the_list() {
        let valid = json!({"id": "a", "name": "  Mine  ", "gains": flat_with(1.0)});
        let parsed = eq_presets_from_json(&json!([valid, {"id": "b", "name": ""}, null, "x"]));
        assert_eq!(
            parsed,
            vec![EqCustomPreset {
                id: "a".into(),
                name: "Mine".into(),
                gains: flat_with(1.0)
            }]
        );
        let many = Value::Array(vec![valid; 20]);
        assert_eq!(eq_presets_from_json(&many).len(), EQ_MAX_CUSTOM_PRESETS);
        assert!(eq_presets_from_json(&Value::Null).is_empty());
    }

    #[test]
    fn clamps_and_snaps_gains_to_half_a_db() {
        assert_eq!(clamp_eq_gain(20.0), 12.0);
        assert_eq!(clamp_eq_gain(-20.0), -12.0);
        assert_eq!(clamp_eq_gain(3.3), 3.5);
    }

    #[test]
    fn falls_back_to_flat_on_a_broken_value() {
        assert_eq!(eq_gains_from_json(&Value::Null), FLAT_EQ.to_vec());
        assert_eq!(normalize_eq_gains(&[1.0, 2.0]), FLAT_EQ.to_vec());
        assert_eq!(normalize_eq_gains(&flat_with(f32::NAN)), FLAT_EQ.to_vec());
    }

    #[test]
    fn matches_presets_and_computes_the_preamp() {
        let bass = preset("bass");
        assert!(!is_eq_active(true, &FLAT_EQ));
        assert!(!is_eq_active(false, &bass));
        assert!(is_eq_active(true, &bass));
        assert_eq!(find_eq_preset(&bass).map(|p| p.id), Some("bass"));
        assert!(find_eq_preset(&flat_with(1.0)).is_none());
        assert_eq!(eq_preamp_db(&bass), -6.0);
        assert_eq!(eq_preamp_db(&flat_with(-3.0)), 0.0);
    }
}
