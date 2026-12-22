//! `HighlightedText.tsx` with `findHighlightRanges` of `shared/utils/trackSearch.ts`.

use std::ops::Range;

use gpui::{App, HighlightStyle, IntoElement, RenderOnce, SharedString, StyledText, Window};
use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};

use crate::theme::ActiveTheme as _;

/// Case and accents folded, typographic apostrophes and dashes made plain.
fn fold_char(ch: char) -> impl Iterator<Item = char> {
    std::iter::once(ch)
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' | '`' | '\u{00B4}' => '\'',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            other => other,
        })
        .flat_map(char::to_lowercase)
}

fn tokenize(query: &str) -> Vec<String> {
    let folded: String = query.chars().flat_map(fold_char).collect();
    folded.split_whitespace().map(str::to_owned).collect()
}

/// Byte ranges of `text` covered by the words of `query`, merged and in order.
pub fn find_highlight_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let tokens = tokenize(query);
    if text.is_empty() || tokens.is_empty() {
        return Vec::new();
    }
    let mut folded = String::new();
    // for every folded byte, the original character it came from
    let mut origin = Vec::new();
    for (at, ch) in text.char_indices() {
        for c in fold_char(ch) {
            folded.push(c);
            origin.resize(folded.len(), at..at + ch.len_utf8());
        }
    }
    let mut ranges: Vec<Range<usize>> = tokens
        .iter()
        .flat_map(|token| {
            folded
                .match_indices(token.as_str())
                .map(|(at, _)| origin[at].start..origin[at + token.len() - 1].end)
        })
        .collect();
    ranges.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// Text with the parts matching the query softly marked. Inherits the surrounding text style.
#[derive(IntoElement)]
pub struct HighlightedText {
    text: SharedString,
    query: SharedString,
}

impl HighlightedText {
    pub fn new(text: impl Into<SharedString>, query: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            query: query.into(),
        }
    }
}

impl RenderOnce for HighlightedText {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mark = HighlightStyle {
            background_color: Some(cx.colors().text_primary.opacity(0.16)),
            ..Default::default()
        };
        let ranges = find_highlight_ranges(&self.text, &self.query);
        StyledText::new(self.text).with_highlights(ranges.into_iter().map(|range| (range, mark)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_case_accents_and_dashes() {
        assert_eq!(find_highlight_ranges("Beyoncé", "beyonce"), vec![0..8]);
        assert_eq!(
            find_highlight_ranges("ДИНАСТИЯ — madk1d", "madk дин"),
            vec![0..6, 21..25]
        );
        assert_eq!(find_highlight_ranges("Rock’n’roll", "rock'n"), vec![0..8]);
        assert!(find_highlight_ranges("abc", "  ").is_empty());
    }

    #[test]
    fn merges_overlaps() {
        assert_eq!(find_highlight_ranges("banana", "ana nan"), vec![1..5]);
    }
}
