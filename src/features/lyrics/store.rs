//! The lyrics of the current track: `lyricsStore.ts` and the loading half of `playerEngine.ts`.

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};

use super::model::{self, is_instrumental_text};
use crate::{
    innertube, lyrics,
    models::{Lyrics, Track},
    player::Player,
    runtime,
    state::{
        LyricsPrefs, SavedTracks,
        chosen_lyrics::{self, ChosenLyrics, Origin},
        lyrics_library,
    },
};

/// What there is to show for the track.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    /// No track.
    #[default]
    Idle,
    Loading,
    Ready(Arc<Lyrics>),
    Instrumental,
    /// The track has none.
    Missing,
    /// The request failed; the i18n key of the reason.
    Failed(&'static str),
}

#[derive(Default)]
pub struct LyricsState {
    track: Option<Track>,
    phase: Phase,
    /// Set while the text was chosen by the user, not found.
    chosen: Option<Origin>,
    /// Bumped whenever the text or its offset changes.
    version: u64,
    load: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

struct Shared(Entity<LyricsState>);

impl Global for Shared {}

/// A text that only says the track has no words.
fn classify(lyrics: Lyrics) -> Phase {
    let mut texts = lyrics
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .peekable();
    if texts.peek().is_none() {
        Phase::Missing
    } else if texts.all(is_instrumental_text) && lyrics.lines.iter().any(|l| !l.text.is_empty()) {
        Phase::Instrumental
    } else {
        Phase::Ready(Arc::new(lyrics))
    }
}

impl LyricsState {
    /// The one instance; created on first use, it then follows the player.
    pub fn global(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let entity = cx.new(|cx: &mut Context<Self>| {
            let subscriptions = vec![
                cx.observe(&Player::global(cx), |this: &mut Self, _, cx| this.sync(cx)),
                cx.observe(&LyricsPrefs::global(cx), |this: &mut Self, _, cx| {
                    this.changed(cx)
                }),
            ];
            let mut state = Self {
                _subscriptions: subscriptions,
                ..Self::default()
            };
            state.sync(cx);
            state
        });
        cx.set_global(Shared(entity.clone()));
        entity
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    pub fn lyrics(&self) -> Option<&Arc<Lyrics>> {
        match &self.phase {
            Phase::Ready(lyrics) => Some(lyrics),
            _ => None,
        }
    }

    /// How the shown text was chosen, `None` for one found by itself.
    pub fn chosen(&self) -> Option<Origin> {
        self.chosen
    }

    /// Keeps `chosen` as the lyrics of a track, and shows it if that is the current one.
    pub fn choose(&mut self, track_id: &str, chosen: ChosenLyrics, cx: &mut Context<Self>) {
        // the text has a timing of its own
        LyricsPrefs::global(cx).update(cx, |prefs, cx| prefs.reset_offset(track_id, cx));
        if self
            .track
            .as_ref()
            .is_some_and(|track| track.id == track_id)
        {
            self.load = None;
            self.chosen = Some(chosen.origin);
            self.phase = classify(chosen.lyrics.clone());
            self.changed(cx);
        }
        let id = track_id.to_owned();
        cx.background_spawn(async move {
            if let Err(error) = chosen_lyrics::store(&id, &chosen) {
                log::error!("chosen lyrics of {id} not stored: {error}");
            }
        })
        .detach();
    }

    /// Goes back to the text the sources have.
    pub fn forget_choice(&mut self, track_id: &str, cx: &mut Context<Self>) {
        LyricsPrefs::global(cx).update(cx, |prefs, cx| prefs.reset_offset(track_id, cx));
        let id = track_id.to_owned();
        cx.spawn(async move |this, cx| {
            let key = id.clone();
            let removed = cx
                .background_spawn(async move { chosen_lyrics::remove(&key) })
                .await;
            if let Err(error) = removed {
                log::error!("chosen lyrics of {id} not removed: {error}");
            }
            this.update(cx, |this, cx| {
                if this.track.as_ref().is_some_and(|track| track.id == id) {
                    this.load(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// The user's offset for this track.
    pub fn offset_ms(&self, cx: &App) -> i64 {
        self.track.as_ref().map_or(0, |track| {
            LyricsPrefs::global(cx).read(cx).offset(&track.id)
        })
    }

    pub fn set_offset(&mut self, offset_ms: i64, cx: &mut Context<Self>) {
        if let Some(id) = self.track.as_ref().map(|track| track.id.clone()) {
            LyricsPrefs::global(cx).update(cx, |prefs, cx| prefs.set_offset(&id, offset_ms, cx));
        }
    }

    pub fn adjust_offset(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        let next = self.offset_ms(cx) + delta_ms;
        self.set_offset(next, cx);
    }

    /// The lines as the view draws them.
    pub fn model(&self, cx: &App) -> Option<model::Model> {
        Some(model::build(self.lyrics()?, self.offset_ms(cx)))
    }

    /// Asks again, after an error or a report.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.version += 1;
        cx.notify();
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let current = Player::global(cx).read(cx).current_track();
        if current.map(|t| &t.id) == self.track.as_ref().map(|t| &t.id) {
            return;
        }
        self.track = current.cloned();
        let id = self.track.as_ref().map(|track| track.id.clone());
        LyricsPrefs::global(cx).update(cx, |prefs, cx| prefs.set_current_track(id, cx));
        self.load(cx);
    }

    fn show(&mut self, phase: Phase, cx: &mut Context<Self>) {
        if self.phase != phase {
            self.phase = phase;
            self.changed(cx);
        }
    }

    /// The chosen text, else the downloaded copy, the stored one and then the sources. Replacing the task cancels the
    /// request of the previous track.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.load = None;
        self.chosen = None;
        let Some(track) = self.track.clone() else {
            self.show(Phase::Idle, cx);
            return;
        };
        let read_saved = SavedTracks::global(cx).read(cx).lyrics_reader(&track.id);
        self.show(Phase::Loading, cx);
        // a file without tags has only its name to search for
        let nameless = track.is_local() && track.artists_line().is_empty();
        let id = track.id.clone();
        self.load = Some(cx.spawn(async move |this, cx| {
            let key = id.clone();
            let (chosen, saved, stored) = cx
                .background_executor()
                .spawn(async move {
                    let chosen = chosen_lyrics::read(&key);
                    (chosen, read_saved(), lyrics_library::read(&key))
                })
                .await;
            if let Some(chosen) = chosen {
                this.update(cx, |this, cx| {
                    this.chosen = Some(chosen.origin);
                    this.show(classify(chosen.lyrics), cx);
                })
                .ok();
                return;
            }
            let fresh = stored.as_ref().is_some_and(|held| {
                !lyrics_library::needs_check(held, chrono::Utc::now().timestamp_millis())
            });
            let held = match stored {
                Some(stored) if fresh => Some(stored.lyrics),
                stored => {
                    let stored = stored.map(|held| held.lyrics);
                    match (saved, stored) {
                        (Some(a), Some(b)) if b.quality() > a.quality() => Some(b),
                        (saved, stored) => saved.or(stored),
                    }
                }
            };
            let has_held = held.is_some();
            if let Some(lyrics) = held
                && this
                    .update(cx, |this, cx| this.show(classify(lyrics), cx))
                    .is_err()
            {
                return;
            }
            if fresh || nameless {
                if !has_held {
                    this.update(cx, |this, cx| this.show(Phase::Missing, cx))
                        .ok();
                }
                return;
            }
            let key = id.clone();
            let answer = runtime::io(async move {
                let found = lyrics::find(&track).await?;
                Ok(lyrics_library::store(&key, found))
            })
            .await;
            let phase = match answer {
                Ok(Ok(lyrics)) => Some(classify(lyrics)),
                _ if has_held => None,
                Ok(Err(innertube::Error::NotFound)) => Some(Phase::Missing),
                Ok(Err(error)) => Some(Phase::Failed(error.message_key())),
                Err(_) => Some(Phase::Failed("player.failed_load_lyrics")),
            };
            if let Some(phase) = phase {
                this.update(cx, |this, cx| this.show(phase, cx)).ok();
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LyricLine;

    fn lyrics(texts: &[&str]) -> Lyrics {
        Lyrics {
            lines: texts
                .iter()
                .map(|text| LyricLine {
                    text: (*text).into(),
                    ..LyricLine::default()
                })
                .collect(),
            synced: false,
            source: None,
        }
    }

    #[test]
    fn empty_and_instrumental_answers_are_told_apart() {
        assert_eq!(classify(lyrics(&[])), Phase::Missing);
        assert_eq!(classify(lyrics(&["[Instrumental]"])), Phase::Instrumental);
        assert_eq!(classify(lyrics(&["♪"])), Phase::Instrumental);
        assert!(matches!(classify(lyrics(&["a red door"])), Phase::Ready(_)));
    }
}
