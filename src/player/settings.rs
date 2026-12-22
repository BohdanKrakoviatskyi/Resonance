//! Speed, pitch, reverb and EQ setters: the session slice of the store plus the engine's linking
//! of speed and pitch. A track with saved settings keeps them; otherwise they are global.

use super::{
    equalizer::{
        EQ_MAX_CUSTOM_PRESETS, EQ_PRESET_NAME_MAX, EqCustomPreset, normalize_eq_custom_presets,
        normalize_eq_gains,
    },
    overrides::{self, EqSetting, SpeedPitch},
    queue::Core,
};

fn round_to(value: f32, decimals: i32) -> f32 {
    let scale = 10f64.powi(decimals);
    ((f64::from(value) * scale).round() / scale) as f32
}

fn semitones_of(rate: f32) -> f32 {
    round_to(12.0 * rate.log2(), 1)
}

impl Core {
    fn speed_pitch(&self) -> SpeedPitch {
        SpeedPitch {
            playback_rate: self.state.playback_rate,
            pitch_semitones: self.state.pitch_semitones,
            is_pitch_linked: self.state.pitch_linked,
            is_reverb_enabled: self.state.reverb_enabled,
            reverb_level: self.state.reverb_level,
        }
    }

    fn eq_setting(&self) -> EqSetting {
        EqSetting {
            is_eq_enabled: self.state.eq_enabled,
            eq_gains: self.state.eq_gains.clone(),
        }
    }

    fn apply_speed_pitch(&mut self, value: SpeedPitch) {
        self.state.playback_rate = value.playback_rate;
        self.state.pitch_semitones = value.pitch_semitones;
        self.state.pitch_linked = value.is_pitch_linked;
        self.state.reverb_enabled = value.is_reverb_enabled;
        self.state.reverb_level = value.reverb_level;
    }

    fn current_id(&self) -> Option<String> {
        self.state.current_track().map(|t| t.id.clone())
    }

    fn store_speed_pitch(&mut self) {
        let next = self.speed_pitch();
        match self.current_id() {
            Some(id) if self.state.has_saved_speed_pitch() => {
                overrides::upsert_speed_pitch(&mut self.state.track_overrides, &id, next)
            }
            _ => self.state.global_speed_pitch = next,
        }
    }

    fn store_eq(&mut self) {
        let next = self.eq_setting();
        match self.current_id() {
            Some(id) if self.state.has_saved_eq() => {
                overrides::upsert_eq(&mut self.state.track_overrides, &id, next)
            }
            _ => self.state.global_eq = next,
        }
    }

    pub fn set_playback_rate(&mut self, rate: f32) {
        let rate = round_to(rate, 2).clamp(0.5, 2.0);
        if self.state.pitch_linked {
            self.state.pitch_semitones = semitones_of(rate);
        }
        self.state.playback_rate = rate;
        self.store_speed_pitch();
    }

    pub fn set_pitch_semitones(&mut self, semitones: f32) {
        let semitones = round_to(semitones, 1).clamp(-12.0, 12.0);
        if self.state.pitch_linked {
            self.state.playback_rate = round_to(2f32.powf(semitones / 12.0), 2).clamp(0.5, 2.0);
        }
        self.state.pitch_semitones = semitones;
        self.store_speed_pitch();
    }

    pub fn set_pitch_linked(&mut self, linked: bool) {
        self.state.pitch_linked = linked;
        if linked {
            self.state.pitch_semitones = semitones_of(self.state.playback_rate);
        }
        self.store_speed_pitch();
    }

    pub fn set_reverb_enabled(&mut self, enabled: bool) {
        self.state.reverb_enabled = enabled;
        self.store_speed_pitch();
    }

    pub fn set_reverb_level(&mut self, level: f32) {
        self.state.reverb_level = level.clamp(0.0, 1.0);
        self.store_speed_pitch();
    }

    pub fn set_eq_enabled(&mut self, enabled: bool) {
        self.state.eq_enabled = enabled;
        self.store_eq();
    }

    pub fn set_eq_gains(&mut self, gains: &[f32]) {
        self.state.eq_gains = normalize_eq_gains(gains);
        self.store_eq();
    }

    pub fn reset_speed_and_pitch(&mut self) {
        self.state.playback_rate = 1.0;
        self.state.pitch_semitones = 0.0;
        self.store_speed_pitch();
    }

    pub fn set_track_speed_pitch_saved(&mut self, saved: bool) {
        let Some(id) = self.current_id() else { return };
        let current = self.speed_pitch();
        if saved {
            overrides::upsert_speed_pitch(&mut self.state.track_overrides, &id, current);
        } else {
            self.state.global_speed_pitch = current;
            overrides::remove_speed_pitch(&mut self.state.track_overrides, &id);
        }
    }

    pub fn set_track_eq_saved(&mut self, saved: bool) {
        let Some(id) = self.current_id() else { return };
        let current = self.eq_setting();
        if saved {
            overrides::upsert_eq(&mut self.state.track_overrides, &id, current);
        } else {
            self.state.global_eq = current;
            overrides::remove_eq(&mut self.state.track_overrides, &id);
        }
    }

    /// The settings a track starts with (`applyTrackAudioSettings`).
    pub fn apply_track_audio_settings(&mut self, id: &str, is_new_track: bool) {
        let entry = self.state.track_overrides.get(id);
        let speed_pitch = entry.and_then(|o| o.speed_pitch);
        let eq = entry
            .and_then(|o| o.eq.clone())
            .unwrap_or_else(|| self.state.global_eq.clone());
        if let Some(value) = speed_pitch {
            self.apply_speed_pitch(value);
        } else if is_new_track {
            if !self.state.keep_speed_across_tracks {
                self.state.global_speed_pitch.playback_rate = 1.0;
                self.state.global_speed_pitch.pitch_semitones = 0.0;
            }
            self.apply_speed_pitch(self.state.global_speed_pitch);
        }
        self.state.eq_enabled = eq.is_eq_enabled;
        self.state.eq_gains = eq.eq_gains;
    }

    /// Saves the current curve under a name; the same name overwrites, the list is capped.
    pub fn save_eq_preset(&mut self, name: &str) {
        let name: String = name.trim().chars().take(EQ_PRESET_NAME_MAX).collect();
        if name.is_empty() {
            return;
        }
        let lower = name.to_lowercase();
        let mut presets: Vec<EqCustomPreset> = self
            .state
            .eq_custom_presets
            .iter()
            .filter(|p| p.name.to_lowercase() != lower)
            .cloned()
            .collect();
        if presets.len() >= EQ_MAX_CUSTOM_PRESETS {
            return;
        }
        presets.push(EqCustomPreset {
            id: format!("eq-{:016x}", rand::random::<u64>()),
            name,
            gains: self.state.eq_gains.clone(),
        });
        self.state.eq_custom_presets = normalize_eq_custom_presets(&presets);
    }

    pub fn delete_eq_preset(&mut self, id: &str) {
        self.state.eq_custom_presets.retain(|p| p.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{equalizer::FLAT_EQ, queue::tests::track};
    use super::*;

    fn core() -> Core {
        let mut core = Core::default();
        core.state.queue = vec![track("a"), track("b")];
        core
    }

    fn select(core: &mut Core, ix: usize) {
        core.state.current_index = Some(ix);
    }

    #[test]
    fn linked_speed_and_pitch_follow_each_other() {
        let mut core = core();
        core.set_playback_rate(1.25);
        assert_eq!(core.state.playback_rate, 1.25);
        assert_eq!(core.state.pitch_semitones, 3.9);
        core.set_pitch_semitones(3.9);
        assert_eq!(core.state.playback_rate, 1.25);
        core.reset_speed_and_pitch();
        assert_eq!(
            (core.state.playback_rate, core.state.pitch_semitones),
            (1.0, 0.0)
        );
    }

    #[test]
    fn unlinked_pitch_and_speed_are_independent_and_relinking_resyncs() {
        let mut core = core();
        core.set_pitch_linked(false);
        core.set_playback_rate(1.25);
        assert_eq!(core.state.pitch_semitones, 0.0);
        core.set_pitch_semitones(2.5);
        assert_eq!(core.state.playback_rate, 1.25);
        core.set_pitch_semitones(0.0);
        core.set_pitch_linked(true);
        assert_eq!(core.state.pitch_semitones, 3.9);
    }

    #[test]
    fn saved_track_settings_do_not_touch_global_ones() {
        let mut core = core();
        select(&mut core, 0);
        core.set_playback_rate(0.85);
        core.set_reverb_enabled(true);
        core.set_reverb_level(0.6);
        core.set_track_speed_pitch_saved(true);
        core.set_playback_rate(0.8);
        assert_eq!(core.state.global_speed_pitch.playback_rate, 0.85);

        select(&mut core, 1);
        core.apply_track_audio_settings("b", true);
        assert_eq!(core.state.playback_rate, 0.85);
        assert!(core.state.reverb_enabled);

        select(&mut core, 0);
        core.apply_track_audio_settings("a", true);
        assert_eq!(core.state.playback_rate, 0.8);
        assert_eq!(core.state.reverb_level, 0.6);
    }

    #[test]
    fn saved_speed_applies_even_when_speed_is_not_kept() {
        let mut core = core();
        core.state.keep_speed_across_tracks = false;
        select(&mut core, 0);
        core.set_playback_rate(1.25);
        core.set_track_speed_pitch_saved(true);
        select(&mut core, 1);
        core.apply_track_audio_settings("b", true);
        assert_eq!(
            (core.state.playback_rate, core.state.pitch_semitones),
            (1.0, 0.0)
        );
        select(&mut core, 0);
        core.apply_track_audio_settings("a", true);
        assert_eq!(core.state.playback_rate, 1.25);
    }

    #[test]
    fn track_eq_is_saved_independently() {
        let mut core = core();
        let bass = [4., 3., 2., 0., 0., 0., 0., 0., 0., 0.];
        select(&mut core, 0);
        core.set_eq_enabled(true);
        core.set_eq_gains(&bass);
        core.set_track_eq_saved(true);
        select(&mut core, 1);
        core.apply_track_audio_settings("b", true);
        assert_eq!(core.state.eq_gains, bass);
        core.set_eq_enabled(false);
        core.set_eq_gains(&FLAT_EQ);
        select(&mut core, 0);
        core.apply_track_audio_settings("a", true);
        assert!(core.state.eq_enabled);
        assert_eq!(core.state.eq_gains, bass);
        assert!(!core.state.has_saved_speed_pitch());
    }

    #[test]
    fn unsaving_keeps_the_live_values_as_global() {
        let mut core = core();
        select(&mut core, 0);
        core.set_playback_rate(1.3);
        core.set_track_speed_pitch_saved(true);
        core.set_track_speed_pitch_saved(false);
        assert!(core.state.track_overrides.is_empty());
        assert_eq!(core.state.global_speed_pitch.playback_rate, 1.3);
    }

    #[test]
    fn eq_presets_overwrite_by_name_and_are_capped() {
        let mut core = core();
        core.save_eq_preset(" Mine ");
        core.save_eq_preset("mine");
        assert_eq!(core.state.eq_custom_presets.len(), 1);
        for i in 0..20 {
            core.save_eq_preset(&format!("p{i}"));
        }
        assert_eq!(core.state.eq_custom_presets.len(), EQ_MAX_CUSTOM_PRESETS);
    }
}
