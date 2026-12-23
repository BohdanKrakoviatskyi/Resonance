//! The liked songs of the signed-in accounts, read from the services and kept in memory.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use gpui::{App, Context, Task};

use super::{MusicService, SoundCloudAuth, YoutubeLibrary};
use crate::{innertube, models::Track, runtime};

const STALE: Duration = Duration::from_secs(5 * 60);
const MAX_PAGES: usize = 500;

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
        cx.observe(&SoundCloudAuth::global(cx), |this: &mut AccountLikes, _, cx| {
            this.on_auth(MusicService::SoundCloud, cx);
        })
        .detach();
    });
}

impl AccountLikes {
    pub fn of(&self, source: MusicService) -> &Likes {
        match source {
            MusicService::Youtube => &self.youtube,
            MusicService::SoundCloud => &self.soundcloud,
        }
    }

    fn of_mut(&mut self, source: MusicService) -> &mut Likes {
        match source {
            MusicService::Youtube => &mut self.youtube,
            MusicService::SoundCloud => &mut self.soundcloud,
        }
    }

    /// The service whose account likes the track.
    pub fn liking(&self, id: &str) -> Option<MusicService> {
        let service = MusicService::of(id);
        let mut tracks = self.of(service).tracks.iter();
        tracks.any(|track| track.id == id).then_some(service)
    }

    /// Reads the likes of a new account at once: the hearts of the player need them. Only then,
    /// as a refused read changes the sign-in too and would be repeated without end.
    fn on_auth(&mut self, source: MusicService, cx: &mut Context<Self>) {
        let before = self.of(source).session.clone();
        self.follow(source, cx);
        self.forgive(source, cx);
        if self.of(source).session != before {
            self.ensure(source, cx);
        }
    }

    /// Forgets the likes of an account that was signed out or replaced.
    fn follow(&mut self, source: MusicService, cx: &mut Context<Self>) {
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
    pub fn forgive(&mut self, source: MusicService, cx: &mut Context<Self>) {
        if source == MusicService::Youtube {
            YoutubeLibrary::global(cx).update(cx, |library, cx| library.forgive(cx));
            return;
        }
        if self.of_mut(source).error.take().is_some() {
            cx.notify();
        }
    }

    /// Reads the likes unless they are fresh, being read or failed.
    pub fn ensure(&mut self, source: MusicService, cx: &mut Context<Self>) {
        if source == MusicService::Youtube {
            YoutubeLibrary::global(cx).update(cx, |library, cx| library.ensure(cx));
            return;
        }
        self.follow(source, cx);
        let likes = self.of(source);
        let fresh = likes.loaded_at.is_some_and(|at| at.elapsed() < STALE);
        if likes.session.is_some() && !fresh && !likes.is_loading() && likes.error.is_none() {
            self.reload(source, cx);
        }
    }

    pub fn reload(&mut self, source: MusicService, cx: &mut Context<Self>) {
        if source == MusicService::Youtube {
            YoutubeLibrary::global(cx).update(cx, |library, cx| library.reload(cx));
            return;
        }
        let first_time = self.of(source).tracks.is_empty();
        let task = cx.spawn(async move |this, cx| {
            let (mut tracks, mut seen) = (Vec::new(), HashSet::new());
            let (mut next, mut failure) = (None, None);
            for _ in 0..MAX_PAGES {
                match runtime::io(source.liked(next.take())).await {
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

    /// The likes of an account as another store read them (YouTube Music's library sync).
    pub fn set_tracks(&mut self, source: MusicService, tracks: Vec<Track>, cx: &mut Context<Self>) {
        let session = source.session(cx);
        let likes = self.of_mut(source);
        if session.is_some() {
            likes.session = session;
        }
        likes.task = None;
        likes.tracks = tracks;
        likes.loaded_at = Some(Instant::now());
        likes.error = None;
        cx.notify();
    }

    #[cfg(test)]
    pub fn show(&mut self, source: MusicService, tracks: Vec<Track>, cx: &mut Context<Self>) {
        self.follow(source, cx);
        let likes = self.of_mut(source);
        likes.task = None;
        likes.tracks = tracks;
        likes.loaded_at = Some(Instant::now());
        cx.notify();
    }
}
