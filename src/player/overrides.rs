//! Port of `engine/trackAudioOverrides.ts`: speed, pitch, reverb and EQ remembered per track.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::equalizer::{FLAT_EQ, eq_gains_from_json, normalize_eq_gains};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedPitch {
    pub playback_rate: f32,
    pub pitch_semitones: f32,
    pub is_pitch_linked: bool,
    pub is_reverb_enabled: bool,
    pub reverb_level: f32,
}

impl Default for SpeedPitch {
    fn default() -> Self {
        Self {
            playback_rate: 1.0,
            pitch_semitones: 0.0,
            is_pitch_linked: true,
            is_reverb_enabled: false,
            reverb_level: 0.35,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqSetting {
    pub is_eq_enabled: bool,
    pub eq_gains: Vec<f32>,
}

impl Default for EqSetting {
    fn default() -> Self {
        Self {
            is_eq_enabled: false,
            eq_gains: FLAT_EQ.to_vec(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackAudioOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_pitch: Option<SpeedPitch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eq: Option<EqSetting>,
    /// Unix milliseconds.
    pub updated_at: u64,
}

/// Keyed by track id.
pub type TrackAudioOverrides = HashMap<String, TrackAudioOverride>;

pub const MAX_TRACK_AUDIO_OVERRIDES: usize = 1000;

fn number(value: &Value, key: &str, fallback: f32, min: f32, max: f32) -> f32 {
    value
        .get(key)
        .and_then(Value::as_f64)
        .map_or(fallback, |n| (n as f32).clamp(min, max))
}

fn flag(value: &Value, key: &str, fallback: bool) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

/// `None` when the value is not an object; broken fields take their defaults.
pub fn normalize_speed_pitch(raw: &Value) -> Option<SpeedPitch> {
    raw.is_object().then(|| SpeedPitch {
        playback_rate: number(raw, "playbackRate", 1.0, 0.5, 2.0),
        pitch_semitones: number(raw, "pitchSemitones", 0.0, -12.0, 12.0),
        is_pitch_linked: flag(raw, "isPitchLinked", true),
        is_reverb_enabled: flag(raw, "isReverbEnabled", false),
        reverb_level: number(raw, "reverbLevel", 0.35, 0.0, 1.0),
    })
}

pub fn normalize_eq_setting(raw: &Value) -> Option<EqSetting> {
    raw.is_object().then(|| EqSetting {
        is_eq_enabled: flag(raw, "isEqEnabled", false),
        eq_gains: eq_gains_from_json(raw.get("eqGains").unwrap_or(&Value::Null)),
    })
}

fn prune(overrides: &mut TrackAudioOverrides) {
    if overrides.len() <= MAX_TRACK_AUDIO_OVERRIDES {
        return;
    }
    let mut ages: Vec<(u64, String)> = overrides
        .iter()
        .map(|(id, entry)| (entry.updated_at, id.clone()))
        .collect();
    ages.sort_by(|a, b| b.cmp(a));
    for (_, id) in ages.into_iter().skip(MAX_TRACK_AUDIO_OVERRIDES) {
        overrides.remove(&id);
    }
}

pub fn normalize_overrides(raw: &Value) -> TrackAudioOverrides {
    let mut result = TrackAudioOverrides::new();
    for (id, entry) in raw.as_object().into_iter().flatten() {
        if id.is_empty() || !entry.is_object() {
            continue;
        }
        let speed_pitch = entry.get("speedPitch").and_then(normalize_speed_pitch);
        let eq = entry.get("eq").and_then(normalize_eq_setting);
        if speed_pitch.is_none() && eq.is_none() {
            continue;
        }
        let updated_at = entry
            .get("updatedAt")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as u64;
        result.insert(
            id.clone(),
            TrackAudioOverride {
                speed_pitch,
                eq,
                updated_at,
            },
        );
    }
    prune(&mut result);
    result
}

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

pub fn upsert_speed_pitch(overrides: &mut TrackAudioOverrides, id: &str, value: SpeedPitch) {
    let entry = overrides.entry(id.to_owned()).or_default();
    entry.speed_pitch = Some(value);
    entry.updated_at = now_ms();
    prune(overrides);
}

pub fn upsert_eq(overrides: &mut TrackAudioOverrides, id: &str, value: EqSetting) {
    let entry = overrides.entry(id.to_owned()).or_default();
    entry.eq = Some(EqSetting {
        is_eq_enabled: value.is_eq_enabled,
        eq_gains: normalize_eq_gains(&value.eq_gains),
    });
    entry.updated_at = now_ms();
    prune(overrides);
}

pub fn remove_speed_pitch(overrides: &mut TrackAudioOverrides, id: &str) {
    let Some(entry) = overrides.get_mut(id) else {
        return;
    };
    if entry.speed_pitch.take().is_none() {
        return;
    }
    entry.updated_at = now_ms();
    if entry.eq.is_none() {
        overrides.remove(id);
    }
}

pub fn remove_eq(overrides: &mut TrackAudioOverrides, id: &str) {
    let Some(entry) = overrides.get_mut(id) else {
        return;
    };
    if entry.eq.take().is_none() {
        return;
    }
    entry.updated_at = now_ms();
    if entry.speed_pitch.is_none() {
        overrides.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_invalid_entries() {
        let normalized = normalize_overrides(&json!({
            "bad": null,
            "empty": {"updatedAt": 10},
            "valid": {"eq": {"isEqEnabled": true, "eqGains": [1, 2, 3]}, "updatedAt": 50},
        }));
        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized["valid"].eq.as_ref().unwrap().eq_gains.len(), 10);
    }

    #[test]
    fn caps_the_override_count() {
        let mut many = TrackAudioOverrides::new();
        for i in 0..MAX_TRACK_AUDIO_OVERRIDES + 5 {
            upsert_speed_pitch(&mut many, &format!("t-{i}"), SpeedPitch::default());
        }
        assert_eq!(many.len(), MAX_TRACK_AUDIO_OVERRIDES);
    }

    #[test]
    fn removing_one_half_keeps_the_other() {
        let mut map = TrackAudioOverrides::new();
        upsert_speed_pitch(&mut map, "a", SpeedPitch::default());
        upsert_eq(&mut map, "a", EqSetting::default());
        remove_speed_pitch(&mut map, "a");
        assert!(map["a"].speed_pitch.is_none() && map["a"].eq.is_some());
        remove_eq(&mut map, "a");
        assert!(map.is_empty());
    }
}
