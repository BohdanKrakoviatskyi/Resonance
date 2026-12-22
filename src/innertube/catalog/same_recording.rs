//! One recording uploaded twice (`sameRecording.ts`, `clientCatalog.withoutRepeatedRecordings`).

use super::{
    rank_candidate::{RankedCandidate, rank_candidate},
    source_profile::{SourceProfile, build_source_profile},
};
use crate::models::{SearchResult, Track};

const ARTIST_CONFIRMED_DELTA_MS: u64 = 10_000;
const ARTISTLESS_DELTA_MS: u64 = 2_000;

pub type RecordingProfile = SourceProfile;

pub fn recording_profile(track: &Track, extra_artists: &[String]) -> RecordingProfile {
    let artists = track
        .artists
        .iter()
        .map(|artist| artist.name.clone())
        .chain(extra_artists.iter().cloned())
        .collect();
    build_source_profile(&track.title, artists, track.duration_ms)
}

fn is_confirmed(ranked: &RankedCandidate) -> bool {
    if ranked.is_disqualified || !ranked.version_matches {
        return false;
    }
    let Some(delta) = ranked.delta else {
        return ranked.artist_exact && ranked.best_title_ratio >= 90;
    };
    if ranked.artist_exact && ranked.best_title_ratio >= 85 {
        return delta <= ARTIST_CONFIRMED_DELTA_MS;
    }
    ranked.best_title_ratio >= 92
        && ranked.title_clean.chars().count() >= 4
        && delta <= ARTISTLESS_DELTA_MS
}

pub fn is_same_recording(profile: &RecordingProfile, candidate: &Track) -> bool {
    is_confirmed(&rank_candidate(profile, candidate))
}

/// Drops every track that repeats an earlier one; other results stay.
pub fn without_repeated_recordings(items: Vec<SearchResult>) -> Vec<SearchResult> {
    let mut kept: Vec<Track> = Vec::new();
    items
        .into_iter()
        .filter(|item| {
            let SearchResult::Track(track) = item else {
                return true;
            };
            let profile = recording_profile(track, &[]);
            if kept.iter().any(|other| is_same_recording(&profile, other)) {
                return false;
            }
            kept.push(track.clone());
            true
        })
        .collect()
}
