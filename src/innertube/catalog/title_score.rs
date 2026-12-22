//! How alike two titles are (`shared/media/matching/titleScore.ts`).

use super::{
    junk::clean_base_title,
    phonetic::to_phonetic_latin,
    similarity::{token_set_ratio, token_sort_ratio},
    source_profile::SourceProfile,
};

fn best_ratio(left: &str, right: &str) -> u32 {
    token_sort_ratio(left, right).max(token_set_ratio(left, right))
}

fn is_near_substring(left: &str, right: &str) -> bool {
    let (a, b) = (left.chars().count(), right.chars().count());
    let (min, max) = (a.min(b), a.max(b));
    min >= 4 && min as f64 / max as f64 >= 0.7 && (left.contains(right) || right.contains(left))
}

pub fn title_ratio(profile: &SourceProfile, base_title: &str, full_clean: &str) -> u32 {
    let mut ratio = best_ratio(&profile.base_title, base_title)
        .max(best_ratio(&profile.full_clean, full_clean))
        .max(best_ratio(&profile.base_title, full_clean))
        .max(best_ratio(&profile.full_clean, base_title));
    if is_near_substring(&profile.base_title, base_title)
        || is_near_substring(&profile.full_clean, full_clean)
    {
        ratio = ratio.max(92);
    }
    ratio.max(best_ratio(
        &to_phonetic_latin(&profile.base_title),
        &to_phonetic_latin(base_title),
    ))
}

/// For "Title - Artist" uploads: title and artist ratios of the swapped reading.
pub fn inverted_match(
    profile: &SourceProfile,
    base_title: &str,
    artists: &[String],
) -> Option<(u32, u32)> {
    if !profile.has_two_parts {
        return None;
    }
    let title = best_ratio(&profile.part0_clean, base_title);
    let artist = artists
        .iter()
        .map(|artist| best_ratio(&profile.part1_clean, &clean_base_title(artist)))
        .max()
        .unwrap_or(0);
    (title >= 85 && artist >= 85).then_some((title, artist))
}
