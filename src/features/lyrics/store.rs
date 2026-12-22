//! The lyrics of the current track: `lyricsStore.ts` and the loading half of `playerEngine.ts`.

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};

use super::model::{self, is_instrumental_text};
use crate::{
    innertube, models::Lyrics, models::Track, player::Player, runtime, state::LyricsPrefs,
    state::SavedTracks, state::lyrics_library,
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

    /// Downloaded copy, then the stored one, then YouTube. Replacing the task cancels the
    /// request of the previous track.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.load = None;
        let Some(track) = self.track.clone() else {
            self.show(Phase::Idle, cx);
            return;
        };
        let read_saved = SavedTracks::global(cx).read(cx).lyrics_reader(&track.id);
        self.show(Phase::Loading, cx);
        let local = track.is_local();
        let id = track.id;
        self.load = Some(cx.spawn(async move |this, cx| {
            let key = id.clone();
            let (saved, stored) = cx
                .background_executor()
                .spawn(async move { (read_saved(), lyrics_library::read(&key)) })
                .await;
            let fresh = stored.as_ref().is_some_and(|held| {
                !lyrics_library::needs_check(held, chrono::Utc::now().timestamp_millis())
            });
            let held = match stored {
                Some(stored) if fresh => Some(stored.lyrics),
                stored => saved.or(stored.map(|held| held.lyrics)),
            };
            let has_held = held.is_some();
            if let Some(lyrics) = held
                && this
                    .update(cx, |this, cx| this.show(classify(lyrics), cx))
                    .is_err()
            {
                return;
            }
            if fresh || local {
                if !has_held {
                    this.update(cx, |this, cx| this.show(Phase::Missing, cx))
                        .ok();
                }
                return;
            }
            let key = id.clone();
            let answer = runtime::io(async move {
                let answer = innertube::lyrics::fetch(&key).await;
                if let Ok(lyrics) = &answer {
                    lyrics_library::store(&key, lyrics);
                }
                answer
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
