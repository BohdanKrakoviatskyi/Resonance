//! Port of `search/store/searchHistoryStore.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Notify, list, stored_map};
use crate::storage;

const STORAGE_KEY: &str = "resonance_search_history";
const MAX_ITEMS: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchHistoryKind {
    Track,
    Artist,
    Album,
    Playlist,
    Profile,
    #[default]
    Query,
}

/// One remembered search or opened result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchHistoryItem {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: SearchHistoryKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub cover_url: Option<String>,
    pub explicit: bool,
    pub duration: Option<String>,
    pub duration_ms: Option<u64>,
    pub item_data: Option<Value>,
    /// Unix milliseconds, set by `add_item`.
    pub timestamp: i64,
}

/// Recent searches, newest first.
#[derive(Default)]
pub struct SearchHistory {
    items: Vec<SearchHistoryItem>,
}

global_store!(SearchHistory);

impl SearchHistory {
    pub(super) fn load() -> Self {
        Self {
            items: list(&stored_map(STORAGE_KEY), "items"),
        }
    }

    pub fn items(&self) -> &[SearchHistoryItem] {
        &self.items
    }

    /// Moves the item to the front; queries are the same by their trimmed, lowercased text.
    pub fn add_item(&mut self, mut item: SearchHistoryItem, cx: &mut impl Notify) {
        let text = item.title.trim().to_lowercase();
        self.items.retain(|other| {
            if item.kind == SearchHistoryKind::Query && other.kind == SearchHistoryKind::Query {
                other.title.trim().to_lowercase() != text
            } else {
                other.id != item.id
            }
        });
        item.timestamp = chrono::Utc::now().timestamp_millis();
        self.items.insert(0, item);
        self.items.truncate(MAX_ITEMS);
        self.save(cx);
    }

    pub fn remove_item(&mut self, id: &str, cx: &mut impl Notify) {
        self.items.retain(|item| item.id != id);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_are_deduplicated_by_text_and_capped() {
        super::super::test_data_dir();
        let mut history = SearchHistory::default();
        let query = |id: &str, title: &str| SearchHistoryItem {
            id: id.into(),
            title: title.into(),
            ..Default::default()
        };
        history.add_item(query("1", "Abba"), &mut ());
        history.add_item(query("2", " abba "), &mut ());
        assert_eq!(history.items().len(), 1);
        assert_eq!(history.items()[0].id, "2");
        for n in 0..40 {
            history.add_item(query(&n.to_string(), &format!("q{n}")), &mut ());
        }
        assert_eq!(history.items().len(), MAX_ITEMS);
    }
}
