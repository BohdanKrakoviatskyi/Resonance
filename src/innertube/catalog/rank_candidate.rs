//! Scoring one candidate against a profile (`shared/media/matching/rankCandidate.ts`).

use super::{
    artist_score::artist_score,
    artist_title::parse_artist_and_title,
    artists::artists_match,
    duration::{DISQUALIFY_DELTA_MS, duration_delta, duration_score},
    junk::clean_base_title,
    source_profile::SourceProfile,
    title_score::{inverted_match, title_ratio},
    version_tags::{compare_version_tags, version_tags},
};
use crate::models::Track;

#[derive(Debug)]
pub struct RankedCandidate {
    /// 0 to 100.
    pub score: u32,
    pub delta: Option<u64>,
    pub is_disqualified: bool,
    pub title_exact: bool,
    pub best_title_ratio: u32,
    pub artist_exact: bool,
    pub best_artist_ratio: u32,
    pub title_clean: String,
    pub primary_artist: String,
    pub version_matches: bool,
}

pub fn rank_candidate(profile: &SourceProfile, candidate: &Track) -> RankedCandidate {
    let parsed = parse_artist_and_title(&candidate.title);
    let base_title = clean_base_title(if parsed.title.is_empty() {
        &candidate.title
    } else {
        &parsed.title
    });
    let full_clean = clean_base_title(&candidate.title);
    let version = compare_version_tags(&profile.version_tags, &version_tags(&candidate.title));

    let mut artists: Vec<String> = candidate.artists.iter().map(|a| a.name.clone()).collect();
    if let Some(parsed) = parsed.artist
        && !artists.iter().any(|artist| artists_match(artist, &parsed))
    {
        artists.push(parsed);
    }
    let primary_artist = artists.first().cloned().unwrap_or_default();

    let mut best_title_ratio = title_ratio(profile, &base_title, &full_clean);
    let mut score = artist_score(profile, &artists, &primary_artist);
    if let Some((title, artist)) = inverted_match(profile, &base_title, &artists) {
        best_title_ratio = best_title_ratio.max(title);
        score.best_artist_ratio = score.best_artist_ratio.max(artist);
        score.artist_exact = true;
    }

    let delta = duration_delta(profile.duration_ms, candidate.duration_ms);
    let total = (45.0 * f64::from(best_title_ratio) / 100.0).round() as i32
        + (30.0 * f64::from(score.best_artist_ratio) / 100.0).round() as i32
        + duration_score(delta)
        + version.bonus
        - version.penalty;

    RankedCandidate {
        score: total.clamp(0, 100) as u32,
        delta,
        is_disqualified: delta.is_some_and(|delta| delta > DISQUALIFY_DELTA_MS),
        title_exact: best_title_ratio >= 90,
        best_title_ratio,
        artist_exact: score.artist_exact,
        best_artist_ratio: score.best_artist_ratio,
        title_clean: base_title,
        primary_artist,
        version_matches: version.matches,
    }
}
