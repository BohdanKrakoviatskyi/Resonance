//! Port of `home/store/wavePrefsStore.ts`.

use serde::{Deserialize, Serialize};

use super::{Notify, field, stored_map};
use crate::storage;

const STORAGE_KEY: &str = "resonance_wave_prefs_v2";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WaveDiscovery {
    Familiar,
    #[default]
    Balanced,
    Fresh,
}

/// The settings of My Wave.
#[derive(Default)]
pub struct WavePrefs {
    style_id: Option<String>,
    discovery: WaveDiscovery,
}

global_store!(WavePrefs);

impl WavePrefs {
    pub(super) fn load() -> Self {
        let saved = stored_map(STORAGE_KEY);
        Self {
            style_id: field(&saved, "styleId"),
            discovery: field(&saved, "discovery").unwrap_or_default(),
        }
    }

    pub fn style_id(&self) -> Option<&str> {
        self.style_id.as_deref()
    }

    pub fn discovery(&self) -> WaveDiscovery {
        self.discovery
    }

    pub fn set_prefs(
        &mut self,
        style_id: Option<String>,
        discovery: WaveDiscovery,
        cx: &mut impl Notify,
    ) {
        self.style_id = style_id;
        self.discovery = discovery;
        storage::save(
            STORAGE_KEY,
            &serde_json::json!({ "styleId": self.style_id, "discovery": discovery }),
        );
        cx.changed();
    }
}
