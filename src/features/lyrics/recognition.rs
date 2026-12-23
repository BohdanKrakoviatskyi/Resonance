//! Which track is recognized now, what waits for it, the model downloads and the settings.
//! Port of `whisper.ts`.

use std::{
    collections::{HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};

use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, Global, SharedString, Subscription, Task,
    WeakEntity,
};
use serde::{Deserialize, Serialize};

use super::store::{LyricsState, Phase};
use crate::{
    i18n::{t, t_with},
    lyrics::{self, language},
    models::{LyricLine, Lyrics, Track},
    player::analysis,
    runtime,
    state::{
        SavedTracks,
        chosen_lyrics::{self, ChosenLyrics, Origin},
        lyrics_library,
    },
    storage,
    transcribe::{
        self, Job, Load,
        models::{self, Model, Received},
    },
    ui::{ToastOptions, ToastVariant, show_toast},
};

const STORAGE_KEY: &str = "resonance_lyrics_recognition";
pub const AUTO_LANGUAGE: &str = "auto";
/// The languages offered besides guessing by the title.
pub const LANGUAGES: [&str; 3] = ["ru", "uk", "en"];
/// Fewer lines are a stray word heard in music.
const FEWEST_LINES: usize = 2;
const TICK: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Start by itself when no source has the text.
    pub auto: bool,
    pub model: Model,
    pub load: Load,
    pub language: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            auto: false,
            model: Model::default(),
            load: Load::default(),
            language: AUTO_LANGUAGE.into(),
        }
    }
}

/// How far the recognition of a track is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The model is on its way; percent, once the size is known.
    Model(Option<u64>),
    Audio,
    Words,
}

impl Progress {
    pub fn label(self) -> SharedString {
        match self {
            Self::Model(percent) => {
                let percent = percent.map_or_else(|| "…".into(), |percent| percent.to_string());
                t_with("recognition.downloading", &[("percent", &percent)])
            }
            Self::Audio => t("recognition.preparing"),
            Self::Words => t("recognition.running"),
        }
    }
}

#[derive(Clone)]
struct Request {
    track: Track,
    model: Model,
    load: Load,
}

struct Active {
    track_id: String,
    model: Model,
    /// Part of the batch; goes on when the player moves to another track.
    background: bool,
    progress: Progress,
    _task: Task<()>,
}

struct Download {
    model: Model,
    received: Arc<Received>,
    _tasks: [Task<()>; 2],
}

/// Recognition of everything in a list that has no text.
struct Batch {
    queue: VecDeque<Track>,
    total: usize,
    found: usize,
    /// The first of the queue was looked up and has none.
    missing: bool,
    lookup: Option<Task<()>>,
}

/// The state the views show; one thing runs at a time.
pub struct Recognition {
    prefs: Prefs,
    installed: [bool; 3],
    download: Option<Download>,
    active: Option<Active>,
    /// Starts when the model is there; comes before the batch.
    waiting: Option<Request>,
    batch: Option<Batch>,
    error: Option<(String, SharedString)>,
    /// Tracks that were started by themselves already.
    tried: HashSet<String>,
    _lyrics: Subscription,
}

struct Shared(Entity<Recognition>);

impl Global for Shared {}

impl Recognition {
    /// The one instance, created on first use.
    pub fn global(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let lyrics = LyricsState::global(cx);
        let entity = cx.new(|cx: &mut Context<Self>| Self {
            prefs: storage::load(STORAGE_KEY).unwrap_or_default(),
            installed: Model::ALL.map(Model::is_installed),
            download: None,
            active: None,
            waiting: None,
            batch: None,
            error: None,
            tried: HashSet::new(),
            _lyrics: cx.observe(&lyrics, |this, lyrics, cx| this.follow(&lyrics, cx)),
        });
        cx.set_global(Shared(entity.clone()));
        entity
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn set_prefs(&mut self, change: impl FnOnce(&mut Prefs), cx: &mut Context<Self>) {
        change(&mut self.prefs);
        storage::save(STORAGE_KEY, &self.prefs);
        cx.notify();
    }

    pub fn is_installed(&self, model: Model) -> bool {
        self.installed[model as usize]
    }

    /// The model being downloaded and its percent.
    pub fn downloading(&self) -> Option<(Model, Option<u64>)> {
        let download = self.download.as_ref()?;
        Some((download.model, download.received.percent()))
    }

    /// Set while the track is recognized or waits for its model.
    pub fn progress(&self, track_id: &str) -> Option<Progress> {
        if let Some(active) = self.active.as_ref().filter(|a| a.track_id == track_id) {
            return Some(active.progress);
        }
        self.waiting.as_ref().filter(|w| w.track.id == track_id)?;
        Some(Progress::Model(
            self.downloading().and_then(|(_, percent)| percent),
        ))
    }

    /// Why the last recognition of the track gave nothing.
    pub fn error(&self, track_id: &str) -> Option<SharedString> {
        let (id, error) = self.error.as_ref()?;
        (id == track_id).then(|| error.clone())
    }

    /// Tracks checked, all of them, and texts recognized.
    pub fn batch(&self) -> Option<(usize, usize, usize)> {
        let batch = self.batch.as_ref()?;
        Some((batch.total - batch.queue.len(), batch.total, batch.found))
    }

    /// Recognizes a track now, ahead of the batch, downloading the model first if needed.
    pub fn recognize(&mut self, track: Track, model: Model, load: Load, cx: &mut Context<Self>) {
        if self.progress(&track.id).is_some() {
            return;
        }
        self.error = None;
        self.active = None;
        self.waiting = Some(Request { track, model, load });
        self.proceed(cx);
        cx.notify();
    }

    /// Stops working on a track.
    pub fn cancel(&mut self, track_id: &str, cx: &mut Context<Self>) {
        if self
            .waiting
            .as_ref()
            .is_some_and(|w| w.track.id == track_id)
        {
            self.waiting = None;
            self.download = None;
        }
        if self.active.as_ref().is_some_and(|a| a.track_id == track_id) {
            if self.active.take().is_some_and(|active| active.background) {
                self.pass_batch_track(false);
            }
            self.proceed(cx);
        }
        cx.notify();
    }

    /// Recognizes every track of a list that no source has a text of.
    pub fn start_batch(&mut self, tracks: &[Track], cx: &mut Context<Self>) {
        let longest = analysis::LONGEST_SECONDS as u64 * 1000;
        let queue: VecDeque<Track> = tracks
            .iter()
            .filter(|track| track.duration_ms <= longest)
            .cloned()
            .collect();
        if self.batch.is_some() || queue.is_empty() {
            return;
        }
        self.batch = Some(Batch {
            total: queue.len(),
            queue,
            found: 0,
            missing: false,
            lookup: None,
        });
        self.proceed(cx);
        cx.notify();
    }

    pub fn stop_batch(&mut self, cx: &mut Context<Self>) {
        self.batch = None;
        if self.active.as_ref().is_some_and(|active| active.background) {
            self.active = None;
        }
        if self.waiting.is_none() {
            self.download = None;
        }
        cx.notify();
    }

    pub fn download(&mut self, model: Model, cx: &mut Context<Self>) {
        if self.download.is_some() || self.is_installed(model) {
            return;
        }
        let received = Arc::new(Received::default());
        let counter = received.clone();
        let work = cx.spawn(async move |this, cx| {
            let answer = runtime::io(models::download(model, counter)).await;
            let error = match answer {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error.to_string()),
                Err(error) => Some(error.to_string()),
            };
            this.update(cx, |this, cx| this.downloaded(model, error, cx))
                .ok();
        });
        let ticker = cx.spawn(async move |this, cx| {
            while this.update(cx, |_, cx| cx.notify()).is_ok() {
                cx.background_executor().timer(TICK).await;
            }
        });
        self.download = Some(Download {
            model,
            received,
            _tasks: [work, ticker],
        });
        cx.notify();
    }

    /// Stops the download and what waits for it.
    pub fn cancel_download(&mut self, cx: &mut Context<Self>) {
        self.download = None;
        self.waiting = None;
        if self.active.is_none() {
            self.batch = None;
        }
        cx.notify();
    }

    pub fn delete(&mut self, model: Model, cx: &mut Context<Self>) {
        if self.active.as_ref().is_some_and(|a| a.model == model) {
            self.active = None;
            self.batch = None;
        }
        self.installed[model as usize] = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            // Windows does not delete a file that is in use
            transcribe::unload().await;
            let (removed, installed) = cx
                .background_spawn(async move { (model.delete(), model.is_installed()) })
                .await;
            if let Err(error) = removed {
                log::warn!("{model:?} not deleted: {error}");
            }
            this.update(cx, |this, cx| {
                this.installed[model as usize] = installed;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn downloaded(&mut self, model: Model, error: Option<String>, cx: &mut Context<Self>) {
        self.download = None;
        self.installed[model as usize] = model.is_installed();
        if let Some(error) = error {
            log::warn!("recognition model: {error}");
            self.batch = None;
            if let Some(request) = self.waiting.take() {
                self.error = Some((request.track.id, t("recognition.download_failed")));
            }
            show_toast(
                cx,
                t("recognition.download_failed"),
                ToastVariant::Error,
                ToastOptions::default().description(error),
            );
        }
        self.proceed(cx);
        cx.notify();
    }

    /// Another track drops the work on the previous one; a missing text may start it.
    fn follow(&mut self, lyrics: &Entity<LyricsState>, cx: &mut Context<Self>) {
        let state = lyrics.read(cx);
        let track = state.track().cloned();
        let missing = *state.phase() == Phase::Missing;
        let current = track.as_ref().map(|track| track.id.as_str());
        if self
            .waiting
            .as_ref()
            .is_some_and(|w| Some(w.track.id.as_str()) != current)
        {
            self.waiting = None;
            cx.notify();
        }
        if self
            .active
            .as_ref()
            .is_some_and(|a| !a.background && Some(a.track_id.as_str()) != current)
        {
            self.active = None;
            self.proceed(cx);
            cx.notify();
        }
        let Prefs {
            auto, model, load, ..
        } = self.prefs;
        if let Some(track) = track
            && missing
            && auto
            && self.is_installed(model)
            && self.tried.insert(track.id.clone())
        {
            self.recognize(track, model, load, cx);
        }
    }

    /// Starts what is next, unless something runs.
    fn proceed(&mut self, cx: &mut Context<Self>) {
        if self.active.is_some() {
            return;
        }
        if let Some(model) = self.waiting.as_ref().map(|request| request.model) {
            if !self.is_installed(model) {
                self.download(model, cx);
            } else if let Some(request) = self.waiting.take() {
                self.start(request, false, cx);
            }
            return;
        }
        let Prefs { model, load, .. } = self.prefs;
        let ready = self.is_installed(model);
        let Some(batch) = &mut self.batch else {
            return;
        };
        let Some(track) = batch.queue.front().cloned() else {
            let text = t_with(
                "recognition.batch_done",
                &[
                    ("found", &batch.found.to_string()),
                    ("total", &batch.total.to_string()),
                ],
            );
            self.batch = None;
            show_toast(cx, text, ToastVariant::Info, ToastOptions::default());
            return;
        };
        if !ready {
            self.download(model, cx);
        } else if batch.missing {
            self.start(Request { track, model, load }, true, cx);
        } else if batch.lookup.is_none() {
            let read_saved = SavedTracks::global(cx).read(cx).lyrics_reader(&track.id);
            batch.lookup = Some(cx.spawn(async move |this, cx| {
                let has = has_lyrics(track, read_saved, cx).await;
                this.update(cx, |this, cx| {
                    if has {
                        this.pass_batch_track(false);
                    } else if let Some(batch) = &mut this.batch {
                        batch.missing = true;
                        batch.lookup = None;
                    }
                    this.proceed(cx);
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    fn pass_batch_track(&mut self, found: bool) {
        if let Some(batch) = &mut self.batch {
            batch.queue.pop_front();
            batch.found += usize::from(found);
            batch.missing = false;
            batch.lookup = None;
        }
    }

    fn start(&mut self, request: Request, background: bool, cx: &mut Context<Self>) {
        let language = LANGUAGES
            .into_iter()
            .find(|code| *code == self.prefs.language)
            .unwrap_or_else(|| {
                let track = &request.track;
                language::guess(&format!("{} {}", track.title, track.artists_line()))
            });
        let track_id = request.track.id.clone();
        let model = request.model;
        let task = cx.spawn(async move |this, cx| {
            let track_id = request.track.id.clone();
            let answer = recognize(&this, request, language, cx).await;
            this.update(cx, |this, cx| {
                this.finished(track_id, model, background, answer, cx);
            })
            .ok();
        });
        self.active = Some(Active {
            track_id,
            model,
            background,
            progress: Progress::Audio,
            _task: task,
        });
    }

    fn finished(
        &mut self,
        track_id: String,
        model: Model,
        background: bool,
        answer: Result<Vec<LyricLine>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.active = None;
        let found = answer.is_ok();
        match answer {
            Ok(lines) => {
                let chosen = ChosenLyrics {
                    origin: Origin::Recognition,
                    lyrics: Lyrics {
                        lines,
                        synced: true,
                        source: Some(format!("Whisper {}", model.name())),
                    },
                };
                LyricsState::global(cx).update(cx, |state, cx| state.choose(&track_id, chosen, cx));
            }
            Err(error) => {
                log::warn!("{track_id} not recognized: {error}");
                self.error = Some((track_id, error));
            }
        }
        if background {
            self.pass_batch_track(found);
        }
        self.proceed(cx);
        cx.notify();
    }
}

/// Whether there is a text already or a source has one, which is then kept.
async fn has_lyrics(
    track: Track,
    read_saved: impl FnOnce() -> Option<Lyrics> + Send + 'static,
    cx: &mut AsyncApp,
) -> bool {
    let id = track.id.clone();
    let held = cx
        .background_spawn(async move {
            chosen_lyrics::exists(&id)
                || lyrics_library::read(&id).is_some()
                || read_saved().is_some_and(|lyrics| !lyrics.lines.is_empty())
        })
        .await;
    if held {
        return true;
    }
    let found = runtime::io(async move {
        let found = lyrics::find(&track).await?;
        Ok::<_, crate::innertube::Error>(lyrics_library::store(&track.id, found))
    });
    matches!(found.await, Ok(Ok(lyrics)) if !lyrics.lines.is_empty())
}

async fn recognize(
    this: &WeakEntity<Recognition>,
    request: Request,
    language: &'static str,
    cx: &mut AsyncApp,
) -> Result<Vec<LyricLine>, SharedString> {
    let failed = || t("recognition.failed");
    let file = analysis::file_of(&request.track);
    let samples = runtime::io(analysis::samples(request.track, file))
        .await
        .map_err(|_| failed())?
        .map_err(|error| {
            log::warn!("no audio to recognize: {error}");
            t("recognition.no_audio")
        })?;
    this.update(cx, |this, cx| {
        if let Some(active) = &mut this.active {
            active.progress = Progress::Words;
            cx.notify();
        }
    })
    .map_err(|_| failed())?;
    let lines = transcribe::run(Job {
        model: request.model,
        threads: request.load.threads(transcribe::cores()),
        language,
        samples,
    })
    .await
    .map_err(|error| {
        log::warn!("recognition failed: {error}");
        failed()
    })?;
    if lines.len() < FEWEST_LINES {
        return Err(t("recognition.too_short"));
    }
    Ok(lines)
}
