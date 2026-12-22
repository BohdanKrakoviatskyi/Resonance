//! The liked songs of the signed-in accounts, read from the services and kept in memory.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use gpui::{App, Context, Task};
use serde::{Deserialize, Serialize};

use super::{Library, SoundCloudAuth, YoutubeAuth, YoutubeStatus};
use crate::{
    innertube::{self, account},
    models::Track,
    runtime, soundcloud,
};

const STALE: Duration = Duration::from_secs(5 * 60);
const MAX_PAGES: usize = 500;

/// A service whose account has likes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LikesSource {
    #[default]
    Youtube,
    SoundCloud,
}

impl LikesSource {
    pub const ALL: [Self; 2] = [Self::SoundCloud, Self::Youtube];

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
    fn session(self, cx: &App) -> Option<String> {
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

    /// One page of likes, the newest first, and the token of the next.
    pub async fn page(self, next: Option<String>) -> innertube::Result<(Vec<Track>, Option<String>)> {
        match self {
            Self::Youtube => account::liked(next).await,
            Self::SoundCloud => Ok((soundcloud::account::liked().await?, None)),
        }
    }
}

/// The likes of one account.
#[derive(Default)]
pub struct Likes {
    session: Option<String>,
    pub tracks: Vec<Track>,
    /// Why the last read failed.
    pub error: Option<innertube::Error>,
    loaded_at: Option<Instant>,
    task: Option<Task<()>>,
}

impl Likes {
    pub fn is_loading(&self) -> bool {
        self.task.is_some()
    }
}

#[derive(Default)]
pub struct AccountLikes {
    youtube: Likes,
    soundcloud: Likes,
}

global_store!(AccountLikes);

pub(super) fn init(cx: &mut App) {
    super::install(AccountLikes::default(), cx).update(cx, |_, cx| {
        cx.observe(&YoutubeAuth::global(cx), |this: &mut AccountLikes, _, cx| {
            this.follow(LikesSource::Youtube, cx);
            this.forgive(LikesSource::Youtube, cx);
        })
        .detach();
        cx.observe(&SoundCloudAuth::global(cx), |this: &mut AccountLikes, _, cx| {
            this.follow(LikesSource::SoundCloud, cx);
            this.forgive(LikesSource::SoundCloud, cx);
        })
        .detach();
    });
}

impl AccountLikes {
    pub fn of(&self, source: LikesSource) -> &Likes {
        match source {
            LikesSource::Youtube => &self.youtube,
            LikesSource::SoundCloud => &self.soundcloud,
        }
    }

    fn of_mut(&mut self, source: LikesSource) -> &mut Likes {
        match source {
            LikesSource::Youtube => &mut self.youtube,
            LikesSource::SoundCloud => &mut self.soundcloud,
        }
    }

    /// Forgets the likes of an account that was signed out or replaced.
    fn follow(&mut self, source: LikesSource, cx: &mut Context<Self>) {
        let session = source.session(cx);
        let likes = self.of_mut(source);
        if likes.session != session {
            *likes = Likes {
                session,
                ..Likes::default()
            };
            cx.notify();
        }
    }

    /// Lets a failed read be tried again: the page was opened anew, or the account signed in again.
    pub fn forgive(&mut self, source: LikesSource, cx: &mut Context<Self>) {
        if self.of_mut(source).error.take().is_some() {
            cx.notify();
        }
    }

    /// Reads the likes unless they are fresh, being read or failed.
    pub fn ensure(&mut self, source: LikesSource, cx: &mut Context<Self>) {
        self.follow(source, cx);
        let likes = self.of(source);
        let fresh = likes.loaded_at.is_some_and(|at| at.elapsed() < STALE);
        if likes.session.is_some() && !fresh && !likes.is_loading() && likes.error.is_none() {
            self.reload(source, cx);
        }
    }

    pub fn reload(&mut self, source: LikesSource, cx: &mut Context<Self>) {
        let first_time = self.of(source).tracks.is_empty();
        let task = cx.spawn(async move |this, cx| {
            let (mut tracks, mut seen) = (Vec::new(), HashSet::new());
            let (mut next, mut failure) = (None, None);
            for _ in 0..MAX_PAGES {
                match runtime::io(source.page(next.take())).await {
                    Ok(Ok((page, token))) => {
                        tracks.extend(page.into_iter().filter(|t: &Track| seen.insert(t.id.clone())));
                        next = token;
                    }
                    Ok(Err(error)) => failure = Some(error),
                    Err(error) => failure = Some(error.into()),
                }
                if failure.is_some() || next.is_none() {
                    break;
                }
                // a long list shows while the rest of it is read
                if first_time {
                    let shown = tracks.clone();
                    let _ = this.update(cx, |this, cx| {
                        this.of_mut(source).tracks = shown;
                        cx.notify();
                    });
                }
            }
            let _ = this.update(cx, |this, cx| {
                let likes = this.of_mut(source);
                likes.task = None;
                match failure {
                    Some(error) => {
                        log::warn!("likes of {source:?}: {error}");
                        likes.error = Some(error);
                    }
                    None => {
                        likes.tracks = tracks;
                        likes.loaded_at = Some(Instant::now());
                    }
                }
                cx.notify();
            });
        });
        let likes = self.of_mut(source);
        likes.error = None;
        likes.task = Some(task);
        cx.notify();
    }

    /// How many songs are liked, in the player and in the accounts.
    pub fn count(&self, library: &Library) -> usize {
        let accounts = self.youtube.tracks.iter().chain(&self.soundcloud.tracks);
        let ids: HashSet<&str> = library
            .liked()
            .iter()
            .chain(accounts)
            .map(|track| track.id.as_str())
            .collect();
        ids.len()
    }

    #[cfg(test)]
    pub fn show(&mut self, source: LikesSource, tracks: Vec<Track>, cx: &mut Context<Self>) {
        self.follow(source, cx);
        let likes = self.of_mut(source);
        likes.task = None;
        likes.tracks = tracks;
        likes.loaded_at = Some(Instant::now());
        cx.notify();
    }
}
