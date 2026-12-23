//! Port of `library/store/sidebarPrefsStore.ts`.

use serde_json::{Map, Value};

use super::{Notify, field, list, stored_map};
use crate::storage;

const STORAGE_KEY: &str = "resonance_sidebar_prefs_v1";

/// What the sidebar and the library show.
pub struct SidebarPrefs {
    pinned_playlist_ids: Vec<String>,
    show_cached: bool,
    show_local: bool,
    pinned_only: bool,
}

global_store!(SidebarPrefs);

/// Pinned items first, in the order they were pinned; the rest keeps its order.
pub fn pinned_first<T>(mut items: Vec<T>, pinned: &[String], id_of: impl Fn(&T) -> &str) -> Vec<T> {
    if !pinned.is_empty() {
        items.sort_by_key(|item| {
            pinned
                .iter()
                .position(|id| id == id_of(item))
                .unwrap_or(pinned.len())
        });
    }
    items
}

impl SidebarPrefs {
    fn from_stored(saved: &Map<String, Value>) -> Self {
        Self {
            pinned_playlist_ids: list(saved, "pinnedPlaylistIds"),
            show_cached: field(saved, "showCached").unwrap_or(true),
            show_local: field(saved, "showLocal").unwrap_or(true),
            pinned_only: field(saved, "pinnedOnly").unwrap_or(false),
        }
    }

    pub(super) fn load() -> Self {
        Self::from_stored(&stored_map(STORAGE_KEY))
    }

    pub fn pinned_playlist_ids(&self) -> &[String] {
        &self.pinned_playlist_ids
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.pinned_playlist_ids.iter().any(|pinned| pinned == id)
    }

    pub fn show_cached(&self) -> bool {
        self.show_cached
    }

    pub fn show_local(&self) -> bool {
        self.show_local
    }

    pub fn pinned_only(&self) -> bool {
        self.pinned_only
    }

    pub fn toggle_pin(&mut self, id: &str, cx: &mut impl Notify) {
        if self.is_pinned(id) {
            self.pinned_playlist_ids.retain(|pinned| pinned != id);
        } else {
            self.pinned_playlist_ids.push(id.to_owned());
        }
        self.save(cx);
    }

    pub fn set_show_cached(&mut self, show: bool, cx: &mut impl Notify) {
        self.show_cached = show;
        self.save(cx);
    }

    pub fn set_show_local(&mut self, show: bool, cx: &mut impl Notify) {
        self.show_local = show;
        self.save(cx);
    }

    pub fn set_pinned_only(&mut self, pinned_only: bool, cx: &mut impl Notify) {
        self.pinned_only = pinned_only;
        self.save(cx);
    }

    fn save(&self, cx: &mut impl Notify) {
        storage::save(
            STORAGE_KEY,
            &serde_json::json!({
                "pinnedPlaylistIds": self.pinned_playlist_ids,
                "showCached": self.show_cached,
                "showLocal": self.show_local,
                "pinnedOnly": self.pinned_only,
            }),
        );
        cx.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_what_it_cannot_read() {
        let saved = serde_json::json!({ "pinnedPlaylistIds": ["a", 1, "b"], "showCached": "no" });
        let prefs = SidebarPrefs::from_stored(saved.as_object().unwrap());
        assert_eq!(prefs.pinned_playlist_ids(), ["a", "b"]);
        assert!(prefs.show_cached() && prefs.show_local() && !prefs.pinned_only());
    }

    #[test]
    fn pins_toggle_and_lead_the_list() {
        super::super::test_data_dir();
        let mut prefs = SidebarPrefs::from_stored(&Map::new());
        prefs.toggle_pin("c", &mut ());
        prefs.toggle_pin("b", &mut ());
        let ids = pinned_first(vec!["a", "b", "c"], prefs.pinned_playlist_ids(), |id| id);
        assert_eq!(ids, ["c", "b", "a"]);
        prefs.toggle_pin("c", &mut ());
        assert_eq!(prefs.pinned_playlist_ids(), ["b"]);
    }
}
