//! Fuzzy ratios in percent (`shared/media/matching/similarity.ts`).

use std::collections::BTreeSet;

use super::phonetic::normalize_track_string;

pub fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, left) in a.chars().enumerate() {
        current[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let cost = usize::from(left != *right);
            current[j + 1] = (current[j] + 1)
                .min(previous[j + 1] + 1)
                .min(previous[j] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

fn percent(ratio: f64) -> u32 {
    (ratio * 100.0).round().max(0.0) as u32
}

pub fn token_sort_ratio(a: &str, b: &str) -> u32 {
    let a = normalize_track_string(a);
    let b = normalize_track_string(b);
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let sorted = |text: &str| {
        let mut words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
        words.sort_unstable();
        words.join(" ")
    };
    let (a, b) = (sorted(&a), sorted(&b));
    if a == b {
        return 100;
    }
    let longest = a.chars().count().max(b.chars().count());
    percent(1.0 - levenshtein(&a, &b) as f64 / longest as f64)
}

pub fn token_set_ratio(a: &str, b: &str) -> u32 {
    let a = normalize_track_string(a);
    let b = normalize_track_string(b);
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    if a == b {
        return 100;
    }
    let left: BTreeSet<&str> = a.split(' ').filter(|word| !word.is_empty()).collect();
    let right: BTreeSet<&str> = b.split(' ').filter(|word| !word.is_empty()).collect();
    let common: Vec<&&str> = left.intersection(&right).collect();
    if common.is_empty() {
        return 0;
    }
    let fewest = left.len().min(right.len());
    let most = left.len().max(right.len());
    if left.len() == right.len() && common.len() == left.len() {
        return 100;
    }
    let mut ratio = percent((2 * common.len()) as f64 / (left.len() + right.len()) as f64);
    if common.len() == fewest {
        let share = fewest as f64 / most as f64;
        if fewest >= 2 {
            ratio = ratio.max((share * 35.0 + 55.0).round() as u32);
        } else if fewest == 1 && common[0].chars().count() >= 5 && share >= 0.5 {
            ratio = ratio.max(72);
        }
    }
    ratio
}
