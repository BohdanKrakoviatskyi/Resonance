//! Discord Rich Presence: port of `electron/discord.ts` and `useDiscordSync.ts`.

mod activity;
mod client;
mod ipc;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use tokio::sync::watch;

use self::{
    activity::{Listening, activity},
    client::{Desired, STATUS},
};
use crate::{
    innertube::catalog,
    models::Track,
    player::{Player, PlayerStatus},
    runtime,
    state::DiscordSettings,
    util::cover,
};
pub use client::ConnectionStatus;

/// The Resonance Discord application id.
const APPLICATION_ID: &str = "1572906696307646464";
/// A jump of the position beyond this is a seek.
const SEEK_AFTER_MS: u64 = 2_500;
const COVER_SIDE: u32 = 544;
/// How long quitting waits for the presence to be cleared (GPUI gives 100ms).
const CLEAR_WITHIN: Duration = Duration::from_millis(90);

/// Whether the Discord app is reachable, for the settings.
pub fn status() -> ConnectionStatus {
    STATUS.lock().clone()
}

/// The state last sent on, to tell a meaningful change from the clock moving.
struct Sent {
    listening: Option<Listening>,
    at: Instant,
}

struct Presence {
    desired: watch::Sender<Desired>,
    sent: Sent,
    /// Square artwork of tracks that came with a video thumbnail; `None` when there is none.
    covers: HashMap<String, Option<String>>,
    photos: HashMap<String, Option<String>>,
    cover_task: Option<(String, Task<()>)>,
    photo_task: Option<(String, Task<()>)>,
    _subscriptions: [Subscription; 3],
}

struct PresenceHandle(#[allow(dead_code)] Entity<Presence>);
impl Global for PresenceHandle {}

fn moved(before: &Sent, now: &Option<Listening>, at: Instant) -> bool {
    match (&before.listening, now) {
        (Some(old), Some(new)) => {
            let played = if old.status == PlayerStatus::Playing {
                at.duration_since(before.at).as_millis() as u64
            } else {
                0
            };
            let expected = old.position_ms + played;
            let same = Listening {
                position_ms: old.position_ms,
                ..new.clone()
            } == *old;
            !same || new.position_ms.abs_diff(expected) > SEEK_AFTER_MS
        }
        (None, None) => false,
        _ => true,
    }
}

impl Presence {
    fn new(desired: watch::Sender<Desired>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&Player::global(cx), |this, _, cx| this.update(false, cx)),
            cx.observe(&DiscordSettings::global(cx), |this, _, cx| {
                this.update(true, cx)
            }),
            cx.on_app_quit(|this, _| {
                this.desired.send_modify(|wanted| wanted.quit = true);
                let desired = this.desired.clone();
                async move {
                    // the client drops its end once the presence is cleared
                    let _ = runtime::io(async move {
                        tokio::time::timeout(CLEAR_WITHIN, desired.closed()).await
                    })
                    .await;
                }
            }),
        ];
        Self {
            desired,
            sent: Sent {
                listening: None,
                at: Instant::now(),
            },
            covers: HashMap::new(),
            photos: HashMap::new(),
            cover_task: None,
            photo_task: None,
            _subscriptions: subscriptions,
        }
    }

    fn listening(&mut self, cx: &mut Context<Self>) -> Option<Listening> {
        let player = Player::global(cx);
        let (track, status, position_ms, duration_ms) = {
            let player = player.read(cx);
            let track = player.current_track()?.clone();
            let duration = match player.state().duration_ms {
                0 => track.duration_ms,
                known => known,
            };
            (
                track,
                player.state().status,
                player.position_now(),
                duration,
            )
        };
        let settings = DiscordSettings::global(cx).read(cx).values().clone();
        let enabled = settings.enabled;
        let cover_url = if enabled && settings.show_artwork {
            self.square_cover(&track, cx)
        } else {
            track.cover_url().to_owned()
        };
        let artist_image_url = (enabled && settings.show_artist_small_image)
            .then(|| self.artist_photo(track.artist_id()?, cx))
            .flatten();
        Some(Listening {
            status,
            track_id: if track.is_local() || track.is_soundcloud() {
                String::new()
            } else {
                track.id.clone()
            },
            title: track.title.clone(),
            artist: track.artists_line(),
            artist_id: track.artist_id().map(str::to_owned),
            album: track.album.as_ref().map(|album| album.title.clone()),
            cover_url,
            artist_image_url,
            position_ms,
            duration_ms,
        })
    }

    /// Discord shows a letterboxed video thumbnail as it is: look for the square art once.
    fn square_cover(&mut self, track: &Track, cx: &mut Context<Self>) -> String {
        let base = cover::sized(track.cover_url(), COVER_SIDE);
        let needs = base.is_empty() || base.contains("i.ytimg.com/");
        if track.is_local() || track.is_soundcloud() || !needs {
            return base;
        }
        let id = track.id.clone();
        if let Some(found) = self.covers.get(&id) {
            return found.clone().unwrap_or(base);
        }
        if self
            .cover_task
            .as_ref()
            .is_none_or(|(asked, _)| *asked != id)
        {
            let asked = id.clone();
            let task = cx.spawn(async move |this, cx| {
                let wanted = asked.clone();
                let answer = runtime::io(async move { catalog::track(&wanted).await }).await;
                let square = answer
                    .ok()
                    .and_then(Result::ok)
                    .map(|track| cover::sized(track.cover_url(), COVER_SIDE))
                    .filter(|url| !url.is_empty() && !url.contains("i.ytimg.com/"));
                let _ = this.update(cx, |this, cx| {
                    this.covers.insert(asked, square);
                    this.update(false, cx);
                });
            });
            self.cover_task = Some((id, task));
        }
        base
    }

    fn artist_photo(&mut self, artist_id: &str, cx: &mut Context<Self>) -> Option<String> {
        if let Some(found) = self.photos.get(artist_id) {
            return found.clone();
        }
        let id = artist_id.to_owned();
        if self
            .photo_task
            .as_ref()
            .is_none_or(|(asked, _)| *asked != id)
        {
            let asked = id.clone();
            let task = cx.spawn(async move |this, cx| {
                let wanted = asked.clone();
                let answer = runtime::io(async move { catalog::artist_image(&wanted).await }).await;
                let photo = answer
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .map(|url| cover::sized(&url, COVER_SIDE));
                let _ = this.update(cx, |this, cx| {
                    this.photos.insert(asked, photo);
                    this.update(false, cx);
                });
            });
            self.photo_task = Some((id, task));
        }
        None
    }

    fn update(&mut self, settings_changed: bool, cx: &mut Context<Self>) {
        let values = DiscordSettings::global(cx).read(cx).values().clone();
        let listening = if values.enabled {
            self.listening(cx)
        } else {
            None
        };
        let now = Instant::now();
        if !settings_changed && !moved(&self.sent, &listening, now) {
            return;
        }
        let desired = Desired {
            enabled: values.enabled,
            activity: activity(
                &values,
                listening.as_ref(),
                chrono::Utc::now().timestamp_millis(),
            ),
            quit: false,
        };
        self.sent = Sent { listening, at: now };
        self.desired.send_if_modified(|current| {
            let changed = *current != desired;
            if changed {
                *current = desired;
            }
            changed
        });
    }
}

pub fn init(cx: &mut App) {
    let application_id = std::env::var("RESONANCE_DISCORD_CLIENT_ID")
        .or_else(|_| std::env::var("LINER_DISCORD_CLIENT_ID"))
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| APPLICATION_ID.to_owned());
    let (desired, receiver) = watch::channel(Desired::default());
    runtime::detach(client::run(application_id, receiver));
    let presence = cx.new(|cx| {
        let mut presence = Presence::new(desired, cx);
        presence.update(true, cx);
        presence
    });
    cx.set_global(PresenceHandle(presence));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_seeks_and_changes_are_sent_on() {
        let at = Instant::now();
        let listening = Listening {
            status: PlayerStatus::Playing,
            track_id: "a".into(),
            title: "t".into(),
            artist: "b".into(),
            artist_id: None,
            album: None,
            cover_url: String::new(),
            artist_image_url: None,
            position_ms: 1_000,
            duration_ms: 100_000,
        };
        let sent = Sent {
            listening: Some(listening.clone()),
            at,
        };
        let later = at + Duration::from_secs(10);
        let played = Listening {
            position_ms: 11_000,
            ..listening.clone()
        };
        assert!(!moved(&sent, &Some(played.clone()), later));
        let sought = Listening {
            position_ms: 60_000,
            ..played.clone()
        };
        assert!(moved(&sent, &Some(sought), later));
        let paused = Listening {
            status: PlayerStatus::Paused,
            ..played
        };
        assert!(moved(&sent, &Some(paused), later));
        assert!(moved(&sent, &None, later));
    }
}
