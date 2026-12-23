//! The listening history, kept locally (`shared/api/endpoints/history.ts`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Notify, list, stored_map};
use crate::{models::Track, storage};

const STORAGE_KEY: &str = "resonance_history_v1";
const MAX_ITEMS: usize = 1000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub track: Track,
    pub played_at: DateTime<Utc>,
}

/// Plays, newest first.
#[derive(Default)]
pub struct History {
    items: Vec<HistoryItem>,
}

global_store!(History);

impl History {
    pub(super) fn load() -> Self {
        Self {
            items: list(&stored_map(STORAGE_KEY), "items"),
        }
    }

    pub fn items(&self) -> &[HistoryItem] {
        &self.items
    }

    pub fn record(&mut self, mut track: Track, cx: &mut impl Notify) {
        track.playlist_item_id = None;
        self.items.insert(
            0,
            HistoryItem {
                track,
                played_at: Utc::now(),
            },
        );
        self.items.truncate(MAX_ITEMS);
        self.save(cx);
    }

    pub fn clear(&mut self, cx: &mut impl Notify) {
        self.items.clear();
        self.save(cx);
    }

    fn save(&self, cx: &mut impl Notify) {
        storage::save(STORAGE_KEY, &serde_json::json!({ "items": self.items }));
        cx.changed();
    }
}
