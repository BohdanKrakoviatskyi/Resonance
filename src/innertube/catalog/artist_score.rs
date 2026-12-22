//! How alike two credit lists are (`shared/media/matching/artistScore.ts`).

use super::{
    artists::artists_match,
    phonetic::{normalize_track_string, to_phonetic_latin},
    similarity::{token_set_ratio, token_sort_ratio},
    source_profile::SourceProfile,
};

#[derive(Debug, PartialEq, Eq)]
pub struct ArtistScore {
    pub artist_exact: bool,
    pub best_artist_ratio: u32,
}

fn has_direct_match(profile: &SourceProfile, candidates: &[String], primary: &str) -> bool {
    let among = |source: &str| candidates.iter().any(|c| artists_match(source, c));
    artists_match(&profile.primary_artist, primary)
        || among(&profile.title_artist)
        || profile.artists.iter().any(|source| among(source))
}

fn has_in_title_artist(profile: &SourceProfile, candidates: &[String]) -> bool {
    let phonetic_title = to_phonetic_latin(&profile.title);
    candidates.iter().any(|artist| {
        let normalized = normalize_track_string(artist);
        normalized.chars().count() >= 3
            && (profile.full_clean.contains(&normalized)
                || phonetic_title.contains(&to_phonetic_latin(artist)))
    })
}

pub fn artist_score(profile: &SourceProfile, candidates: &[String], primary: &str) -> ArtistScore {
    if has_direct_match(profile, candidates, primary) || has_in_title_artist(profile, candidates) {
        return ArtistScore {
            artist_exact: true,
            best_artist_ratio: 100,
        };
    }
    let mut best = 0;
    for source in &profile.artists {
        for candidate in candidates {
            best = best
                .max(token_sort_ratio(source, candidate))
                .max(token_set_ratio(source, candidate))
                .max(token_sort_ratio(
                    &to_phonetic_latin(source),
                    &to_phonetic_latin(candidate),
                ));
        }
    }
    ArtistScore {
        artist_exact: best >= 85,
        best_artist_ratio: best,
    }
}
