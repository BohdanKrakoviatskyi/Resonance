//! The music service the app shows: one choice that likes, library, search and home follow.

use std::collections::HashSet;

use gpui::{App, Context};
use serde::{Deserialize, Serialize};

use super::{AccountLikes, Library, SoundCloudAuth, YoutubeAuth, YoutubeStatus, youtube_sign_in_store::SignInReason};
use crate::{
    innertube::{self, account, auth},
    models::Track,
    soundcloud::{self, account::is_soundcloud_id},
    storage,
};

const STORAGE_KEY: &str = "resonance_music_service";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicService {
    #[default]
    Youtube,
    SoundCloud,
}

impl MusicService {
    pub const ALL: [Self; 2] = [Self::Youtube, Self::SoundCloud];

    /// The service a track, playlist, album or artist belongs to.
    pub fn of(id: &str) -> Self {
        if is_soundcloud_id(id) {
            Self::SoundCloud
        } else {
            Self::Youtube
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Youtube => "YouTube Music",
            Self::SoundCloud => "SoundCloud",
        }
    }

    /// The name of the signed-in account.
    pub fn account(self, cx: &App) -> Option<String> {
        match self {
            Self::Youtube => match &YoutubeAuth::global(cx).read(cx).status {
                YoutubeStatus::SignedIn(info) => Some(info.name.clone()),
                _ => None,
            },
            Self::SoundCloud => {
                let auth = SoundCloudAuth::global(cx).read(cx);
                auth.profile().map(|profile| profile.username.clone())
            }
        }
    }

    /// Tells accounts apart; `None` when signed out.
    pub(super) fn session(self, cx: &App) -> Option<String> {
        match self {
            Self::Youtube => match &YoutubeAuth::global(cx).read(cx).status {
                YoutubeStatus::SignedIn(info) => {
                    Some(format!("{:?}", (&info.name, &info.handle, &info.page_id)))
                }
                _ => None,
            },
            Self::SoundCloud => {
                let auth = SoundCloudAuth::global(cx).read(cx);
                auth.profile().map(|profile| profile.id.to_string())
            }
        }
    }

    /// Opens the sign-in, also when the session has ended.
    pub fn sign_in(self, cx: &mut App) {
        match self {
            Self::Youtube => YoutubeAuth::global(cx).update(cx, |auth, cx| {
                auth.status = YoutubeStatus::SignedOut;
                auth.show(SignInReason::Manual, cx);
            }),
            Self::SoundCloud => {
                SoundCloudAuth::global(cx).update(cx, |auth, cx| auth.sign_in(cx));
            }
        }
    }

    /// One page of the account's likes, the newest first, and the token of the next.
    pub async fn liked(
        self,
        next: Option<String>,
    ) -> innertube::Result<(Vec<Track>, Option<String>)> {
        match self {
            Self::Youtube => account::liked(next).await,
            Self::SoundCloud => Ok((soundcloud::account::liked().await?, None)),
        }
    }
}

/// What is shown, from the signed-in services and the listener's choice.
fn pick(offered: &[MusicService], chosen: Option<MusicService>) -> MusicService {
    chosen
        .filter(|service| offered.contains(service))
        .or(offered.first().copied())
        .unwrap_or_default()
}

/// The chosen service. Observers hear when another one is shown or one comes or goes.
#[derive(Default)]
pub struct Services {
    chosen: Option<MusicService>,
    /// A stored YouTube sign-in whose account has not been read yet.
    youtube_starting: bool,
    seen: (Vec<MusicService>, MusicService),
}

global_store!(Services);

pub(super) fn init(cx: &mut App) {
    let store = Services {
        chosen: storage::load(STORAGE_KEY),
        youtube_starting: auth::is_signed_in(),
        ..Services::default()
    };
    super::install(store, cx).update(cx, |this, cx| {
        this.seen = (this.offered(cx), this.current(cx));
        cx.observe(&YoutubeAuth::global(cx), |this: &mut Services, _, cx| {
            this.youtube_starting = false;
            this.follow(cx);
        })
        .detach();
        cx.observe(&SoundCloudAuth::global(cx), |this: &mut Services, _, cx| {
            this.follow(cx);
        })
        .detach();
    });
}

impl Services {
    fn is_offered(&self, service: MusicService, cx: &App) -> bool {
        match service {
            MusicService::Youtube => {
                self.youtube_starting || YoutubeAuth::global(cx).read(cx).is_signed_in()
            }
            MusicService::SoundCloud => {
                let auth = SoundCloudAuth::global(cx).read(cx);
                // signing in again after the session ended
                auth.is_signed_in() || (auth.is_waiting() && soundcloud::session::profile().is_some())
            }
        }
    }

    /// The services somebody is signed in to.
    pub fn offered(&self, cx: &App) -> Vec<MusicService> {
        let mut offered = MusicService::ALL.to_vec();
        offered.retain(|service| self.is_offered(*service, cx));
        offered
    }

    /// The service to show; YouTube, which needs no account, when nobody is signed in.
    pub fn current(&self, cx: &App) -> MusicService {
        pick(&self.offered(cx), self.chosen)
    }

    /// Whether something of `id`'s service is shown. All is while there is nothing to choose, so
    /// that nothing kept here is out of reach.
    pub fn shows(&self, id: &str, cx: &App) -> bool {
        self.offered(cx).len() < 2 || MusicService::of(id) == self.current(cx)
    }

    pub fn choose(&mut self, service: MusicService, cx: &mut Context<Self>) {
        self.chosen = Some(service);
        storage::save(STORAGE_KEY, &service);
        self.follow(cx);
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let now = (self.offered(cx), self.current(cx));
        if self.seen != now {
            self.seen = now;
            cx.notify();
        }
    }
}

/// Whether the track is liked in the player or in its service's account.
pub fn is_liked(id: &str, cx: &App) -> bool {
    Library::global(cx).read(cx).is_liked(id)
        || AccountLikes::global(cx).read(cx).liking(id).is_some()
}

/// The liked songs of the shown service: those liked in the player, then the account's.
pub fn liked_songs(cx: &App) -> Vec<Track> {
    let services = Services::global(cx).read(cx);
    let both = services.offered(cx).len() > 1;
    let current = services.current(cx);
    let library = Library::global(cx).read(cx);
    let own = library
        .liked()
        .iter()
        .filter(|track| !both || MusicService::of(&track.id) == current);
    let account = &AccountLikes::global(cx).read(cx).of(current).tracks;
    let mut seen = HashSet::new();
    own.chain(account)
        .filter(|track| seen.insert(track.id.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{MusicService::*, *};

    #[test]
    fn shows_the_chosen_service_only_while_signed_in() {
        assert_eq!(pick(&[], Some(SoundCloud)), Youtube);
        assert_eq!(pick(&[SoundCloud], None), SoundCloud);
        assert_eq!(pick(&[SoundCloud], Some(Youtube)), SoundCloud);
        assert_eq!(pick(&[Youtube, SoundCloud], None), Youtube);
        assert_eq!(pick(&[Youtube, SoundCloud], Some(SoundCloud)), SoundCloud);
    }

    #[test]
    fn ids_name_their_service() {
        assert_eq!(MusicService::of("sc:1"), SoundCloud);
        assert_eq!(MusicService::of("sc:playlist:1"), SoundCloud);
        assert_eq!(MusicService::of("fJ9rUzIMcZQ"), Youtube);
    }
}
