//! The persisted part of `lyrics/store/lyricsStore.ts`: the track offsets.

use std::collections::HashMap;

use super::{Notify, field, stored_map};
use crate::storage;

const STORAGE_KEY: &str = "resonance_lyrics_session_v1";

/// Per-track lyrics offsets.
#[derive(Default)]
pub struct LyricsPrefs {
    current_track_id: Option<String>,
    track_offsets: HashMap<String, i64>,
}

global_store!(LyricsPrefs);

impl LyricsPrefs {
    pub(super) fn load() -> Self {
        let saved = stored_map(STORAGE_KEY);
        Self {
            current_track_id: field(&saved, "currentLyricsTrackId"),
            track_offsets: field(&saved, "trackOffsets").unwrap_or_default(),
        }
    }

    pub fn current_track_id(&self) -> Option<&str> {
        self.current_track_id.as_deref()
    }

    /// Milliseconds the lyrics of a track are shifted by.
    pub fn offset(&self, track_id: &str) -> i64 {
        self.track_offsets.get(track_id).copied().unwrap_or(0)
    }

    pub fn set_current_track(&mut self, track_id: Option<String>, cx: &mut impl Notify) {
        if self.current_track_id != track_id {
            self.current_track_id = track_id;
            self.save(cx);
        }
    }

    pub fn set_offset(&mut self, track_id: &str, offset_ms: i64, cx: &mut impl Notify) {
        if offset_ms == 0 {
            self.track_offsets.remove(track_id);
        } else {
            self.track_offsets.insert(track_id.to_owned(), offset_ms);
        }
        self.save(cx);
    }

    pub fn adjust_offset(&mut self, track_id: &str, delta_ms: i64, cx: &mut impl Notify) {
        self.set_offset(track_id, self.offset(track_id) + delta_ms, cx);
    }

    pub fn reset_offset(&mut self, track_id: &str, cx: &mut impl Notify) {
        self.set_offset(track_id, 0, cx);
    }

    fn save(&self, cx: &mut impl Notify) {
        storage::save(
            STORAGE_KEY,
            &serde_json::json!({
                "currentLyricsTrackId": self.current_track_id,
                "trackOffsets": self.track_offsets,
            }),
        );
        cx.changed();
    }
}
