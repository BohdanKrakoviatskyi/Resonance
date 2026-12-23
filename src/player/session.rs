//! The persisted session and resume position, under the original storage keys.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{
    equalizer::{eq_gains_from_json, eq_presets_from_json},
    overrides::{
        EqSetting, SpeedPitch, normalize_eq_setting, normalize_overrides, normalize_speed_pitch,
    },
    state::{PlayerState, PlayerStatus, SYSTEM_DEFAULT_DEVICE_ID},
};

pub const SESSION_KEY: &str = "resonance_player_session_v2";
pub const RESUME_KEY: &str = "resonance_player_resume_v1";
pub const RESUME_SAVE_INTERVAL_MS: u64 = 10_000;

/// What `resonance_player_session_v2` holds. The queue is left out unless the session is resumed.
pub fn serialize(state: &PlayerState) -> Value {
    let mut out = Map::new();
    if state.resume_on_start {
        out.insert("queue".into(), json!(state.queue));
        out.insert(
            "currentIndex".into(),
            json!(state.current_index.map_or(-1, |i| i as i64)),
        );
        out.insert("playbackContext".into(), json!(state.context.as_deref()));
        out.insert(
            "playbackContextCover".into(),
            json!(state.context_cover.as_deref()),
        );
        out.insert("durationMs".into(), json!(state.duration_ms));
    }
    let rest = json!({
        "repeat": state.repeat,
        "shuffle": state.shuffle,
        "volume": state.volume,
        "audioQuality": state.audio_quality,
        "miniPlayerStyle": state.mini_player_style,
        "audioOutputDeviceId": state.output_device,
        "pauseOnDeviceChange": state.pause_on_device_change,
        "autoplaySimilar": state.autoplay_similar,
        "trackDoubleClickBehavior": state.double_click,
        "defaultPlaybackContext": if state.resume_on_start { "resume" } else { "empty" },
        "playbackRate": state.playback_rate,
        "pitchSemitones": state.pitch_semitones,
        "isPitchLinked": state.pitch_linked,
        "keepSpeedAcrossTracks": state.keep_speed_across_tracks,
        "isReverbEnabled": state.reverb_enabled,
        "reverbLevel": state.reverb_level,
        "isEqEnabled": state.eq_enabled,
        "eqGains": state.eq_gains,
        "eqCustomPresets": state.eq_custom_presets,
        "globalSpeedPitch": state.global_speed_pitch,
        "globalEq": state.global_eq,
        "trackAudioOverrides": state.track_overrides,
    });
    if let Value::Object(rest) = rest {
        out.extend(rest);
    }
    Value::Object(out)
}

/// What `resonance_player_resume_v1` holds, `None` when it should be removed.
pub fn resume_value(state: &PlayerState) -> Option<Value> {
    let track = state.current_track().filter(|_| state.resume_on_start)?;
    Some(json!({ "trackId": track.id, "positionMs": state.position_ms }))
}

fn read<T: DeserializeOwned>(raw: &Value, key: &str, into: &mut T) {
    if let Some(value) = raw
        .get(key)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
    {
        *into = value;
    }
}

/// The state after a restart: broken fields take their defaults, a saved track comes back paused.
pub fn restore(session: Option<&Value>, resume: Option<&Value>) -> PlayerState {
    let mut state = PlayerState::default();
    let Some(raw) = session else { return state };
    state.resume_on_start =
        raw.get("defaultPlaybackContext").and_then(Value::as_str) != Some("empty");
    read(raw, "repeat", &mut state.repeat);
    read(raw, "shuffle", &mut state.shuffle);
    read(raw, "volume", &mut state.volume);
    state.volume = state.volume.clamp(0.0, 1.0);
    read(raw, "audioQuality", &mut state.audio_quality);
    read(raw, "miniPlayerStyle", &mut state.mini_player_style);
    read(raw, "audioOutputDeviceId", &mut state.output_device);
    if state.output_device.is_empty() {
        state.output_device = SYSTEM_DEFAULT_DEVICE_ID.to_owned();
    }
    read(
        raw,
        "pauseOnDeviceChange",
        &mut state.pause_on_device_change,
    );
    read(raw, "autoplaySimilar", &mut state.autoplay_similar);
    read(raw, "trackDoubleClickBehavior", &mut state.double_click);
    read(raw, "playbackRate", &mut state.playback_rate);
    read(raw, "pitchSemitones", &mut state.pitch_semitones);
    read(raw, "isPitchLinked", &mut state.pitch_linked);
    read(
        raw,
        "keepSpeedAcrossTracks",
        &mut state.keep_speed_across_tracks,
    );
    read(raw, "isReverbEnabled", &mut state.reverb_enabled);
    read(raw, "reverbLevel", &mut state.reverb_level);
    read(raw, "isEqEnabled", &mut state.eq_enabled);
    let field = |key: &str| raw.get(key).unwrap_or(&Value::Null);
    state.eq_gains = eq_gains_from_json(field("eqGains"));
    state.eq_custom_presets = eq_presets_from_json(field("eqCustomPresets"));
    state.global_speed_pitch =
        normalize_speed_pitch(field("globalSpeedPitch")).unwrap_or(SpeedPitch {
            playback_rate: state.playback_rate,
            pitch_semitones: state.pitch_semitones,
            is_pitch_linked: state.pitch_linked,
            is_reverb_enabled: state.reverb_enabled,
            reverb_level: state.reverb_level,
        });
    state.global_eq = normalize_eq_setting(field("globalEq")).unwrap_or_else(|| EqSetting {
        is_eq_enabled: state.eq_enabled,
        eq_gains: state.eq_gains.clone(),
    });
    state.track_overrides = normalize_overrides(field("trackAudioOverrides"));

    if state.resume_on_start {
        read(raw, "queue", &mut state.queue);
        state.current_index = raw
            .get("currentIndex")
            .and_then(Value::as_u64)
            .map(|i| i as usize)
            .filter(|i| *i < state.queue.len());
        let text = |key: &str| {
            raw.get(key)
                .and_then(Value::as_str)
                .map(|s| s.to_owned().into())
        };
        state.context = text("playbackContext");
        state.context_cover = text("playbackContextCover");
        read(raw, "durationMs", &mut state.duration_ms);
        if let Some(id) = state.current_track().map(|t| t.id.clone()) {
            state.status = PlayerStatus::Paused;
            if let Some(resume) = resume
                && resume.get("trackId").and_then(Value::as_str) == Some(id.as_str())
            {
                read(resume, "positionMs", &mut state.position_ms);
            }
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::super::queue::tests::track;
    use super::*;

    fn playing() -> PlayerState {
        PlayerState {
            queue: vec![track("a"), track("b")],
            current_index: Some(1),
            status: PlayerStatus::Playing,
            position_ms: 4200,
            duration_ms: 180_000,
            context: Some("playlist:p".into()),
            ..PlayerState::default()
        }
    }

    #[test]
    fn restores_the_queue_paused_at_the_resume_position() {
        let state = playing();
        let restored = restore(Some(&serialize(&state)), resume_value(&state).as_ref());
        assert_eq!(restored.status, PlayerStatus::Paused);
        assert_eq!(restored.current_track().map(|t| t.id.as_str()), Some("b"));
        assert_eq!(restored.position_ms, 4200);
        assert_eq!(restored.context.as_deref(), Some("playlist:p"));
    }

    #[test]
    fn a_stale_position_is_not_restored_onto_another_track() {
        let state = playing();
        let resume = json!({"trackId": "a", "positionMs": 999});
        assert_eq!(
            restore(Some(&serialize(&state)), Some(&resume)).position_ms,
            0
        );
    }

    #[test]
    fn without_resume_the_queue_is_not_kept() {
        let state = PlayerState {
            resume_on_start: false,
            volume: 0.5,
            ..playing()
        };
        let value = serialize(&state);
        assert!(value.get("queue").is_none());
        assert!(resume_value(&state).is_none());
        let restored = restore(Some(&value), None);
        assert!(restored.queue.is_empty() && !restored.resume_on_start);
        assert_eq!(restored.volume, 0.5);
    }

    #[test]
    fn broken_fields_fall_back() {
        let restored = restore(
            Some(&json!({"playbackRate": "x", "eqGains": [1], "repeat": "never"})),
            None,
        );
        assert_eq!(restored.playback_rate, 1.0);
        assert_eq!(restored.eq_gains.len(), 10);
        assert_eq!(restored.status, PlayerStatus::Idle);
    }
}
