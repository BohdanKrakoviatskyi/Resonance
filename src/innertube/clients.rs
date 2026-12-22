//! The clients that ask for audio (`clients.json`) and which of them are resting after a refusal.
//! From Resonance's `src-tauri/src/yt/clients.rs`.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{LazyLock, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use super::http;
use crate::storage::data_dir;

const BUNDLED: &str = include_str!("clients.json");
/// A new client version reaches installed apps from here, without a release.
const REMOTE_URL: &str =
    "https://raw.githubusercontent.com/BohdanKrakoviatskyi/Resonance/main/src-tauri/clients.json";
const REMOTE_MAX_AGE_SECS: u64 = 12 * 3600;
const REMOTE_TIMEOUT: Duration = Duration::from_secs(5);
const GATE_TTL: Duration = Duration::from_secs(10 * 60);

pub const TV_KEY: &str = "TVHTML5_SAMSUNG";
const TV_USER_AGENT: &str = "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1";

/// One client of `clients.json`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub key: String,
    pub client_name: String,
    pub client_version: String,
    pub client_id: String,
    pub user_agent: String,
    #[serde(default)]
    pub os_name: Option<String>,
    #[serde(default)]
    pub os_version: Option<String>,
    #[serde(default)]
    pub device_make: Option<String>,
    #[serde(default)]
    pub device_model: Option<String>,
    #[serde(default)]
    pub android_sdk_version: Option<u32>,
    #[serde(default)]
    pub send_visitor_data: bool,
    #[serde(default)]
    pub send_cookie: bool,
    #[serde(default)]
    pub is_embedded: bool,
    /// Its urls are always ciphered, so the player script must be there before it is asked.
    #[serde(skip)]
    pub needs_player: bool,
}

impl Client {
    pub fn context(&self, video_id: &str, visitor: &str) -> Value {
        let mut client = json!({
            "clientName": self.client_name,
            "clientVersion": self.client_version,
            "hl": "en",
            "gl": "US",
        });
        for (key, value) in [
            ("osName", &self.os_name),
            ("osVersion", &self.os_version),
            ("deviceMake", &self.device_make),
            ("deviceModel", &self.device_model),
        ] {
            if let Some(value) = value {
                client[key] = json!(value);
            }
        }
        if let Some(sdk) = self.android_sdk_version {
            client["androidSdkVersion"] = json!(sdk);
        }
        if self.key == TV_KEY {
            client["userAgent"] = json!(self.user_agent);
        }
        if self.send_visitor_data && !visitor.is_empty() {
            client["visitorData"] = json!(visitor);
        }
        let mut context = json!({ "client": client });
        if self.is_embedded {
            context["thirdParty"] =
                json!({ "embedUrl": format!("https://www.youtube.com/watch?v={video_id}") });
        }
        context
    }

    pub fn origin(&self) -> &'static str {
        if self.client_name == "WEB_REMIX" {
            "https://music.youtube.com"
        } else {
            "https://www.youtube.com"
        }
    }

    /// The Samsung TV client: ciphered urls, works without an account.
    pub fn tv() -> Self {
        Self {
            key: TV_KEY.into(),
            client_name: "TVHTML5".into(),
            client_version: "5.20260707".into(),
            client_id: "7".into(),
            user_agent: TV_USER_AGENT.into(),
            os_name: Some("Tizen".into()),
            os_version: Some("2.4.0".into()),
            device_make: Some("Samsung".into()),
            device_model: Some("UKS9800".into()),
            android_sdk_version: None,
            send_visitor_data: false,
            send_cookie: true,
            is_embedded: false,
            needs_player: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    #[serde(default)]
    schema_version: u32,
    /// Asked without an account, best first.
    pub stream_ladder: Vec<Client>,
    /// Asked last, with the YouTube Music cookies.
    pub web_remix: Client,
}

impl Registry {
    fn parse(raw: &str) -> Option<Self> {
        let parsed: Self = serde_json::from_str(raw).ok()?;
        (!parsed.stream_ladder.is_empty()).then_some(parsed)
    }

    pub fn bundled() -> Self {
        Self::parse(BUNDLED).expect("the bundled clients.json is valid")
    }

    fn load() -> Self {
        let bundled = Self::bundled();
        std::fs::read_to_string(synced_path())
            .ok()
            .and_then(|raw| Self::parse(&raw))
            .filter(|synced| synced.schema_version >= bundled.schema_version)
            .unwrap_or(bundled)
    }
}

static REGISTRY: LazyLock<RwLock<Registry>> = LazyLock::new(|| RwLock::new(Registry::load()));

pub fn registry() -> Registry {
    REGISTRY
        .read()
        .map_or_else(|poisoned| poisoned.into_inner().clone(), |guard| guard.clone())
}

/// The user agent a googlevideo url was made for: its `c` parameter names the client.
pub fn user_agent_of(client_name: &str) -> Option<String> {
    if client_name.eq_ignore_ascii_case("TVHTML5") {
        return Some(TV_USER_AGENT.into());
    }
    let registry = registry();
    registry
        .stream_ladder
        .iter()
        .chain([&registry.web_remix])
        .find(|client| client.client_name.eq_ignore_ascii_case(client_name))
        .map(|client| client.user_agent.clone())
}

fn synced_path() -> PathBuf {
    data_dir().join("clients.json")
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Fetches `clients.json` twice a day; a failure keeps what is there.
pub async fn sync() {
    let stamp = data_dir().join("clients_last_sync.txt");
    let synced = std::fs::read_to_string(&stamp)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok());
    if synced.is_some_and(|at| unix_secs().saturating_sub(at) < REMOTE_MAX_AGE_SECS)
        && synced_path().is_file()
    {
        return;
    }
    let answer = async {
        let response = http().get(REMOTE_URL).timeout(REMOTE_TIMEOUT).send().await?;
        response.error_for_status()?.text().await
    };
    let raw = match answer.await {
        Ok(raw) => raw,
        Err(error) => return log::warn!("clients.json: {}", error.without_url()),
    };
    let current = registry().schema_version;
    let Some(parsed) = Registry::parse(&raw).filter(|new| new.schema_version >= current) else {
        return log::warn!("clients.json: not usable");
    };
    if std::fs::create_dir_all(data_dir())
        .and_then(|()| std::fs::write(synced_path(), raw))
        .is_ok()
    {
        let _ = std::fs::write(stamp, unix_secs().to_string());
    }
    if let Ok(mut guard) = REGISTRY.write() {
        *guard = parsed;
    }
}

/// Clients YouTube refused lately: the next tracks do not lose time on them.
#[derive(Default)]
pub struct Gates(Mutex<HashMap<String, Instant>>);

impl Gates {
    pub fn close(&self, key: &str) {
        self.0.lock().insert(key.to_owned(), Instant::now() + GATE_TTL);
    }

    pub fn is_open(&self, key: &str) -> bool {
        let mut gates = self.0.lock();
        gates.retain(|_, until| *until > Instant::now());
        !gates.contains_key(key)
    }

    pub fn open_all(&self) {
        self.0.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_registry_is_complete() {
        let keys: Vec<_> = Registry::bundled()
            .stream_ladder
            .into_iter()
            .map(|client| client.key)
            .collect();
        assert_eq!(
            keys,
            [
                "VISIONOS",
                "ANDROID_VR_1_65_10",
                "ANDROID_VR_1_43_32",
                "WEB_EMBEDDED_PLAYER"
            ]
        );
    }

    #[test]
    fn the_context_carries_the_fields_of_the_client() {
        let registry = Registry::bundled();
        let vr = registry.stream_ladder[1].context("id", "v");
        assert_eq!(vr["client"]["androidSdkVersion"], 32);
        assert_eq!(vr["client"]["visitorData"], "v");
        assert!(vr.get("thirdParty").is_none());
        let embedded = registry.stream_ladder[3].context("id", "");
        assert!(embedded["client"].get("visitorData").is_none());
        assert_eq!(
            embedded["thirdParty"]["embedUrl"],
            "https://www.youtube.com/watch?v=id"
        );
    }

    #[test]
    fn a_gate_closes_one_client_until_all_are_opened() {
        let gates = Gates::default();
        gates.close("VISIONOS");
        assert!(!gates.is_open("VISIONOS") && gates.is_open(TV_KEY));
        gates.open_all();
        assert!(gates.is_open("VISIONOS"));
    }
}
