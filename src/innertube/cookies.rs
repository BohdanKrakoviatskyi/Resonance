//! The YouTube Music session of the listener, when there is one: read only.
//! From Resonance's `src-tauri/src/yt/identity.rs`; the file has the same format.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;
use sha1::{Digest, Sha1};

const SAPISID: &str = "__Secure-3PAPISID";

#[derive(Clone, PartialEq)]
pub struct Credentials {
    pub cookie: String,
    /// `X-Goog-AuthUser`: which account of the browser session.
    pub auth_user: String,
}

pub fn path() -> PathBuf {
    crate::storage::data_dir().join("ytmusic-auth.json")
}

/// `None` when nobody signed in.
pub fn read() -> Option<Credentials> {
    read_first(&crate::storage::auth_paths(path()))
}

fn read_first(paths: &[PathBuf]) -> Option<Credentials> {
    paths.iter().find_map(|path| read_from(path))
}

/// The account to ask for audio with, unless the listener turned that off.
pub fn for_playback() -> Option<Credentials> {
    super::auth::preferences()
        .account_playback
        .then(read)
        .flatten()
}

fn read_from(path: &Path) -> Option<Credentials> {
    #[derive(Deserialize)]
    struct Stored {
        #[serde(default)]
        headers: HashMap<String, String>,
    }
    let stored: Stored = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let header = |name: &str| {
        stored
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let cookie = header("cookie")?;
    cookie_value(&cookie, SAPISID)?;
    Some(Credentials {
        cookie,
        auth_user: header("x-goog-authuser").unwrap_or_else(|| "0".into()),
    })
}

pub fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|part| {
        let (key, value) = part.trim().split_once('=')?;
        (key.trim().eq_ignore_ascii_case(name) && !value.trim().is_empty()).then(|| value.trim())
    })
}

impl Credentials {
    /// The `Authorization` header of a request from `origin`.
    pub fn authorization(&self, origin: &str) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        sapisidhash(cookie_value(&self.cookie, SAPISID).unwrap_or_default(), origin, now)
    }
}

fn sapisidhash(sapisid: &str, origin: &str, now: u64) -> String {
    let digest = Sha1::digest(format!("{now} {sapisid} {origin}").as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("SAPISIDHASH {now}_{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_file_of_the_sign_in() {
        let path = std::env::temp_dir().join(format!("ytmusic-auth-{}.json", std::process::id()));
        let write = |cookie: &str| {
            let body = serde_json::json!({ "headers": { "Cookie": cookie, "X-Goog-AuthUser": "1" } });
            std::fs::write(&path, body.to_string()).unwrap();
        };
        write("a=b; __Secure-3PAPISID=secret/x");
        let credentials = read_from(&path).unwrap();
        assert_eq!(credentials.auth_user, "1");
        assert_eq!(cookie_value(&credentials.cookie, SAPISID), Some("secret/x"));
        write("a=b");
        assert!(read_from(&path).is_none());
        std::fs::remove_file(&path).unwrap();
        assert!(read_from(&path).is_none());
    }

    #[test]
    fn reads_a_legacy_path_when_the_current_one_is_absent() {
        let dir = std::env::temp_dir();
        let current = dir.join(format!("ytmusic-auth-current-{}.json", std::process::id()));
        let legacy = dir.join(format!("ytmusic-auth-legacy-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&current);
        let body = serde_json::json!({ "headers": { "Cookie": "a=b; __Secure-3PAPISID=secret" } });
        std::fs::write(&legacy, body.to_string()).unwrap();
        let credentials = read_first(&[current.clone(), legacy.clone()]).unwrap();
        assert_eq!(cookie_value(&credentials.cookie, SAPISID), Some("secret"));
        let unsigned = serde_json::json!({ "headers": { "Cookie": "a=b" } });
        std::fs::write(&current, unsigned.to_string()).unwrap();
        let credentials = read_first(&[current.clone(), legacy.clone()]).unwrap();
        assert_eq!(cookie_value(&credentials.cookie, SAPISID), Some("secret"));
        std::fs::remove_file(&current).unwrap();
        std::fs::remove_file(&legacy).unwrap();
    }

    #[test]
    fn hashes_like_the_web_player() {
        // printf '1 a b' | sha1sum
        assert_eq!(
            sapisidhash("a", "b", 1),
            "SAPISIDHASH 1_7b87503d0db4c9574dcb3bce7400991583e493b7"
        );
    }
}
