//! The queue half of `engine/playerEngine.ts`, free of audio and network so it can be tested.
//! Methods change [`PlayerState`] and tell the caller what to load or fetch next.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui::SharedString;
use rand::seq::SliceRandom as _;

use super::{
    radio::{
        is_daily_mix_context, is_radio_context, next_repeat_mode, should_refill_radio,
        similar_batch_size,
    },
    shuffle::{
        LazyShuffle, PlaylistSource, SHUFFLE_REFILL_AT, SHUFFLE_REFILL_CHUNK, SHUFFLE_WINDOW,
        is_playlist_context,
    },
    state::{PlayerState, PlayerStatus, Repeat},
};
use crate::models::Track;

pub const MAX_CONSECUTIVE_AUTO_SKIPS: u32 = 3;

/// What playing the next track takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advance {
    /// Load the current track.
    Load,
    /// The station ran dry: fetch more, then advance again.
    FetchMore,
    /// The queue is over.
    Stop,
}

/// Why a track could not be played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Unavailable,
    /// SoundCloud has only a DRM protected stream of it.
    Protected,
    /// YouTube refuses every stream: the connection, not the track.
    Refused,
    /// No network: skipping would not help.
    Offline,
}

/// The i18n texts of a playback failure and whether to go on with the next track.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub title_key: &'static str,
    pub description_key: Option<&'static str>,
    /// "Title — Artists" of the failed track.
    pub description: Option<String>,
    pub skip: bool,
}

/// A similar-tracks request and the situation it was made in.
#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    pub seed: String,
    pub batch: usize,
    session: u64,
    context: Option<SharedString>,
}

/// The state plus what the engine remembers about where the queue came from.
#[derive(Default)]
pub struct Core {
    pub state: PlayerState,
    /// Counts track changes; stale answers compare it.
    pub session: u64,
    /// The queue in the order the user gave it; shared with the playlist source and the saved
    /// upcoming order instead of being copied for each of them.
    master: Arc<Vec<Track>>,
    original_upcoming: Arc<Vec<Track>>,
    source: Option<PlaylistSource>,
    consecutive_skips: u32,
}

fn shuffled(mut tracks: Vec<Track>) -> Vec<Track> {
    tracks.shuffle(&mut rand::rng());
    tracks
}

fn restore_order(upcoming: Vec<Track>, reference: &[Track]) -> Vec<Track> {
    let mut order = HashMap::new();
    for (ix, track) in reference.iter().enumerate() {
        order.entry(track.id.as_str()).or_insert(ix);
    }
    let mut sorted = upcoming;
    sorted.sort_by_key(|t| order.get(t.id.as_str()).copied().unwrap_or(usize::MAX));
    sorted
}

/// The queue without tracks that are not playable yet. A picked one starts the next that is
/// (wrapping round); `None` when none is.
pub fn without_unavailable(
    queue: Vec<Track>,
    track: Track,
    index: Option<usize>,
) -> Option<(Vec<Track>, Track, Option<usize>)> {
    if !track.unavailable && !queue.iter().any(|t| t.unavailable) {
        return Some((queue, track, index));
    }
    let at = index
        .filter(|i| queue.get(*i).is_some_and(|t| t.id == track.id))
        .or_else(|| queue.iter().position(|t| t.id == track.id));
    let start_at = if track.unavailable {
        let from = at.unwrap_or(0);
        (0..queue.len())
            .map(|step| (from + step) % queue.len())
            .find(|i| !queue[*i].unavailable)
    } else {
        at
    };
    let start = match start_at {
        Some(i) => queue[i].clone(),
        None if !track.unavailable => track,
        None => return None,
    };
    let playable: Vec<Track> = queue.iter().filter(|t| !t.unavailable).cloned().collect();
    if playable.is_empty() {
        return Some((vec![start.clone()], start, Some(0)));
    }
    let new_index = match start_at {
        Some(i) => queue[..i].iter().filter(|t| !t.unavailable).count(),
        None => playable.iter().position(|t| t.id == start.id).unwrap_or(0),
    };
    Some((playable, start, Some(new_index)))
}

impl Core {
    pub fn new(state: PlayerState) -> Self {
        Self {
            state,
            ..Self::default()
        }
    }

    fn radio(&self) -> bool {
        is_radio_context(self.state.context.as_deref())
    }

    /// Makes `queue[index]` the loading track.
    fn select(&mut self, index: usize) {
        let duration = self.state.queue.get(index).map_or(0, |t| t.duration_ms);
        self.state.current_index = Some(index);
        self.state.position_ms = 0;
        self.state.duration_ms = duration;
        self.state.buffered = 0.0;
        self.state.status = PlayerStatus::Loading;
        self.state.error = None;
    }

    /// `playTrack`: returns false when nothing in the request can be played.
    pub fn play_track(
        &mut self,
        track: Track,
        queue: Vec<Track>,
        queue_index: Option<usize>,
        context: Option<SharedString>,
        cover: Option<SharedString>,
        preserve_queue: bool,
    ) -> bool {
        let queue = if queue.is_empty() {
            vec![track.clone()]
        } else {
            queue
        };
        let Some((mut queue, track, queue_index)) = without_unavailable(queue, track, queue_index)
        else {
            return false;
        };
        for item in &mut queue {
            if item.cover.is_none() {
                item.cover = track.cover.clone();
            }
        }
        let index = queue_index
            .filter(|i| *i < queue.len())
            .or_else(|| queue.iter().position(|t| t.id == track.id))
            .unwrap_or(0);

        self.session += 1;
        let same_queue = preserve_queue
            || queue_index.is_some_and(|i| {
                self.state.queue.len() == queue.len()
                    && self.state.queue.get(i).is_some_and(|t| t.id == track.id)
            });
        if context.is_some() || !same_queue {
            self.state.context = context.clone();
        }
        if cover.is_some() || !same_queue {
            self.state.context_cover = cover;
        }
        if same_queue {
            self.state.queue = queue;
            self.select(index);
            return true;
        }

        let shared = Arc::new(queue.clone());
        self.master = shared.clone();
        self.original_upcoming = Arc::default();
        self.source = context
            .filter(|c| is_playlist_context(Some(c)))
            .map(|c| PlaylistSource {
                context: c.to_string(),
                tracks: shared,
                shuffle: None,
                removed: HashSet::default(),
            });
        let mut index = index;
        if self.state.shuffle && queue.len() > 1 {
            let picked = queue[index].clone();
            if let Some(source) = &mut self.source {
                source.shuffle = Some(LazyShuffle::new(queue.len(), Some(index)));
                queue = std::iter::once(picked)
                    .chain(source.draw(SHUFFLE_WINDOW))
                    .collect();
                index = 0;
            } else {
                let upcoming = queue.split_off(index + 1);
                self.original_upcoming = Arc::new(upcoming.clone());
                queue.extend(shuffled(upcoming));
            }
        }
        self.state.queue = queue;
        self.select(index);
        true
    }

    /// `playShuffled`: the whole list in random order, starting at `start` or anywhere.
    pub fn play_shuffled(
        &mut self,
        tracks: Vec<Track>,
        context: Option<SharedString>,
        cover: Option<SharedString>,
        start: Option<usize>,
    ) -> bool {
        let seed = start.and_then(|i| tracks.get(i)).map(|t| t.id.clone());
        let tracks: Vec<Track> = tracks.into_iter().filter(|t| !t.unavailable).collect();
        if tracks.is_empty() {
            return false;
        }
        let seed = seed
            .and_then(|id| tracks.iter().position(|t| t.id == id))
            .unwrap_or_else(|| rand::random_range(0..tracks.len()));
        let first = tracks[seed].clone();
        self.master = Arc::new(tracks.clone());
        let queue = match context.as_deref().filter(|c| is_playlist_context(Some(c))) {
            Some(playlist) => {
                let mut source = PlaylistSource {
                    context: playlist.to_owned(),
                    shuffle: Some(LazyShuffle::new(tracks.len(), Some(seed))),
                    tracks: Arc::new(tracks),
                    removed: HashSet::default(),
                };
                let mut queue = vec![first];
                queue.extend(source.draw(SHUFFLE_WINDOW));
                self.source = Some(source);
                self.original_upcoming = Arc::default();
                queue
            }
            None => {
                let mut rest = tracks;
                rest.remove(seed);
                self.source = None;
                self.original_upcoming = Arc::new(rest.clone());
                std::iter::once(first).chain(shuffled(rest)).collect()
            }
        };
        self.state.shuffle = true;
        self.state.context = context;
        self.state.context_cover = cover;
        self.session += 1;
        self.state.queue = queue;
        self.select(0);
        true
    }

    /// Replaces the queue with an endless stream (`startRadioStation`, `startWave`).
    pub fn start_station(&mut self, queue: Vec<Track>, context: String) {
        self.session += 1;
        self.state.context = Some(context.into());
        // a station never loops back to its first track
        if self.state.repeat == Repeat::All {
            self.state.repeat = Repeat::Off;
        }
        self.state.shuffle = false;
        self.state.context_cover = queue
            .first()
            .map(|t| t.cover_url().to_owned().into())
            .filter(|c: &SharedString| !c.is_empty());
        self.state.queue = queue;
        self.original_upcoming = Arc::default();
        self.source = None;
        self.select(0);
    }

    /// Jumps to a track of the current queue, keeping its order.
    pub fn play_index(&mut self, index: usize) -> bool {
        if self.state.queue.get(index).is_none_or(|t| t.unavailable) {
            return false;
        }
        self.session += 1;
        self.select(index);
        true
    }

    fn next_index(&self, auto_end: bool) -> Option<usize> {
        let current = self.state.current_index?;
        if self.state.queue.is_empty() {
            return None;
        }
        if auto_end && self.state.repeat == Repeat::One {
            return Some(current);
        }
        if current + 1 < self.state.queue.len() {
            return Some(current + 1);
        }
        // radio never wraps to its first track
        (!self.radio() && self.state.repeat != Repeat::Off).then_some(0)
    }

    pub fn skip_next(&mut self, auto_end: bool) -> Advance {
        match self.next_index(auto_end) {
            Some(index) => {
                self.session += 1;
                self.select(index);
                Advance::Load
            }
            None if self.state.current_track().is_some()
                && (self.radio() || (auto_end && self.continues_with_similar())) =>
            {
                self.state.status = PlayerStatus::Loading;
                Advance::FetchMore
            }
            None => {
                self.stop();
                Advance::Stop
            }
        }
    }

    /// Ends playback; the queue stays.
    pub fn stop(&mut self) {
        self.state.status = PlayerStatus::Idle;
        self.state.position_ms = 0;
        self.state.duration_ms = 0;
        self.state.buffered = 0.0;
        self.state.current_index = None;
        self.state.fullscreen = false;
    }

    /// Past three seconds the track restarts (`false`); before that the previous one is selected.
    pub fn skip_previous(&mut self, position_ms: u64) -> bool {
        if self.state.queue.is_empty() || position_ms > 3000 {
            return false;
        }
        let index = match self.state.current_index {
            Some(current) if current > 0 => current - 1,
            _ if self.state.repeat == Repeat::All && !self.radio() => self.state.queue.len() - 1,
            _ => 0,
        };
        self.session += 1;
        self.select(index);
        true
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.state.repeat = repeat;
    }

    pub fn cycle_repeat(&mut self) {
        self.state.repeat = next_repeat_mode(self.state.repeat, self.radio());
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.state.shuffle == enabled {
            return;
        }
        self.state.shuffle = enabled;
        if self.reshuffle_playlist(enabled) {
            return;
        }
        let Some(current) = self
            .state
            .current_index
            .filter(|i| *i < self.state.queue.len())
        else {
            return;
        };
        let upcoming = self.state.queue.split_off(current + 1);
        if enabled {
            self.original_upcoming = Arc::new(upcoming.clone());
            self.state.queue.extend(shuffled(upcoming));
        } else {
            let reference = if self.master.is_empty() {
                &self.original_upcoming
            } else {
                &self.master
            };
            let restored = restore_order(upcoming, reference);
            self.state.queue.extend(restored);
            self.original_upcoming = Arc::default();
            if let Some(source) = self.source.as_mut() {
                source.shuffle = None;
            }
        }
    }

    fn reshuffle_playlist(&mut self, enabled: bool) -> bool {
        let (Some(current_ix), Some(current), Some(source)) = (
            self.state.current_index,
            self.state.current_track().cloned(),
            self.source.as_mut(),
        ) else {
            return false;
        };
        let Some(at) = source.index_of(&current) else {
            return false;
        };
        let ids: HashSet<&str> = source
            .tracks
            .iter()
            .filter(|t| !source.removed.contains(&t.id))
            .map(|t| t.id.as_str())
            .collect();
        let extras: Vec<Track> = self.state.queue[current_ix + 1..]
            .iter()
            .filter(|t| !ids.contains(t.id.as_str()))
            .cloned()
            .collect();
        let before: Vec<Track> = self.state.queue[..current_ix]
            .iter()
            .filter(|t| !ids.contains(t.id.as_str()))
            .cloned()
            .collect();
        self.original_upcoming = Arc::default();
        if enabled {
            source.shuffle = Some(LazyShuffle::new(source.tracks.len(), Some(at)));
            let mut queue = vec![current];
            queue.extend(extras);
            queue.extend(source.draw(SHUFFLE_WINDOW));
            self.state.queue = queue;
            self.state.current_index = Some(0);
        } else {
            source.shuffle = None;
            let live: Vec<Track> = source
                .tracks
                .iter()
                .filter(|t| !source.removed.contains(&t.id))
                .cloned()
                .collect();
            let Some(at_live) = live.iter().position(|t| t.id == current.id) else {
                return false;
            };
            let mut queue = live[..at_live].to_vec();
            queue.extend(before);
            let current_index = Some(queue.len());
            queue.push(current);
            queue.extend(extras);
            queue.extend_from_slice(&live[at_live + 1..]);
            self.state.current_index = current_index;
            self.state.queue = queue;
        }
        true
    }

    /// Tops up a lazily shuffled playlist when few tracks are left.
    fn refill_shuffle_window(&mut self) {
        let (Some(source), Some(current)) = (self.source.as_mut(), self.state.current_index) else {
            return;
        };
        if self.state.queue.len().saturating_sub(current + 1) <= SHUFFLE_REFILL_AT {
            self.state.queue.extend(source.draw(SHUFFLE_REFILL_CHUNK));
        }
    }

    fn draw_rest_of_shuffle(&mut self) {
        if let Some(source) = self.source.as_mut() {
            self.state.queue.extend(source.draw(usize::MAX));
        }
    }

    /// More of the playing playlist has loaded.
    pub fn sync_playlist_tracks(&mut self, context: &str, tracks: &[Track]) {
        let Some(source) = self.source.as_mut().filter(|s| s.context == context) else {
            return;
        };
        let last = source.tracks.last().map(|t| t.id.clone());
        let added = source.merge(tracks);
        if added.is_empty() {
            return;
        }
        if source.shuffle.is_some() {
            self.refill_shuffle_window();
        } else if self.state.queue.last().map(|t| &t.id) == last.as_ref() {
            self.state.queue.extend(added);
        }
    }

    pub fn add_to_queue(&mut self, track: Track) {
        if track.unavailable {
            return;
        }
        self.draw_rest_of_shuffle();
        if !self.master.is_empty() {
            Arc::make_mut(&mut self.master).push(track.clone());
        }
        if self.state.shuffle {
            Arc::make_mut(&mut self.original_upcoming).push(track.clone());
        }
        self.state.queue.push(track);
    }

    /// Queues after the current track; returns false when there is no queue to put it in.
    pub fn play_next(&mut self, track: Track) -> bool {
        if track.unavailable {
            return true;
        }
        if self.state.queue.is_empty() {
            return false;
        }
        let at = self
            .state
            .current_index
            .map_or(0, |i| i + 1)
            .min(self.state.queue.len());
        if !self.master.is_empty() {
            let current = self.state.current_track().map(|t| &t.id);
            let master = Arc::make_mut(&mut self.master);
            match master.iter().position(|t| Some(&t.id) == current) {
                Some(ix) => master.insert(ix + 1, track.clone()),
                None => master.push(track.clone()),
            }
        }
        if self.state.shuffle {
            Arc::make_mut(&mut self.original_upcoming).insert(0, track.clone());
        }
        self.state.queue.insert(at, track);
        true
    }

    fn forget_in_origin(&mut self, track: &Track) {
        if let Some(source) = self.source.as_mut() {
            source.removed.insert(track.id.clone());
        }
        if !self.master.is_empty() {
            Arc::make_mut(&mut self.master).retain(|item| item.id != track.id);
        }
        Arc::make_mut(&mut self.original_upcoming).retain(|item| item.id != track.id);
    }

    fn remember_inserted(&mut self, at: usize, track: &Track) {
        if let Some(source) = self.source.as_mut() {
            source.removed.remove(&track.id);
        }
        let after = at
            .checked_sub(1)
            .and_then(|index| self.state.queue.get(index))
            .map(|item| item.id.clone());
        let insert_after = |list: &mut Vec<Track>, after: Option<&String>| {
            if list.iter().any(|item| item.id == track.id) {
                return;
            }
            let position = match after {
                Some(id) => list
                    .iter()
                    .position(|item| &item.id == id)
                    .map_or(list.len(), |index| index + 1),
                None => 0,
            };
            list.insert(position, track.clone());
        };
        if !self.master.is_empty() {
            insert_after(Arc::make_mut(&mut self.master), after.as_ref());
        }
        insert_after(Arc::make_mut(&mut self.original_upcoming), after.as_ref());
    }

    /// The playing track is not removable.
    pub fn remove_from_queue(&mut self, index: usize) -> Option<Track> {
        if index >= self.state.queue.len() || Some(index) == self.state.current_index {
            return None;
        }
        let track = self.state.queue.remove(index);
        if let Some(current) = self.state.current_index.filter(|current| index < *current) {
            self.state.current_index = Some(current - 1);
        }
        self.forget_in_origin(&track);
        Some(track)
    }

    pub fn insert_into_queue(&mut self, index: usize, track: Track) {
        let at = index.min(self.state.queue.len());
        self.remember_inserted(at, &track);
        self.state.queue.insert(at, track);
        if let Some(current) = self.state.current_index.filter(|current| at <= *current) {
            self.state.current_index = Some(current + 1);
        }
    }

    pub fn reorder_queue(&mut self, from: usize, to: usize) {
        let len = self.state.queue.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let item = self.state.queue.remove(from);
        self.state.queue.insert(to, item);
        if !self.state.shuffle && !self.master.is_empty() {
            let order: HashMap<&str, usize> = self
                .state
                .queue
                .iter()
                .enumerate()
                .map(|(index, item)| (item.id.as_str(), index))
                .collect();
            Arc::make_mut(&mut self.master)
                .sort_by_key(|item| order.get(item.id.as_str()).copied().unwrap_or(usize::MAX));
        }
        if let Some(current) = self.state.current_index {
            self.state.current_index = Some(if current == from {
                to
            } else if from < current && to >= current {
                current - 1
            } else if from > current && to <= current {
                current + 1
            } else {
                current
            });
        }
    }

    pub fn clear_queue(&mut self) {
        match self.state.current_track().cloned() {
            Some(current) => {
                self.state.queue = vec![current];
                self.state.current_index = Some(0);
            }
            None => {
                self.state.queue.clear();
                self.state.current_index = None;
                self.state.fullscreen = false;
            }
        }
        self.state.context = None;
        self.state.context_cover = None;
        self.forget_origin();
    }

    fn forget_origin(&mut self) {
        self.master = Arc::default();
        self.original_upcoming = Arc::default();
        self.source = None;
    }

    /// Stops and empties everything that belongs to the listening session.
    pub fn reset_playback(&mut self) {
        self.session += 1;
        self.stop();
        self.state.queue.clear();
        self.state.context = None;
        self.state.context_cover = None;
        self.state.error = None;
        self.consecutive_skips = 0;
        self.forget_origin();
    }

    /// Removes hidden tracks still ahead in a radio or daily mix; true when the current one is hidden.
    pub fn drop_hidden(&mut self, hidden: impl Fn(&Track) -> bool) -> bool {
        let context = self.state.context.as_deref();
        if !is_radio_context(context) && !is_daily_mix_context(context) {
            return false;
        }
        let keep = self
            .state
            .current_index
            .map_or(0, |i| i + 1)
            .min(self.state.queue.len());
        let ahead = self.state.queue.split_off(keep);
        self.state
            .queue
            .extend(ahead.into_iter().filter(|t| !hidden(t)));
        self.state.current_track().is_some_and(hidden)
    }

    fn continues_with_similar(&self) -> bool {
        self.state.autoplay_similar
            && self.state.repeat == Repeat::Off
            && !is_daily_mix_context(self.state.context.as_deref())
    }

    /// Call after the queue or the current track changed: refills the shuffle window and says
    /// whether similar tracks are due (radio: one left; otherwise: on the last track).
    pub fn extension_due(&mut self) -> bool {
        self.refill_shuffle_window();
        let Some(current) = self.state.current_index else {
            return false;
        };
        if self.radio() {
            should_refill_radio(self.state.queue.len(), current)
        } else {
            current + 1 == self.state.queue.len()
        }
    }

    /// The request to make now, `None` when the queue should not grow.
    pub fn extension(&self) -> Option<Extension> {
        let seed = self.state.current_track()?;
        if seed.is_local() || (!self.radio() && !self.continues_with_similar()) {
            return None;
        }
        Some(Extension {
            seed: seed.id.clone(),
            batch: similar_batch_size(self.state.queue.len()),
            session: self.session,
            context: self.state.context.clone(),
        })
    }

    /// Appends the answer without repeats; returns how many tracks were added.
    pub fn apply_extension(
        &mut self,
        request: &Extension,
        tracks: Vec<Track>,
        hidden: impl Fn(&Track) -> bool,
    ) -> usize {
        // radio stays valid while the same station plays, anything else only for the exact track
        let stale = if self.radio() {
            self.state.context != request.context
        } else {
            self.session != request.session || !self.continues_with_similar()
        };
        if stale {
            return 0;
        }
        let mut queued: HashSet<String> = self.state.queue.iter().map(|t| t.id.clone()).collect();
        let before = self.state.queue.len();
        self.state.queue.extend(
            tracks
                .into_iter()
                .filter(|t| !t.unavailable && !hidden(t) && queued.insert(t.id.clone()))
                .take(request.batch),
        );
        self.state.queue.len() - before
    }

    /// Playback is really running: the error run is over.
    pub fn playing(&mut self) {
        self.state.status = PlayerStatus::Playing;
        self.state.error = None;
        self.consecutive_skips = 0;
    }

    /// `handlePlaybackError`: stop or skip. The caller advances when `skip` is set.
    pub fn fail(&mut self, kind: FailureKind) -> Option<Failure> {
        let track = self.state.current_track()?;
        let title = match track.artists_line() {
            artists if artists.is_empty() => track.title.clone(),
            artists => format!("{} — {artists}", track.title),
        };
        let mut failure = Failure {
            title_key: "player.track_unavailable_title",
            description_key: None,
            description: Some(title),
            skip: true,
        };
        if kind == FailureKind::Offline {
            failure = Failure {
                title_key: "connectivity.playback_blocked_toast_title",
                description_key: Some("connectivity.playback_blocked_toast_desc"),
                description: None,
                skip: false,
            };
        } else {
            self.consecutive_skips += 1;
            if kind == FailureKind::Protected {
                failure.title_key = "player.soundcloud_protected_title";
            }
            if kind == FailureKind::Refused {
                failure = Failure {
                    title_key: "player.youtube_refused_title",
                    description_key: Some("player.youtube_refused_description"),
                    description: None,
                    skip: true,
                };
            }
            if self.consecutive_skips > MAX_CONSECUTIVE_AUTO_SKIPS {
                failure.skip = false;
                if kind != FailureKind::Refused {
                    failure.title_key = "player.playback_stopped_too_many_errors";
                    failure.description = None;
                }
            }
        }
        if !failure.skip {
            self.consecutive_skips = 0;
            self.stop();
        }
        Some(failure)
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
pub(super) mod tests;
