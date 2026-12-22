//! The player store's data: `PlayerState` of `store/playerStore.ts`.

use gpui::SharedString;
use serde::{Deserialize, Serialize};

use super::{
    equalizer::{EqCustomPreset, FLAT_EQ},
    overrides::{EqSetting, SpeedPitch, TrackAudioOverrides},
};
use crate::models::Track;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerStatus {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DoubleClick {
    #[default]
    Play,
    Next,
    Queue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioQuality {
    Low,
    Standard,
    #[default]
    High,
    Lossless,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MiniPlayerStyle {
    #[default]
    Default,
    Rounded,
}

/// The output device id that follows the system default.
pub const SYSTEM_DEFAULT_DEVICE_ID: &str = "default";

/// Everything views read about playback.
#[derive(Clone, Debug)]
pub struct PlayerState {
    pub status: PlayerStatus,
    pub error: Option<SharedString>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub queue: Vec<Track>,
    pub current_index: Option<usize>,
    pub context: Option<SharedString>,
    pub context_cover: Option<SharedString>,
    /// Linear gain, 0..1.
    pub volume: f32,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub fullscreen: bool,
    pub playback_rate: f32,
    pub pitch_semitones: f32,
    pub pitch_linked: bool,
    pub keep_speed_across_tracks: bool,
    pub reverb_enabled: bool,
    pub reverb_level: f32,
    pub eq_enabled: bool,
    pub eq_gains: Vec<f32>,
    pub eq_custom_presets: Vec<EqCustomPreset>,
    pub autoplay_similar: bool,
    pub audio_quality: AudioQuality,
    pub mini_player_style: MiniPlayerStyle,
    pub output_device: String,
    pub pause_on_device_change: bool,
    pub double_click: DoubleClick,
    pub resume_on_start: bool,
    /// Downloaded part of the current track, 0..1.
    pub buffered: f32,
    pub global_speed_pitch: SpeedPitch,
    pub global_eq: EqSetting,
    pub track_overrides: TrackAudioOverrides,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            status: PlayerStatus::Idle,
            error: None,
            position_ms: 0,
            duration_ms: 0,
            queue: Vec::new(),
            current_index: None,
            context: None,
            context_cover: None,
            volume: 1.0,
            repeat: Repeat::Off,
            shuffle: false,
            fullscreen: false,
            playback_rate: 1.0,
            pitch_semitones: 0.0,
            pitch_linked: true,
            keep_speed_across_tracks: true,
            reverb_enabled: false,
            reverb_level: 0.35,
            eq_enabled: false,
            eq_gains: FLAT_EQ.to_vec(),
            eq_custom_presets: Vec::new(),
            autoplay_similar: true,
            audio_quality: AudioQuality::High,
            mini_player_style: MiniPlayerStyle::Default,
            output_device: SYSTEM_DEFAULT_DEVICE_ID.to_owned(),
            pause_on_device_change: true,
            double_click: DoubleClick::Play,
            resume_on_start: true,
            buffered: 0.0,
            global_speed_pitch: SpeedPitch::default(),
            global_eq: EqSetting::default(),
            track_overrides: TrackAudioOverrides::new(),
        }
    }
}

impl PlayerState {
    pub fn current_track(&self) -> Option<&Track> {
        self.queue.get(self.current_index?)
    }

    pub fn has_saved_speed_pitch(&self) -> bool {
        self.current_override()
            .is_some_and(|o| o.speed_pitch.is_some())
    }

    pub fn has_saved_eq(&self) -> bool {
        self.current_override().is_some_and(|o| o.eq.is_some())
    }

    fn current_override(&self) -> Option<&super::overrides::TrackAudioOverride> {
        self.track_overrides.get(&self.current_track()?.id)
    }
}
