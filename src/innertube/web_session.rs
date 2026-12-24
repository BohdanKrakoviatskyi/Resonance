//! The account of a YouTube Music web page: the cookies its sign-in window left. Port of the
//! credentials part of `yt/identity.rs`; the file has the same format, and playback reads it too.
//!
//! Cookies Google refuses are read again from the window's own store without showing it.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha1::{Digest as _, Sha1};

use super::{Error, Result, account::AccountInfo};
use crate::{
    sign_in_window::{self, Service, Session as Page, WindowError},
    storage,
};

const SESSION_FILE: &str = "ytmusic-auth.json";
const ORIGIN: &str = "https://music.youtube.com";
const SIGNING_COOKIE: &str = "__Secure-3PAPISID";
/// Wait before the same refused cookies are read again.
const RENEW_PAUSE: Duration = Duration::from_secs(20);

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Profile {
    name: String,
    handle: String,
    picture: String,
}

/// `ytmusic-auth.json`. No `Debug`: the cookies are secrets.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    headers: HashMap<String, String>,
    profile: Profile,
}

impl Stored {
    fn new(cookies: String) -> Self {
        let headers = [("Cookie", cookies.as_str()), ("X-Goog-AuthUser", "0")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
        Self {
            headers: headers.into(),
            profile: Profile::default(),
        }
    }

    fn cookies(&self) -> Option<&str> {
        self.headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            .map(|(_, value)| value.as_str())
            .filter(|cookies| cookie(cookies, SIGNING_COOKIE).is_some())
    }

    fn info(&self) -> AccountInfo {
        let given = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
        AccountInfo {
            name: self.profile.name.clone(),
            handle: given(&self.profile.handle),
            avatar_url: given(&self.profile.picture),
            is_selected: true,
            ..AccountInfo::default()
        }
    }
}

#[derive(Default)]
struct State {
    loaded: bool,
    stored: Option<Stored>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
/// The last failed renewal: its cookies and when.
static RENEWAL: tokio::sync::Mutex<Option<(String, Instant)>> = tokio::sync::Mutex::const_new(None);

/// Why a sign-in did not finish.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SignInError {
    #[error(transparent)]
    Window(#[from] WindowError),
    #[error(transparent)]
    Service(#[from] Error),
}

fn path() -> PathBuf {
    storage::data_dir().join(SESSION_FILE)
}

fn read_from(path: &Path) -> Option<Stored> {
    storage::read_private(path).filter(|stored: &Stored| {
        // a file without the signing cookie signs nobody in
        stored.cookies().is_some()
    })
}

fn read_first(paths: &[PathBuf]) -> Option<Stored> {
    paths.iter().find_map(|path| read_from(path))
}

fn with_state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock();
    if !state.loaded {
        state.loaded = true;
        state.stored = read_first(&storage::auth_paths(path()));
    }
    work(&mut state)
}

fn write(state: &mut State, stored: Option<Stored>) {
    let written = match &stored {
        Some(stored) => storage::write_private(&path(), stored),
        None => storage::auth_paths(path())
            .iter()
            .try_for_each(|path| storage::remove_private(path)),
    };
    if let Err(error) = written {
        log::error!("youtube music session file: {error}");
    }
    state.stored = stored;
}

/// The value of one cookie of a `Cookie` header.
pub fn cookie<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|part| {
        let (key, value) = part.trim().split_once('=')?;
        (key.trim().eq_ignore_ascii_case(name) && !value.trim().is_empty()).then(|| value.trim())
    })
}

pub(super) fn sapisid_hash(secret: &str, origin: &str, seconds: u64) -> String {
    let digest = Sha1::digest(format!("{seconds} {secret} {origin}"));
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("SAPISIDHASH {seconds}_{hex}")
}

/// The `Authorization` header that goes with `cookies` to YouTube Music.
pub(super) fn authorization(cookies: &str) -> Option<String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    Some(sapisid_hash(cookie(cookies, SIGNING_COOKIE)?, ORIGIN, now))
}

/// Whether an account of the sign-in window is stored.
pub fn is_signed_in() -> bool {
    cookies().is_some()
}

/// The stored `Cookie` header.
pub(super) fn cookies() -> Option<String> {
    with_state(|state| state.stored.as_ref()?.cookies().map(str::to_owned))
}

/// The account as last seen.
pub(super) fn known() -> Option<AccountInfo> {
    with_state(|state| Some(state.stored.as_ref()?.info())).filter(|info| !info.name.is_empty())
}

/// Keeps who `cookies` belong to, unless they are no longer the stored ones.
pub(super) fn remember(cookies: &str, info: &AccountInfo) {
    with_state(|state| {
        let Some(mut stored) = state.stored.clone() else {
            return;
        };
        let profile = Profile {
            name: info.name.clone(),
            handle: info.handle.clone().unwrap_or_default(),
            picture: info.avatar_url.clone().unwrap_or_default(),
        };
        if stored.cookies() == Some(cookies) && stored.profile != profile {
            stored.profile = profile;
            write(state, Some(stored));
        }
    });
}

fn from_page(page: Page) -> Result<String> {
    match page {
        Page::YoutubeMusic { cookies } => Ok(cookies),
        Page::SoundCloud { .. } => Err(Error::Parse("a session of another service".into())),
    }
}

/// Opens YouTube Music in a window called `title` until an account is signed in there, and keeps
/// its cookies once YouTube says whose they are.
pub async fn sign_in(title: String) -> std::result::Result<AccountInfo, SignInError> {
    let cookies = from_page(sign_in_window::ask(Service::YoutubeMusic, &title).await?)?;
    let info = super::account::web::who(&cookies).await?;
    with_state(|state| write(state, Some(Stored::new(cookies.clone()))));
    remember(&cookies, &info);
    Ok(info)
}

/// Reads the cookies again after `refused` was turned away; whether there are others to try.
/// Requests that fail together share one renewal.
pub(super) async fn renew(refused: &str) -> bool {
    let mut last = RENEWAL.lock().await;
    match cookies() {
        None => return false,
        Some(cookies) if cookies != refused => return true,
        Some(_) => {}
    }
    let paused = last
        .as_ref()
        .is_some_and(|(failed, at)| failed == refused && at.elapsed() < RENEW_PAUSE);
    if paused {
        return false;
    }
    let next = async {
        let cookies = from_page(sign_in_window::renew(Service::YoutubeMusic).await?)?;
        let info = super::account::web::who(&cookies).await?;
        Ok::<_, SignInError>((cookies, info))
    }
    .await;
    let (next, info) = match next {
        Ok(next) => next,
        Err(error) => {
            log::warn!("youtube music session was not renewed: {error}");
            *last = Some((refused.to_owned(), Instant::now()));
            return false;
        }
    };
    *last = None;
    // the listener may have signed out meanwhile
    let kept = with_state(|state| {
        let current = state.stored.as_ref().and_then(Stored::cookies) == Some(refused);
        if current {
            write(state, Some(Stored::new(next.clone())));
        }
        current
    });
    remember(&next, &info);
    kept
}

/// Forgets the account and the cookies of its window.
pub(super) async fn sign_out() {
    with_state(|state| write(state, None));
    sign_in_window::forget(Service::YoutubeMusic).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_as_the_web_page_does() {
        // sha1("1700000000 invented https://music.youtube.com")
        let header = sapisid_hash("invented", ORIGIN, 1_700_000_000);
        assert_eq!(
            header,
            "SAPISIDHASH 1700000000_9f42ecc863bb6a0baa3a52c30dd1a0ef3b2bbe4b"
        );
        assert_eq!(authorization("SID=1"), None);
        assert!(authorization("SID=1; __Secure-3PAPISID=invented").is_some());
    }

    #[test]
    fn reads_the_file_of_the_old_app() {
        let raw = r#"{
            "headers": { "cookie": "A=1; __Secure-3PAPISID=invented", "X-Goog-AuthUser": "0" },
            "profile": { "name": "Listener", "handle": "", "picture": "https://example.com/a.jpg" }
        }"#;
        let stored: Stored = serde_json::from_str(raw).unwrap();
        assert_eq!(stored.cookies(), Some("A=1; __Secure-3PAPISID=invented"));
        let info = stored.info();
        assert_eq!((info.name.as_str(), info.handle), ("Listener", None));
        let unsigned: Stored =
            serde_json::from_str(r#"{ "headers": { "Cookie": "A=1" } }"#).unwrap();
        assert_eq!(unsigned.cookies(), None);
    }

    #[test]
    fn finds_a_cookie() {
        assert_eq!(cookie("A=1; B=x=y ;C=", "b"), Some("x=y"));
        assert_eq!(cookie("A=1; B=x=y ;C=", "C"), None);
        assert_eq!(cookie("AB=1", "B"), None);
    }

    #[test]
    fn reads_a_legacy_session_when_the_current_one_is_absent() {
        let dir = std::env::temp_dir();
        let current = dir.join(format!("ytmusic-session-current-{}.json", std::process::id()));
        let legacy = dir.join(format!("ytmusic-session-legacy-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&current);
        let body = serde_json::json!({ "headers": { "Cookie": "a=b; __Secure-3PAPISID=secret" } });
        std::fs::write(&legacy, body.to_string()).unwrap();
        let stored = read_first(&[current.clone(), legacy.clone()]).unwrap();
        assert_eq!(stored.cookies(), Some("a=b; __Secure-3PAPISID=secret"));
        let unsigned = serde_json::json!({ "headers": { "Cookie": "a=b" } });
        std::fs::write(&current, unsigned.to_string()).unwrap();
        let stored = read_first(&[current.clone(), legacy.clone()]).unwrap();
        assert_eq!(stored.cookies(), Some("a=b; __Secure-3PAPISID=secret"));
        std::fs::remove_file(&current).unwrap();
        std::fs::remove_file(&legacy).unwrap();
    }
}
