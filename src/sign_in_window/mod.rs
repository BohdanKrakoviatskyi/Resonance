//! Signing in on a service's own page, as the Tauri app did.
//!
//! GPUI cannot host a web view, so the page is shown by this same program started once more with
//! [`FLAG`]: `window` runs there and hands the session back over a pipe, never in an argument,
//! an address or a log.

mod window;

use std::{path::PathBuf, process::Stdio, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::storage;

const FLAG: &str = "--sign-in-window";
/// How long a hidden window may take to make one request with the kept cookies.
const HIDDEN_FOR: Duration = Duration::from_secs(12);
/// Exit code of a helper that could not show a page.
const NO_WINDOW: i32 = 3;
const FORGET_ATTEMPTS: usize = 6;
const FORGET_PAUSE: Duration = Duration::from_millis(500);

/// A service with a sign-in page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    SoundCloud,
    YoutubeMusic,
}

impl Service {
    const ALL: [Self; 2] = [Self::SoundCloud, Self::YoutubeMusic];

    fn slug(self) -> &'static str {
        match self {
            Self::SoundCloud => "soundcloud",
            Self::YoutubeMusic => "youtube-music",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.slug() == slug)
    }

    /// The name shown to the listener.
    pub fn name(self) -> &'static str {
        match self {
            Self::SoundCloud => "SoundCloud",
            Self::YoutubeMusic => "YouTube Music",
        }
    }

    /// The cookies of its pages. Each service has its own, so signing out of one keeps the other.
    fn browser_dir(self) -> PathBuf {
        storage::data_dir().join("sign-in").join(self.slug())
    }
}

/// What a signed-in page gives away. No `Debug`: these are secrets.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "service", rename_all = "snake_case")]
pub enum Session {
    SoundCloud { client_id: String, token: String },
    YoutubeMusic { cookies: String },
}

/// Why there is no session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WindowError {
    #[error("the sign-in window was closed")]
    Closed,
    #[error("the sign-in window could not be opened")]
    Unavailable,
    #[error("the page gave no session in time")]
    TimedOut,
}

/// What a finished helper said.
fn outcome(code: Option<i32>, output: &[u8]) -> Result<Session, WindowError> {
    match serde_json::from_slice(output) {
        Ok(session) => Ok(session),
        Err(_) if code == Some(0) => Err(WindowError::Closed),
        Err(_) => Err(WindowError::Unavailable),
    }
}

async fn launch(service: Service, title: Option<&str>) -> Result<Session, WindowError> {
    let unavailable = |error: std::io::Error| {
        log::warn!("sign-in window: {error}");
        WindowError::Unavailable
    };
    let mut command = Command::new(std::env::current_exe().map_err(unavailable)?);
    command
        .args([FLAG, service.slug()])
        .args(title)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(unavailable)?;
    // the helper leaves when this pipe closes, so it cannot outlive the app
    let _alive = child.stdin.take();
    let output = child.wait_with_output().await.map_err(unavailable)?;
    outcome(output.status.code(), &output.stdout)
}

/// Shows the sign-in page in a window called `title` until the listener signs in or closes it.
pub async fn ask(service: Service, title: &str) -> Result<Session, WindowError> {
    launch(service, Some(title)).await
}

/// Reads the session again without a visible window, while the cookies of the last sign-in work.
pub async fn renew(service: Service) -> Result<Session, WindowError> {
    tokio::time::timeout(HIDDEN_FOR, launch(service, None))
        .await
        .unwrap_or(Err(WindowError::TimedOut))
}

/// Deletes the cookies of a service, so the next sign-in can be another account's.
pub async fn forget(service: Service) {
    let dir = service.browser_dir();
    for attempt in 1..=FORGET_ATTEMPTS {
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            // the browser of a window that just closed may still hold its files
            Err(error) if attempt == FORGET_ATTEMPTS => {
                log::warn!("sign-in cookies were not deleted: {error}");
            }
            Err(_) => tokio::time::sleep(FORGET_PAUSE).await,
        }
    }
}

/// Runs the sign-in window when this process was started for it; returns otherwise.
pub fn run_if_asked() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        return;
    }
    let Some(service) = args.next().as_deref().and_then(Service::from_slug) else {
        std::process::exit(NO_WINDOW);
    };
    if let Err(error) = window::run(service, args.next()) {
        log::error!("sign-in window: {error}");
    }
    std::process::exit(NO_WINDOW);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_answers_with_a_session_or_a_reason() {
        let session = Session::SoundCloud {
            client_id: "invented".into(),
            token: "invented-token".into(),
        };
        let raw = serde_json::to_vec(&session).unwrap();
        assert!(outcome(Some(0), &raw) == Ok(session));
        assert!(outcome(Some(0), b"") == Err(WindowError::Closed));
        assert!(outcome(Some(NO_WINDOW), b"") == Err(WindowError::Unavailable));
        assert!(outcome(None, b"") == Err(WindowError::Unavailable));
    }

    #[test]
    fn services_have_their_own_cookies() {
        for service in Service::ALL {
            assert_eq!(Service::from_slug(service.slug()), Some(service));
        }
        assert_ne!(
            Service::SoundCloud.browser_dir(),
            Service::YoutubeMusic.browser_dir()
        );
        assert_eq!(Service::from_slug("spotify"), None);
    }
}
