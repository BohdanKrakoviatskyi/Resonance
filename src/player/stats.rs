//! `getNerdStats`.

use super::{player::Player, state::PlayerStatus, stream::StreamSource};
use crate::player::audio::decode::Input;

/// A snapshot for "stats for nerds"; poll it while the dialog is open.
#[derive(Clone, Debug, Default)]
pub struct NerdStats {
    pub track_id: Option<String>,
    pub video_id: Option<String>,
    pub source: Option<StreamSource>,
    pub client_name: Option<String>,
    pub from_cache: bool,
    pub cache_bytes: Option<u64>,
    pub mime_type: Option<String>,
    pub codec: Option<String>,
    pub bitrate: Option<u64>,
    pub itag: Option<u32>,
    pub content_length: Option<u64>,
    pub bytes_received: u64,
    pub requested_at_ms: Option<u64>,
    pub ttfb_ms: u64,
    pub expires_at_ms: Option<u64>,
    pub recovery_attempts: u32,
    pub current_time_sec: f64,
    pub duration_sec: f64,
    /// As `HTMLMediaElement`: 0 nothing, 4 enough to play.
    pub ready_state: u8,
    /// As `HTMLMediaElement`: 0 empty, 1 idle, 2 loading.
    pub network_state: u8,
    pub buffered_start_sec: f64,
    pub buffered_end_sec: f64,
    pub buffer_ahead_sec: f64,
    pub volume: f32,
    pub playback_rate: f32,
    pub pitch_semitones: f32,
    pub pitch_linked: bool,
    pub eq_enabled: bool,
    pub reverb_enabled: bool,
    pub output_device: String,
    pub sample_rate: Option<u32>,
}

impl Player {
    pub fn nerd_stats(&self) -> NerdStats {
        let state = self.state();
        let track = self.current_track();
        let loaded = self.loaded();
        let meta = loaded.map(|(prepared, _)| &prepared.meta);
        let current = self.position_now() as f64 / 1000.0;
        let duration = state.duration_ms as f64 / 1000.0;
        let (received, fraction, downloading) = match loaded.map(|(p, _)| &p.input) {
            Some(Input::Http(source)) => {
                let fraction = f64::from(source.buffered_fraction());
                (source.bytes_received(), fraction, fraction < 1.0)
            }
            Some(Input::File(_)) => (0, 1.0, false),
            None => (0, 0.0, false),
        };
        let buffered_end = duration * fraction;
        let ready = loaded.is_some_and(|(_, ready)| ready);
        let from_cache = meta.is_some_and(|m| m.source == StreamSource::Cache);
        NerdStats {
            track_id: track.map(|t| t.id.clone()),
            video_id: track.filter(|t| !t.is_local()).map(|t| t.id.clone()),
            source: meta.map(|m| m.source),
            client_name: meta.and_then(|m| m.client.clone()),
            from_cache,
            cache_bytes: meta.filter(|_| from_cache).and_then(|m| m.content_length),
            mime_type: meta.and_then(|m| m.mime_type.clone()),
            codec: meta.and_then(|m| m.codec.clone()),
            bitrate: meta.and_then(|m| m.bitrate),
            itag: meta.and_then(|m| m.itag),
            content_length: meta.and_then(|m| m.content_length),
            bytes_received: received,
            requested_at_ms: meta.map(|m| m.requested_at_ms),
            ttfb_ms: self.ttfb_ms(),
            expires_at_ms: meta.and_then(|m| m.expires_at_ms),
            recovery_attempts: self.recovery_attempts(),
            current_time_sec: current,
            duration_sec: duration,
            ready_state: if ready && state.status != PlayerStatus::Loading {
                4
            } else {
                u8::from(loaded.is_some())
            },
            network_state: match loaded {
                Some(_) if downloading => 2,
                Some(_) => 1,
                None => 0,
            },
            buffered_start_sec: 0.0,
            buffered_end_sec: buffered_end,
            buffer_ahead_sec: (buffered_end - current).max(0.0),
            volume: state.volume,
            playback_rate: state.playback_rate,
            pitch_semitones: state.pitch_semitones,
            pitch_linked: state.pitch_linked,
            eq_enabled: state.eq_enabled,
            reverb_enabled: state.reverb_enabled,
            output_device: state.output_device.clone(),
            sample_rate: self.sample_rate(),
        }
    }
}
