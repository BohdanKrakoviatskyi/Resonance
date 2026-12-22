//! The account SoundCloud is used as: the client id and the token of the web player, taken from
//! its sign-in window. Port of the session part of `backend/mod.rs`.
//!
//! A token SoundCloud refuses is read again from the kept cookies without a visible window. When
//! that fails the session stays, marked `rejected`, until the listener signs in again.

use std::{
    path::PathBuf,
    sync::LazyLock,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{artwork, client, number};
use crate::{
    innertube::{Error, Result, json},
    sign_in_window::{self, Service, Session as Page, WindowError},
    storage,
};

const SESSION_FILE: &str = "soundcloud_session.json";
/// Wait before the same refused token is renewed again.
const RENEW_PAUSE: Duration = Duration::from_secs(20);

/// Who is signed in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: u64,
    pub username: String,
    pub avatar_url: Option<String>,
}

impl Profile {
    pub(super) fn parse(me: &Value) -> Option<Self> {
        let id = number(me, "id");
        let username = json::trimmed(me, "username")?.to_owned();
        (id > 0).then(|| Self {
            id,
            username,
            avatar_url: json::trimmed(me, "avatar_url").map(artwork),
        })
    }
}

/// What a request is signed with. No `Debug`: these are secrets.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Credentials {
    pub client_id: String,
    pub token: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Stored {
    #[serde(flatten)]
    credentials: Credentials,
    profile: Profile,
    /// SoundCloud refused the token and it could not be renewed.
    #[serde(default)]
    rejected: bool,
}

#[derive(Default)]
struct State {
    loaded: bool,
    stored: Option<Stored>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
/// The last failed renewal: its token and when.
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

fn with_state<T>(work: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock();
    if !state.loaded {
        state.loaded = true;
        state.stored = storage::read_private(&path());
    }
    work(&mut state)
}

fn write(state: &mut State, stored: Option<Stored>) {
    let written = match &stored {
        Some(stored) => storage::write_private(&path(), stored),
        None => storage::remove_private(&path()),
    };
    if let Err(error) = written {
        log::error!("soundcloud session file: {error}");
    }
    state.stored = stored;
}

/// The signed-in account, as last seen.
pub fn profile() -> Option<Profile> {
    with_state(|state| Some(state.stored.as_ref()?.profile.clone()))
}

/// Whether SoundCloud no longer accepts the session: the listener has to sign in again.
pub fn is_rejected() -> bool {
    with_state(|state| state.stored.as_ref().is_some_and(|stored| stored.rejected))
}

/// What to sign requests with, unless SoundCloud refuses it anyway.
pub(super) fn credentials() -> Option<Credentials> {
    with_state(|state| {
        let stored = state.stored.as_ref()?;
        (!stored.rejected).then(|| stored.credentials.clone())
    })
}

/// The stored token, refused or not.
fn token() -> Option<String> {
    with_state(|state| Some(state.stored.as_ref()?.credentials.token.clone()))
}

/// The profile behind `credentials`; [`Error::SoundCloudSignInRequired`] when they are refused.
async fn who(credentials: &Credentials) -> Result<Profile> {
    let response = client::request("/me", credentials).await?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Error::SoundCloudSignInRequired),
        status if !status.is_success() => Err(client::refused(status)),
        _ => Profile::parse(&client::body(response).await?)
            .ok_or_else(|| Error::Parse("SoundCloud's answer names no account".into())),
    }
}

fn from_page(page: Page) -> Result<Credentials> {
    match page {
        Page::SoundCloud { client_id, token } => Ok(Credentials { client_id, token }),
        Page::YoutubeMusic { .. } => Err(Error::Parse("a session of another service".into())),
    }
}

/// Opens SoundCloud's sign-in page in a window called `title` and keeps the session.
pub async fn sign_in(title: String) -> std::result::Result<Profile, SignInError> {
    let credentials = from_page(sign_in_window::ask(Service::SoundCloud, &title).await?)?;
    let profile = who(&credentials).await?;
    let stored = Stored {
        credentials,
        profile: profile.clone(),
        rejected: false,
    };
    with_state(|state| write(state, Some(stored)));
    Ok(profile)
}

/// Whether a renewal of `token` that failed at `last` may be tried again.
fn may_renew(token: &str, last: Option<&(String, Instant)>, now: Instant) -> bool {
    last.is_none_or(|(failed, at)| failed != token || now.duration_since(*at) >= RENEW_PAUSE)
}

/// Replaces the stored session unless the listener signed in or out meanwhile.
fn replace(state: &State, refused: &str, next: Option<(Credentials, Profile)>) -> Option<Stored> {
    let stored = state.stored.as_ref()?;
    if stored.credentials.token != refused {
        return None;
    }
    Some(match next {
        Some((credentials, profile)) => Stored {
            credentials,
            profile,
            rejected: false,
        },
        None => Stored {
            rejected: true,
            ..stored.clone()
        },
    })
}

/// Reads the session again after `refused` was turned away; whether there is another to try.
/// Requests that fail together share one renewal.
pub(super) async fn renew(refused: &str) -> bool {
    let mut last = RENEWAL.lock().await;
    match token() {
        None => return false,
        Some(token) if token != refused => return !is_rejected(),
        Some(_) => {}
    }
    if !may_renew(refused, last.as_ref(), Instant::now()) {
        return false;
    }
    let next = async {
        let page = sign_in_window::renew(Service::SoundCloud).await?;
        let credentials = from_page(page)?;
        let profile = who(&credentials).await?;
        Ok::<_, SignInError>((credentials, profile))
    }
    .await
    .inspect_err(|error| log::warn!("soundcloud session was not renewed: {error}"))
    .ok();
    let renewed = next.is_some();
    *last = (!renewed).then(|| (refused.to_owned(), Instant::now()));
    with_state(|state| match replace(state, refused, next) {
        Some(stored) => {
            write(state, Some(stored));
            renewed
        }
        None => false,
    })
}

/// Whether SoundCloud still knows the token: a refused request may have reasons of its own.
pub(super) async fn is_accepted(credentials: &Credentials) -> bool {
    who(credentials).await != Err(Error::SoundCloudSignInRequired)
}

/// Asks SoundCloud who is signed in and renews a refused session. Offline, the stored profile
/// is the answer; `None` when signed out.
pub async fn refresh() -> Option<Profile> {
    let stored = with_state(|state| state.stored.clone())?;
    let refused = match who(&stored.credentials).await {
        Ok(profile) => {
            with_state(|state| {
                if let Some(next) = replace(
                    state,
                    &stored.credentials.token,
                    Some((stored.credentials.clone(), profile)),
                ) {
                    write(state, Some(next));
                }
            });
            false
        }
        Err(error) => error == Error::SoundCloudSignInRequired,
    };
    if refused {
        renew(&stored.credentials.token).await;
    }
    profile()
}

/// Forgets the account and the cookies of its window.
pub async fn sign_out() {
    with_state(|state| write(state, None));
    sign_in_window::forget(Service::SoundCloud).await;
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn credentials(token: &str) -> Credentials {
        Credentials {
            client_id: "invented".into(),
            token: token.into(),
        }
    }

    fn state(token: &str) -> State {
        State {
            loaded: true,
            stored: Some(Stored {
                credentials: credentials(token),
                profile: Profile::default(),
                rejected: false,
            }),
        }
    }

    #[test]
    fn a_failed_renewal_pauses_for_its_token() {
        let now = Instant::now();
        let failed = ("old".to_owned(), now);
        assert!(may_renew("old", None, now));
        assert!(!may_renew("old", Some(&failed), now));
        assert!(may_renew("new", Some(&failed), now));
        assert!(may_renew("old", Some(&failed), now + RENEW_PAUSE));
    }

    #[test]
    fn a_renewal_does_not_undo_what_the_listener_did() {
        let next = || Some((credentials("next"), Profile::default()));
        assert!(replace(&State::default(), "old", next()).is_none());
        assert!(replace(&state("another"), "old", next()).is_none());
        let renewed = replace(&state("old"), "old", next()).unwrap();
        assert!(renewed.credentials.token == "next" && !renewed.rejected);
        let kept = replace(&state("old"), "old", None).unwrap();
        assert!(kept.credentials.token == "old" && kept.rejected);
    }

    #[test]
    fn reads_the_account() {
        let me = json!({ "id": 7, "username": "Listener", "avatar_url": "https://i1.sndcdn.com/a-large.jpg" });
        let profile = Profile::parse(&me).unwrap();
        assert_eq!((profile.id, profile.username.as_str()), (7, "Listener"));
        assert_eq!(
            profile.avatar_url.as_deref(),
            Some("https://i1.sndcdn.com/a-t500x500.jpg")
        );
        assert_eq!(Profile::parse(&json!({ "username": "Listener" })), None);
    }
}
