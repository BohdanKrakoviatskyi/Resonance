//! The `Player` entity: the runtime half of `playerRuntime.ts` (loading, engine events, stalls,
//! devices, persistence, refill and preload). The commands are in `commands.rs`.

use std::time::{Duration, Instant};

use futures::{StreamExt as _, channel::mpsc::unbounded};
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Subscription, Task};

use super::{
    audio::{Engine, EngineEvent, decode::Input, dsp::DspParams, output},
    hooks,
    queue::{Advance, Core, Extension, Failure, FailureKind},
    session,
    state::{
        AudioQuality, DoubleClick, MiniPlayerStyle, PlayerState, PlayerStatus, Repeat,
        SYSTEM_DEFAULT_DEVICE_ID,
    },
    stream::{Prepared, now_ms},
    volume,
};
use crate::{
    innertube,
    models::Track,
    runtime, sources,
    state::{SignInReason, YoutubeAuth, YoutubeAuthEvent},
    storage,
};

const TICK: Duration = Duration::from_millis(250);
const DEVICE_POLL: Duration = Duration::from_millis(1500);
const EXTEND_DEBOUNCE: Duration = Duration::from_millis(400);
const SAVE_DELAY: Duration = Duration::from_millis(300);
/// A buffering hiccup shorter than this never shows.
const WAITING_GRACE: Duration = Duration::from_millis(300);
/// Playback must get this far past a recovery before it may recover again.
const RECOVERY_HOLD_MS: u64 = 3000;

/// What listeners (history, toasts) hear about.
// boxing `Track` would change the public event shape for no runtime gain here
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum PlayerEvent {
    TrackStarted(Track),
    TrackFinished,
    Error(Failure),
}

/// The track handed to the engine, or about to be.
pub(super) struct Loaded {
    load: u64,
    pub(super) prepared: Prepared,
    pub(super) ready: bool,
}

/// The one player of the app.
pub struct Player {
    pub(super) core: Core,
    pub(super) engine: Engine,
    load: u64,
    pub(super) loaded: Option<Loaded>,
    pub(super) start_ms: u64,
    started_at: Instant,
    ttfb_ms: u64,
    pub(super) last_loaded_id: Option<String>,
    recovery_attempts: u32,
    recovery_hold_ms: Option<u64>,
    pub(super) stalled_since: Option<Instant>,
    pub(super) preloaded: Option<Prepared>,
    pub(super) preloading: Option<String>,
    pub(super) fetching: bool,
    /// The request whose answer added no tracks; it is not asked again for this track.
    empty_extension: Option<Extension>,
    /// The queue ran dry and waits for similar tracks (`Some(auto_end)`).
    pub(super) waiting_advance: Option<bool>,
    pub(super) muted_level: f32,
    resume_saved: Instant,
    resume_key: (Option<String>, PlayerStatus, bool),
    devices: output::OutputSnapshot,
    pub(super) load_task: Option<Task<()>>,
    pub(super) preload_task: Option<Task<()>>,
    pub(super) extend_task: Option<Task<()>>,
    save_task: Option<Task<()>>,
    /// Waits for the answer to the sign-in dialog.
    sign_in: Option<Subscription>,
    _background: Vec<Task<()>>,
}

impl EventEmitter<PlayerEvent> for Player {}

struct PlayerGlobal(Entity<Player>);

impl Global for PlayerGlobal {}

pub(super) fn dsp_params(state: &PlayerState) -> DspParams {
    DspParams {
        rate: state.playback_rate,
        semitones: state.pitch_semitones,
        pitch_linked: state.pitch_linked,
        reverb_enabled: state.reverb_enabled,
        reverb_level: state.reverb_level,
        eq_enabled: state.eq_enabled,
        eq_gains: state.eq_gains.clone(),
    }
}

fn failure_kind(error: &innertube::Error) -> FailureKind {
    match error {
        innertube::Error::Network(_) => FailureKind::Offline,
        innertube::Error::Refused(_)
        | innertube::Error::Http {
            status: 403 | 429, ..
        } => FailureKind::Refused,
        innertube::Error::Protected => FailureKind::Protected,
        _ => FailureKind::Unavailable,
    }
}

/// The next resolve must not answer with the stream that just failed. A refused one is already
/// replaced by the download.
fn forget_stream(track_id: &str, error: Option<&innertube::Error>) {
    if !error.is_some_and(innertube::audio::is_refusal) {
        innertube::audio::forget(track_id);
    }
}

impl Player {
    /// Creates the player and restores the last session, paused.
    pub fn init(cx: &mut App) {
        let player = cx.new(Self::new);
        cx.set_global(PlayerGlobal(player));
    }

    pub fn global(cx: &App) -> Entity<Player> {
        cx.global::<PlayerGlobal>().0.clone()
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let state = session::restore(
            storage::load(session::SESSION_KEY).as_ref(),
            storage::load(session::RESUME_KEY).as_ref(),
        );
        let (engine, mut events) = Engine::start(state.output_device.clone());
        engine.set_volume(state.volume);
        engine.set_params(dsp_params(&state));

        let listen = cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this
                    .update(cx, |this, cx| this.on_engine(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        });
        let (sender, mut snapshots) = unbounded();
        if let Err(error) = std::thread::Builder::new()
            .name("resonance-devices".into())
            .spawn(move || {
                let mut last = None;
                loop {
                    let next = output::list_output_devices();
                    if last.as_ref() != Some(&next) {
                        last = Some(next.clone());
                        if sender.unbounded_send(next).is_err() {
                            break;
                        }
                    } else if sender.is_closed() {
                        break;
                    }
                    std::thread::sleep(DEVICE_POLL);
                }
            })
        {
            log::error!("device watcher: {error}");
        }
        let devices = cx.spawn(async move |this, cx| {
            let mut first = true;
            while let Some(snapshot) = snapshots.next().await {
                let initial = std::mem::replace(&mut first, false);
                if this
                    .update(cx, |this, cx| this.on_devices(snapshot, initial, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        cx.on_app_quit(|this, _| {
            this.save_now();
            storage::flush();
            async {}
        })
        .detach();

        Self {
            resume_key: (
                state.current_track().map(|t| t.id.clone()),
                state.status,
                state.resume_on_start,
            ),
            start_ms: state.position_ms,
            core: Core::new(state),
            engine,
            load: 0,
            loaded: None,
            started_at: Instant::now(),
            ttfb_ms: 0,
            last_loaded_id: None,
            recovery_attempts: 0,
            recovery_hold_ms: None,
            stalled_since: None,
            preloaded: None,
            preloading: None,
            fetching: false,
            empty_extension: None,
            waiting_advance: None,
            muted_level: 0.7,
            resume_saved: Instant::now(),
            devices: output::OutputSnapshot::default(),
            load_task: None,
            preload_task: None,
            extend_task: None,
            save_task: None,
            sign_in: None,
            _background: vec![listen, tick, devices],
        }
    }

    pub fn state(&self) -> &PlayerState {
        &self.core.state
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.core.state.current_track()
    }

    /// The exact position, for animations.
    pub fn position_now(&self) -> u64 {
        if self.loaded.is_some() && self.load_task.is_none() {
            let position = self.engine.position_ms();
            let duration = self.core.state.duration_ms;
            if duration > 0 {
                position.min(duration)
            } else {
                position
            }
        } else {
            self.core.state.position_ms
        }
    }

    /// The outputs present now.
    pub fn output_devices(&self) -> &[output::OutputDevice] {
        &self.devices.devices
    }

    /// The name of the system default output.
    pub fn default_output_label(&self) -> Option<&str> {
        self.devices.default_label.as_deref()
    }

    pub(super) fn loaded(&self) -> Option<(&Prepared, bool)> {
        self.loaded.as_ref().map(|l| (&l.prepared, l.ready))
    }

    pub(super) fn ttfb_ms(&self) -> u64 {
        self.ttfb_ms
    }

    pub(super) fn recovery_attempts(&self) -> u32 {
        self.recovery_attempts
    }

    pub(super) fn sample_rate(&self) -> Option<u32> {
        self.engine.sample_rate()
    }

    fn save_now(&mut self) {
        self.save_task = None;
        let mut snapshot = self.core.state.clone();
        snapshot.position_ms = self.position_now();
        storage::save(session::SESSION_KEY, &session::serialize(&snapshot));
        self.save_resume();
    }

    pub(super) fn save_resume(&mut self) {
        self.resume_saved = Instant::now();
        match session::resume_value(&self.core.state) {
            Some(value) => storage::save(session::RESUME_KEY, &value),
            None => storage::remove(session::RESUME_KEY),
        }
    }

    /// Notifies and persists after anything but a position tick.
    pub(super) fn commit(&mut self, cx: &mut Context<Self>) {
        let key = (
            self.current_track().map(|t| t.id.clone()),
            self.core.state.status,
            self.core.state.resume_on_start,
        );
        if key != self.resume_key {
            self.resume_key = key;
            self.save_resume();
        }
        if self.save_task.is_none() {
            self.save_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                let _ = this.update(cx, |this, _| this.save_now());
            }));
        }
        cx.notify();
    }

    /// Silences the engine and drops whatever was loading.
    pub(super) fn unload(&mut self) {
        self.load_task = None;
        self.loaded = None;
        self.stalled_since = None;
        self.engine.stop();
    }

    /// `loadAndPlay` of the current track.
    pub(super) fn load(&mut self, start_ms: u64, bypass_cache: bool, cx: &mut Context<Self>) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };
        let is_new = self.last_loaded_id.as_ref() != Some(&track.id);
        if is_new {
            self.recovery_attempts = 0;
            self.recovery_hold_ms = None;
        }
        self.core.apply_track_audio_settings(&track.id, is_new);
        self.last_loaded_id = Some(track.id.clone());
        self.unload();
        self.load += 1;
        self.waiting_advance = None;
        self.empty_extension = None;
        self.start_ms = start_ms;
        self.started_at = Instant::now();
        self.core.state.status = PlayerStatus::Loading;
        self.core.state.error = None;
        self.core.state.position_ms = start_ms;
        self.engine.set_params(dsp_params(&self.core.state));
        self.engine.set_volume(self.core.state.volume);

        if let Some(error) = self
            .preloaded
            .as_ref()
            .filter(|p| p.meta.track_id == track.id)
            .and_then(Prepared::error)
        {
            forget_stream(&track.id, Some(&error));
        }
        let preloaded = self
            .preloaded
            .take_if(|p| p.meta.track_id == track.id && !bypass_cache && !p.expired());
        if let Some(prepared) = preloaded.or_else(|| Prepared::from_disk(&track, bypass_cache)) {
            self.attach(prepared);
        } else if track.is_local() {
            let message = format!("no file for {}", track.id);
            self.load_task = Some(cx.spawn(async move |this, cx| {
                // fail on a later turn, so a queue of missing files does not recurse
                cx.background_executor()
                    .timer(Duration::from_millis(1))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.load_task = None;
                    this.failed(FailureKind::Unavailable, message, cx);
                });
            }));
        } else {
            if self.preloading.as_ref() != Some(&track.id) {
                self.preload_task = None;
                self.preloading = None;
            }
            let load = self.load;
            let requested = now_ms();
            let id = track.id.clone();
            self.load_task = Some(cx.spawn(async move |this, cx| {
                let result = runtime::io(async move { sources::resolve(&id).await }).await;
                let _ = this.update(cx, |this, cx| {
                    if this.load != load {
                        return;
                    }
                    this.load_task = None;
                    match result.map_err(innertube::Error::from).and_then(|r| r) {
                        Ok(stream) => {
                            this.attach(Prepared::from_stream(&track, stream, requested));
                            cx.notify();
                        }
                        Err(error) if this.ask_to_sign_in(&error, cx) => {}
                        Err(innertube::Error::SignInRequired) => {
                            this.core.state.status = PlayerStatus::Paused;
                            cx.emit(PlayerEvent::Error(Failure {
                                title_key: "youtube_auth.title",
                                description_key: Some("youtube_auth.description"),
                                description: None,
                                skip: false,
                            }));
                            this.commit(cx);
                        }
                        Err(error) => this.failed(failure_kind(&error), error.to_string(), cx),
                    }
                });
            }));
        }
        self.commit(cx);
    }

    fn attach(&mut self, prepared: Prepared) {
        self.ttfb_ms = self.started_at.elapsed().as_millis() as u64;
        self.engine
            .load(self.load, prepared.input.clone(), self.start_ms);
        self.engine.set_playing(true);
        self.loaded = Some(Loaded {
            load: self.load,
            prepared,
            ready: false,
        });
    }

    /// Keeps a track YouTube refused and offers to sign in instead of skipping it. `false`: there
    /// is nothing to offer.
    pub(super) fn ask_to_sign_in(
        &mut self,
        error: &innertube::Error,
        cx: &mut Context<Self>,
    ) -> bool {
        let (kind, message) = (failure_kind(error), error.to_string());
        let helps = matches!(
            error,
            innertube::Error::Refused(_) | innertube::Error::SignInRequired
        );
        let youtube = YoutubeAuth::global(cx);
        if !helps || !youtube.read(cx).may_prompt() {
            return false;
        }
        let load = self.load;
        self.sign_in = Some(cx.subscribe(&youtube, move |this, _, event, cx| {
            // another track was chosen meanwhile
            if this.load != load {
                return;
            }
            match event {
                YoutubeAuthEvent::Connected(_) => this.load(this.start_ms, false, cx),
                YoutubeAuthEvent::Declined => this.failed(kind, message.clone(), cx),
            }
        }));
        self.core.state.status = PlayerStatus::Paused;
        self.commit(cx);
        youtube.update(cx, |youtube, cx| youtube.show(SignInReason::Playback, cx));
        true
    }

    fn failed(&mut self, kind: FailureKind, message: String, cx: &mut Context<Self>) {
        log::warn!("playback failed: {message}");
        self.unload();
        self.core.state.status = PlayerStatus::Error;
        self.core.state.error = Some(message.into());
        let Some(failure) = self.core.fail(kind) else {
            return self.commit(cx);
        };
        let skip = failure.skip;
        cx.emit(PlayerEvent::Error(failure));
        if skip {
            self.advance(false, cx);
        } else {
            self.commit(cx);
        }
    }

    fn on_engine(&mut self, event: EngineEvent, cx: &mut Context<Self>) {
        let number = match &event {
            EngineEvent::Ready { load, .. }
            | EngineEvent::Ended { load }
            | EngineEvent::Failed { load, .. }
            | EngineEvent::OutputFailed { load, .. } => *load,
        };
        if self.loaded.as_ref().is_none_or(|l| l.load != number) {
            return;
        }
        match event {
            EngineEvent::Ready { duration_ms, .. } => {
                if let Some(loaded) = &mut self.loaded {
                    loaded.ready = true;
                }
                if duration_ms > 0 {
                    self.core.state.duration_ms = duration_ms;
                }
                if self.core.state.status == PlayerStatus::Loading {
                    self.core.playing();
                }
                if let Some(track) = self.current_track().cloned() {
                    cx.emit(PlayerEvent::TrackStarted(track));
                }
                self.after_change(cx);
                self.commit(cx);
            }
            EngineEvent::Ended { .. } => {
                cx.emit(PlayerEvent::TrackFinished);
                self.advance(true, cx);
            }
            EngineEvent::OutputFailed { message, .. } => {
                log::warn!("audio output: {message}");
                self.unload();
                self.core.state.status = PlayerStatus::Paused;
                self.core.state.error = Some(message.clone().into());
                cx.emit(PlayerEvent::Error(Failure {
                    title_key: "common.failed_to_load_track",
                    description_key: None,
                    description: Some(message),
                    skip: false,
                }));
                self.commit(cx);
            }
            EngineEvent::Failed { message, .. } => {
                let error = self.loaded.as_ref().and_then(|l| l.prepared.error());
                let position = self.position_now();
                if self.recovery_attempts < 1 {
                    self.recovery_attempts += 1;
                    self.recovery_hold_ms = Some(position + RECOVERY_HOLD_MS);
                    log::warn!("audio error, reloading at {position} ms: {message}");
                    let paused = self.core.state.status == PlayerStatus::Paused;
                    if let Some(track) = self.current_track() {
                        forget_stream(&track.id, error.as_ref());
                    }
                    self.load(position, true, cx);
                    if paused {
                        self.pause(cx);
                    }
                    return;
                }
                let kind = error
                    .as_ref()
                    .map_or(FailureKind::Unavailable, failure_kind);
                self.failed(kind, message, cx);
            }
        }
    }

    /// Publishes the position four times a second and notices stalls.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let active = matches!(
            self.core.state.status,
            PlayerStatus::Playing | PlayerStatus::Loading
        );
        let Some(loaded) = self.loaded.as_ref().filter(|l| l.ready) else {
            return;
        };
        let buffered = loaded.prepared.input.buffered_fraction();
        let position = self.position_now();
        let mut changed =
            buffered != self.core.state.buffered || position != self.core.state.position_ms;
        self.core.state.buffered = buffered;
        self.core.state.position_ms = position;
        if active {
            let near_end = position + 1000 >= self.core.state.duration_ms;
            if self.engine.starved() && !near_end {
                let since = *self.stalled_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= WAITING_GRACE
                    && self.core.state.status == PlayerStatus::Playing
                {
                    self.core.state.status = PlayerStatus::Loading;
                    changed = true;
                }
            } else {
                self.stalled_since = None;
                if self.core.state.status == PlayerStatus::Loading {
                    self.core.playing();
                    changed = true;
                }
            }
        }
        if self.recovery_hold_ms.is_some_and(|hold| position >= hold) {
            self.recovery_hold_ms = None;
            self.recovery_attempts = 0;
        }
        if active
            && self.resume_saved.elapsed().as_millis() as u64 >= session::RESUME_SAVE_INTERVAL_MS
        {
            self.save_resume();
        }
        if changed {
            cx.notify();
        }
    }

    fn on_devices(&mut self, next: output::OutputSnapshot, initial: bool, cx: &mut Context<Self>) {
        let previous = std::mem::replace(&mut self.devices, next);
        let selected = self.core.state.output_device.clone();
        let change = output::evaluate_output_change(
            (!initial).then_some(&previous),
            &self.devices,
            &selected,
        );
        if change.should_pause
            && self.core.state.pause_on_device_change
            && self.core.state.status == PlayerStatus::Playing
        {
            self.pause(cx);
        }
        if change.fallback_to_default {
            self.set_output_device(SYSTEM_DEFAULT_DEVICE_ID.to_owned(), cx);
        } else if !initial
            && selected == SYSTEM_DEFAULT_DEVICE_ID
            && previous.default_label != self.devices.default_label
        {
            self.engine.set_device(selected);
        }
        cx.notify();
    }

    /// Refill and preload after the queue or the current track changed.
    pub(super) fn after_change(&mut self, cx: &mut Context<Self>) {
        if self.core.extension_due() {
            self.schedule_extension(EXTEND_DEBOUNCE, cx);
        }
        self.preload(cx);
    }

    pub(super) fn preload(&mut self, cx: &mut Context<Self>) {
        if self.loaded.as_ref().is_none_or(|l| !l.ready) {
            return;
        }
        let state = &self.core.state;
        let Some(current) = state.current_index else {
            return;
        };
        let radio = super::radio::is_radio_context(state.context.as_deref());
        let next = state.queue.get(current + 1).or_else(|| {
            state
                .queue
                .first()
                .filter(|_| state.repeat == Repeat::All && !radio)
        });
        let Some(next) = next.cloned() else { return };
        if next.is_local()
            || Some(&next.id) == self.current_track().map(|t| &t.id)
            || self.preloading.as_ref() == Some(&next.id)
            || self
                .preloaded
                .as_ref()
                .is_some_and(|p| p.meta.track_id == next.id)
            || hooks::cached_file(&next.id).is_some()
        {
            return;
        }
        self.preloaded = None;
        self.preloading = Some(next.id.clone());
        let requested = now_ms();
        let id = next.id.clone();
        self.preload_task = Some(cx.spawn(async move |this, cx| {
            let result = runtime::io(async move { sources::resolve(&id).await }).await;
            let _ = this.update(cx, |this, _| {
                this.preloading = None;
                if let Ok(Ok(stream)) = result {
                    this.preloaded = Some(Prepared::preload_stream(&next, stream, requested));
                }
            });
        }));
    }

    /// Fetches similar tracks; a request already on the wire is left to finish.
    pub(super) fn schedule_extension(&mut self, delay: Duration, cx: &mut Context<Self>) {
        if self.fetching
            || self
                .empty_extension
                .as_ref()
                .is_some_and(|empty| self.core.extension().as_ref() == Some(empty))
        {
            return;
        }
        self.extend_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let request = this.update(cx, |this, _| {
                let request = this.core.extension();
                this.fetching = request.is_some();
                request
            });
            let Ok(Some(request)) = request else { return };
            let seed = request.seed.clone();
            let result = runtime::io(async move { sources::radio(&seed).await }).await;
            let _ = this.update(cx, |this, cx| {
                this.fetching = false;
                let added = match result.map_err(innertube::Error::from).and_then(|r| r) {
                    Ok(tracks) => this
                        .core
                        .apply_extension(&request, tracks, hooks::is_hidden),
                    Err(error) => {
                        log::warn!("similar tracks: {error}");
                        0
                    }
                };
                if added > 0 {
                    this.empty_extension = None;
                }
                if let Some(auto_end) = this.waiting_advance.take() {
                    if added > 0 {
                        this.advance(auto_end, cx);
                    } else {
                        this.core.stop();
                        this.commit(cx);
                    }
                } else if added > 0 {
                    this.preload(cx);
                    this.commit(cx);
                } else if this.core.extension_due() {
                    this.empty_extension = Some(request);
                    this.schedule_extension(EXTEND_DEBOUNCE, cx);
                }
            });
        }));
    }

    pub(super) fn advance(&mut self, auto_end: bool, cx: &mut Context<Self>) {
        match self.core.skip_next(auto_end) {
            Advance::Load => {
                self.load(0, false, cx);
                self.after_change(cx);
            }
            Advance::FetchMore => {
                self.unload();
                if self.core.extension().is_none() {
                    self.core.stop();
                } else {
                    self.waiting_advance = Some(auto_end);
                    self.schedule_extension(Duration::ZERO, cx);
                }
                self.commit(cx);
            }
            Advance::Stop => {
                self.unload();
                self.commit(cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_session_is_not_an_unavailable_track() {
        let http = |status| innertube::Error::http("videoplayback", status);
        assert_eq!(
            failure_kind(&innertube::Error::Refused(String::new())),
            FailureKind::Refused
        );
        assert_eq!(failure_kind(&http(403)), FailureKind::Refused);
        assert_eq!(
            failure_kind(&innertube::Error::Protected),
            FailureKind::Protected
        );
        assert_eq!(failure_kind(&http(404)), FailureKind::Unavailable);
        assert_eq!(
            failure_kind(&innertube::Error::Unplayable(String::new())),
            FailureKind::Unavailable
        );
    }
}
