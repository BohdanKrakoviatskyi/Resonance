//! Port of `library/saved/store/savedTracksStore.ts` and `engine/{savedTrackSync,
//! savedTrackFetcher,signOutChoice}.ts`: liked songs are downloaded in the background.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Subscription, Task, WeakEntity};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    account_likes::AccountLikes,
    cached_tracks_store::CachedTracks,
    connectivity_store::Connectivity,
    library::Library,
    saved::{SavedLibrary, SavedTrackRecord, download_audio},
    services::{MusicService, Services},
};
use crate::{
    innertube, lyrics,
    models::{Lyrics, Track},
    runtime, storage,
};

pub const ENABLED_KEY: &str = "resonance_save_liked_enabled";
pub const LIMIT_KEY: &str = "resonance_saved_limit_bytes";
pub const MEMORY_KEY: &str = "resonance_saved_sync_v1";
pub const SIGN_OUT_CHOICE_KEY: &str = "resonance_saved_sign_out_choice";
pub const DEFAULT_LIMIT_BYTES: u64 = 5 * 1024 * 1024 * 1024;

const START_DELAY: Duration = Duration::from_secs(45);
const RECONCILE_DEBOUNCE: Duration = Duration::from_secs(4);
const NETWORK_GAP_MIN_MS: u64 = 4_000;
const NETWORK_GAP_MAX_MS: u64 = 10_000;
const NETWORK_DAILY_CAP: u32 = 150;
const RATE_LIMIT_PAUSE_MS: i64 = 10 * 60_000;
const BLOCKED_PAUSE_MS: i64 = 60 * 60_000;
const RETRY_GAP: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_secs(2);
const MAX_ATTEMPTS: u32 = 5;
const DAY_MS: i64 = 24 * 60 * 60_000;
const GIVE_UP_FOR_MS: i64 = 7 * DAY_MS;
const LYRICS_GAP: Duration = Duration::from_millis(1_500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncPhase {
    #[default]
    Starting,
    Idle,
    Saving,
    Waiting,
    Offline,
    Limit,
    Disk,
    Disabled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncStatus {
    pub phase: SyncPhase,
    pub pending: usize,
    /// Unix milliseconds.
    pub resume_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignOutChoice {
    #[default]
    Ask,
    Remove,
    Keep,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SyncMemory {
    attempts: HashMap<String, u32>,
    given_up: HashMap<String, i64>,
    network_day: i64,
    network_count: u32,
}

enum Step {
    Stop,
    Sleep(Duration),
    Save(Box<Track>, Option<PathBuf>),
    Lyrics(Box<Track>),
}

/// The downloaded songs, newest first.
pub struct SavedTracks {
    library: Arc<Mutex<SavedLibrary>>,
    records: Vec<SavedTrackRecord>,
    tracks: Vec<Track>,
    paths: HashMap<String, PathBuf>,
    enabled: bool,
    sign_out_choice: SignOutChoice,
    limit_bytes: u64,
    status: SyncStatus,
    queue: VecDeque<Track>,
    memory: SyncMemory,
    lyrics_tried: HashSet<String>,
    start_at: i64,
    paused_until: i64,
    disk_full: bool,
    playing: Option<String>,
    player_busy: bool,
    worker: Option<Task<()>>,
    reconciling: Option<Task<()>>,
    connected: HashSet<MusicService>,
    _library: Subscription,
    _account_likes: Subscription,
}

global_store!(SavedTracks);

fn connected_services(cx: &App) -> HashSet<MusicService> {
    MusicService::ALL
        .into_iter()
        .filter(|service| service.session(cx).is_some())
        .collect()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// What is liked: the player's own likes and those of the signed-in accounts.
fn liked_for_download(cx: &App) -> Vec<Track> {
    let library = Library::global(cx).read(cx);
    let accounts = AccountLikes::global(cx).read(cx);
    let mut seen = HashSet::new();
    library
        .liked()
        .iter()
        .chain(accounts.of(MusicService::Youtube).tracks.iter())
        .chain(accounts.of(MusicService::SoundCloud).tracks.iter())
        .filter(|track| seen.insert(track.id.as_str()))
        .cloned()
        .collect()
}

pub(super) fn init(cx: &mut App) {
    let library = Arc::new(Mutex::new(SavedLibrary::open(
        storage::data_dir().join("saved-tracks"),
    )));
    let entity = cx.new(|cx: &mut Context<SavedTracks>| {
        let observed = cx.observe(&Library::global(cx), |this: &mut SavedTracks, _, cx| {
            this.schedule_reconcile(RECONCILE_DEBOUNCE, cx);
        });
        let observed_likes = cx.observe(&AccountLikes::global(cx), |this: &mut SavedTracks, _, cx| {
            this.schedule_reconcile(RECONCILE_DEBOUNCE, cx);
        });
        let mut store = SavedTracks {
            library,
            records: Vec::new(),
            tracks: Vec::new(),
            paths: HashMap::new(),
            enabled: storage::load(ENABLED_KEY).unwrap_or(true),
            sign_out_choice: storage::load(SIGN_OUT_CHOICE_KEY).unwrap_or_default(),
            limit_bytes: storage::load(LIMIT_KEY).unwrap_or(DEFAULT_LIMIT_BYTES),
            status: SyncStatus::default(),
            queue: VecDeque::new(),
            memory: storage::load(MEMORY_KEY).unwrap_or_default(),
            lyrics_tried: HashSet::new(),
            start_at: now_ms() + START_DELAY.as_millis() as i64,
            paused_until: 0,
            disk_full: false,
            playing: None,
            player_busy: false,
            worker: None,
            reconciling: None,
            connected: connected_services(cx),
            _library: observed,
            _account_likes: observed_likes,
        };
        store.refresh(cx);
        store.schedule_reconcile(Duration::ZERO, cx);
        store
    });
    cx.set_global(super::Handle(entity));
}

impl SavedTracks {
    /// Rereads the snapshot the UI shows.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let library = self.library.lock();
        self.records = library.records.clone();
        self.records
            .sort_by_key(|record| std::cmp::Reverse(record.saved_at));
        self.tracks = self.records.iter().map(|r| library.track_of(r)).collect();
        self.paths = self
            .records
            .iter()
            .map(|r| (r.track.id.clone(), library.audio_path(r)))
            .collect();
        cx.notify();
    }

    pub fn records(&self) -> &[SavedTrackRecord] {
        &self.records
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn is_saved(&self, track_id: &str) -> bool {
        self.paths.contains_key(track_id)
    }

    /// The downloaded audio file of a track.
    pub fn path_for(&self, track_id: &str) -> Option<PathBuf> {
        self.paths.get(track_id).cloned()
    }

    /// Reads the downloaded lyrics from disk; run the returned closure on a background thread.
    pub fn lyrics_reader(&self, track_id: &str) -> impl FnOnce() -> Option<Lyrics> + Send + 'static {
        let library = self.library.clone();
        let track_id = track_id.to_owned();
        move || library.lock().read_lyrics(&track_id)
    }

    pub fn total_bytes(&self) -> u64 {
        self.records.iter().map(|record| record.byte_size).sum()
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// `0` is unlimited.
    pub fn limit_bytes(&self) -> u64 {
        self.limit_bytes
    }

    pub fn status(&self) -> SyncStatus {
        self.status
    }

    pub fn sign_out_choice(&self) -> SignOutChoice {
        self.sign_out_choice
    }

    pub fn set_sign_out_choice(&mut self, choice: SignOutChoice, cx: &mut Context<Self>) {
        self.sign_out_choice = choice;
        storage::save(SIGN_OUT_CHOICE_KEY, &choice);
        cx.notify();
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.enabled = enabled;
        storage::save(ENABLED_KEY, &enabled);
        if enabled {
            self.memory.attempts.clear();
            self.memory.given_up.clear();
            self.save_memory();
            self.start_at = now_ms();
            self.schedule_reconcile(Duration::ZERO, cx);
        } else {
            self.worker = None;
            self.set_status(SyncPhase::Disabled, None, cx);
        }
    }

    pub fn set_limit_bytes(&mut self, bytes: u64, cx: &mut Context<Self>) {
        self.limit_bytes = bytes;
        storage::save(LIMIT_KEY, &bytes);
        self.start_at = now_ms();
        cx.notify();
        self.schedule_reconcile(Duration::ZERO, cx);
    }

    /// The player's current track: it is not deleted from under it.
    pub fn set_playing(&mut self, track_id: Option<String>, cx: &mut Context<Self>) {
        if self.playing != track_id {
            self.playing = track_id;
            self.schedule_reconcile(RECONCILE_DEBOUNCE, cx);
        }
    }

    /// Downloads wait while the player is loading.
    pub fn set_player_busy(&mut self, busy: bool) {
        self.player_busy = busy;
    }

    /// Turns downloading off and deletes everything; returns how many were deleted.
    pub fn remove_all(&mut self, cx: &mut Context<Self>) -> usize {
        let count = self.records.len();
        self.set_enabled(false, cx);
        self.queue.clear();
        self.records.clear();
        self.tracks.clear();
        self.paths.clear();
        let library = self.library.clone();
        let work = cx.background_spawn(async move { library.lock().remove_all() });
        cx.spawn(async move |this, cx| {
            work.await;
            let _ = this.update(cx, |this, cx| this.refresh(cx));
        })
        .detach();
        count
    }

    fn set_status(&mut self, phase: SyncPhase, resume_at: Option<i64>, cx: &mut Context<Self>) {
        let status = SyncStatus {
            phase,
            pending: self.queue.len(),
            resume_at,
        };
        if self.status != status {
            self.status = status;
            cx.notify();
        }
    }

    fn save_memory(&self) {
        storage::save(MEMORY_KEY, &self.memory);
    }

    fn schedule_reconcile(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.reconciling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| this.reconcile(cx));
        }));
    }

    /// Deletes what is no longer liked and queues what is missing.
    fn reconcile(&mut self, cx: &mut Context<Self>) {
        let liked = liked_for_download(cx);
        let wanted: HashSet<&str> = liked.iter().map(|t| t.id.as_str()).collect();
        let connected = connected_services(cx);
        let signed_out = self.sign_out_choice != SignOutChoice::Remove
            && self.connected.iter().any(|service| !connected.contains(service));
        self.connected = connected;
        // an unreadable library file or a sign-out must not delete the downloads
        if storage::load::<Value>("resonance_library_v1").is_some() && !signed_out {
            let stale: Vec<String> = self
                .records
                .iter()
                .map(|r| r.track.id.clone())
                .filter(|id| !wanted.contains(id.as_str()) && Some(id) != self.playing.as_ref())
                .collect();
            if !stale.is_empty() {
                self.library.lock().remove(&stale);
                self.refresh(cx);
            }
        }
        let now = now_ms();
        self.queue = liked
            .iter()
            .filter(|t| !t.id.is_empty() && !t.title.is_empty() && !t.is_local())
            .filter(|t| !self.paths.contains_key(&t.id))
            .filter(|t| {
                self.memory
                    .given_up
                    .get(&t.id)
                    .is_none_or(|since| now - since >= GIVE_UP_FOR_MS)
            })
            .cloned()
            .collect();
        self.disk_full = false;
        if !self.enabled {
            self.set_status(SyncPhase::Disabled, None, cx);
            return;
        }
        // the likes of the signed-in accounts arrive after their own sync
        let offered = Services::global(cx).read(cx).offered(cx);
        AccountLikes::global(cx).update(cx, |likes, cx| {
            for service in offered {
                likes.ensure(service, cx);
            }
        });
        self.start_worker(cx);
    }

    fn start_worker(&mut self, cx: &mut Context<Self>) {
        // a finished worker leaves `None` behind, see `next_step`
        if self.worker.is_none() {
            self.worker = Some(cx.spawn(async move |this, cx| work(this, cx).await));
        }
    }

    fn next_step(&mut self, cx: &mut Context<Self>) -> Step {
        if !self.enabled {
            self.set_status(SyncPhase::Disabled, None, cx);
            return Step::Stop;
        }
        let now = now_ms();
        let online = Connectivity::global(cx).read(cx).is_online();
        if self.queue.is_empty() {
            let missing = self
                .records
                .iter()
                .find(|r| r.lyrics.is_none() && !self.lyrics_tried.contains(&r.track.id));
            if let Some(record) = missing
                && online
                && now >= self.start_at
            {
                return Step::Lyrics(Box::new(record.track.clone()));
            }
            self.set_status(SyncPhase::Idle, None, cx);
            return Step::Stop;
        }
        let wait = |until: i64| Step::Sleep(Duration::from_millis((until - now).max(0) as u64));
        if now < self.start_at {
            self.set_status(SyncPhase::Starting, Some(self.start_at), cx);
            return wait(self.start_at);
        }
        if !online {
            self.set_status(SyncPhase::Offline, None, cx);
            return Step::Sleep(RETRY_GAP);
        }
        if self.memory.network_day != now / DAY_MS {
            self.memory.network_day = now / DAY_MS;
            self.memory.network_count = 0;
        }
        if self.memory.network_count >= NETWORK_DAILY_CAP {
            self.paused_until = (now / DAY_MS + 1) * DAY_MS;
        }
        if now < self.paused_until {
            self.set_status(SyncPhase::Waiting, Some(self.paused_until), cx);
            return wait(self.paused_until);
        }
        if self.player_busy {
            return Step::Sleep(POLL);
        }
        if self.disk_full {
            self.set_status(SyncPhase::Disk, None, cx);
            return Step::Stop;
        }
        if self.limit_bytes > 0 && self.total_bytes() >= self.limit_bytes {
            self.set_status(SyncPhase::Limit, None, cx);
            return Step::Stop;
        }
        let Some(track) = self.queue.front().cloned() else {
            return Step::Stop;
        };
        self.set_status(SyncPhase::Saving, None, cx);
        let cached = CachedTracks::global(cx).read(cx).path_for(&track.id);
        Step::Save(Box::new(track), cached)
    }

    /// Records the outcome of one download; returns how long to rest.
    fn finished(
        &mut self,
        track: Track,
        outcome: Result<bool, SaveError>,
        cx: &mut Context<Self>,
    ) -> Duration {
        let drop_queued = |queue: &mut VecDeque<Track>| queue.retain(|t| t.id != track.id);
        let rest = match outcome {
            Ok(from_network) => {
                drop_queued(&mut self.queue);
                self.memory.attempts.remove(&track.id);
                self.refresh(cx);
                // the download replaces the cached copy
                CachedTracks::global(cx).update(cx, |cache, cx| cache.remove(&track.id, cx));
                if from_network {
                    self.memory.network_count += 1;
                    let gap = rand::random_range(NETWORK_GAP_MIN_MS..NETWORK_GAP_MAX_MS);
                    Duration::from_millis(gap)
                } else {
                    Duration::ZERO
                }
            }
            Err(SaveError::Disk) => {
                self.disk_full = true;
                Duration::ZERO
            }
            Err(SaveError::Youtube(error)) => match error {
                innertube::Error::Http { status: 429, .. } => {
                    self.paused_until = now_ms() + RATE_LIMIT_PAUSE_MS;
                    Duration::ZERO
                }
                innertube::Error::Refused(_) | innertube::Error::SignInRequired => {
                    self.paused_until = now_ms() + BLOCKED_PAUSE_MS;
                    Duration::ZERO
                }
                error => {
                    drop_queued(&mut self.queue);
                    let attempts = self.memory.attempts.get(&track.id).copied().unwrap_or(0) + 1;
                    log::warn!("could not save {}: {error}", track.id);
                    if attempts >= MAX_ATTEMPTS {
                        self.memory.attempts.remove(&track.id);
                        self.memory.given_up.insert(track.id, now_ms());
                        Duration::ZERO
                    } else {
                        self.memory.attempts.insert(track.id.clone(), attempts);
                        self.queue.push_back(track);
                        RETRY_GAP
                    }
                }
            },
        };
        self.save_memory();
        rest
    }
}

enum SaveError {
    Youtube(innertube::Error),
    Disk,
}

/// The cover bytes, if it is a web picture that answers.
async fn fetch_cover(url: String) -> Option<Vec<u8>> {
    if !url.starts_with("http") {
        return None;
    }
    let response = innertube::http()
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    let response = response.error_for_status().ok()?;
    Some(response.bytes().await.ok()?.to_vec())
}

async fn work(this: WeakEntity<SavedTracks>, cx: &mut gpui::AsyncApp) {
    loop {
        let Ok(step) = this.update(cx, |this, cx| {
            let step = this.next_step(cx);
            if matches!(step, Step::Stop) {
                this.worker = None;
            }
            step
        }) else {
            return;
        };
        match step {
            Step::Stop => return,
            Step::Sleep(duration) => cx.background_executor().timer(duration).await,
            Step::Save(track, cached) => {
                let Ok(library) = this.read_with(cx, |this, _| this.library.clone()) else {
                    return;
                };
                let outcome = save(library, &track, cached, cx).await;
                let Ok(rest) = this.update(cx, |this, cx| this.finished(*track, outcome, cx))
                else {
                    return;
                };
                cx.background_executor().timer(rest).await;
            }
            Step::Lyrics(track) => {
                let id = track.id.clone();
                let Ok(library) = this.read_with(cx, |this, _| this.library.clone()) else {
                    return;
                };
                let answer = runtime::io(async move { lyrics::find(&track).await }).await;
                let lyrics = match answer.map_err(innertube::Error::from).and_then(|r| r) {
                    Ok(lyrics) => Some(Some(lyrics).filter(|l| !l.lines.is_empty())),
                    Err(innertube::Error::NotFound) => Some(None),
                    Err(error) => {
                        log::warn!("lyrics of {id}: {error}");
                        None
                    }
                };
                if let Some(lyrics) = lyrics {
                    let key = id.clone();
                    cx.background_spawn(async move {
                        if let Err(error) = library.lock().set_lyrics(&key, lyrics.as_ref()) {
                            log::warn!("lyrics not saved: {error}");
                        }
                    })
                    .await;
                }
                let done = this.update(cx, |this, cx| {
                    this.lyrics_tried.insert(id);
                    this.refresh(cx);
                });
                if done.is_err() {
                    return;
                }
                cx.background_executor().timer(LYRICS_GAP).await;
            }
        }
    }
}

/// Saves one song; `Ok(true)` when it came from the network, not from the audio cache.
async fn save(
    library: Arc<Mutex<SavedLibrary>>,
    track: &Track,
    cached: Option<PathBuf>,
    cx: &mut gpui::AsyncApp,
) -> Result<bool, SaveError> {
    let from_cache = match cached {
        Some(path) => {
            cx.background_spawn(async move { std::fs::read(path).ok() })
                .await
        }
        None => None,
    };
    let from_network = from_cache.is_none();
    let audio = match from_cache {
        Some(audio) => audio,
        None => {
            let id = track.id.clone();
            runtime::io(async move { download_audio(&id).await })
                .await
                .map_err(innertube::Error::from)
                .and_then(|result| result)
                .map_err(SaveError::Youtube)?
        }
    };
    let cover = runtime::io(fetch_cover(track.cover_url().to_owned()))
        .await
        .ok()
        .flatten();
    let track = track.clone();
    cx.background_spawn(async move { library.lock().save_track(track, &audio, cover.as_deref()) })
        .await
        .map(|()| from_network)
        .map_err(|error| {
            log::error!("download not written: {error}");
            SaveError::Disk
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::TestAppContext;

    use super::*;
    use crate::{
        soundcloud::session::Profile,
        state::{SoundCloudAuth, SoundCloudStatus, YoutubeAuth, YoutubeStatus},
    };

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            ..Track::default()
        }
    }

    #[gpui::test]
    fn liked_for_download_keeps_account_likes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::state::install(YoutubeAuth::default(), cx).update(cx, |auth, _| {
                auth.status = YoutubeStatus::SignedIn(Arc::new(Default::default()));
            });
            crate::state::install(SoundCloudAuth::default(), cx).update(cx, |auth, _| {
                auth.status = SoundCloudStatus::SignedIn(Arc::new(Profile {
                    id: 1,
                    username: "listener".into(),
                    avatar_url: None,
                }));
            });
            let library = crate::state::install(Library::default(), cx);
            let accounts = crate::state::install(AccountLikes::default(), cx);
            library.update(cx, |library, cx| {
                library.set_liked(track("local"), true, cx);
            });
            accounts.update(cx, |likes, cx| {
                likes.show(MusicService::Youtube, vec![track("yt")], cx);
                likes.show(MusicService::SoundCloud, vec![track("sc:1")], cx);
            });
            let ids: Vec<String> = liked_for_download(cx).into_iter().map(|t| t.id).collect();
            assert_eq!(ids, ["local", "yt", "sc:1"]);
        });
    }
}
