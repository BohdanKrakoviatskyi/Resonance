//! Pure editing logic: undo history, grapheme and word boundaries, offsets and masking.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use unicode_segmentation::UnicodeSegmentation;

pub(super) const MASK: &str = "•";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Snapshot {
    pub(super) content: String,
    pub(super) selected: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum EditKind {
    Typing,
    Erasing,
    Other,
}

/// Undo and redo snapshots; a run of typing or erasing is one step.
#[derive(Default)]
pub(super) struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last: Option<(EditKind, Instant)>,
}

impl History {
    pub(super) fn record(&mut self, before: Snapshot, kind: EditKind, now: Instant) {
        let joins = kind != EditKind::Other
            && self.last.is_some_and(|(last, at)| {
                last == kind && now.duration_since(at) < Duration::from_secs(1)
            });
        if !joins {
            self.undo.push(before);
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = Some((kind, now));
    }

    /// Ends the current run, so that the next edit is a step of its own.
    pub(super) fn seal(&mut self) {
        self.last = None;
    }

    pub(super) fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let previous = self.undo.pop()?;
        self.redo.push(current);
        self.last = None;
        Some(previous)
    }

    pub(super) fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        self.last = None;
        Some(next)
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

pub(super) fn previous_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .rev()
        .find_map(|(ix, _)| (ix < offset).then_some(ix))
        .unwrap_or(0)
}

pub(super) fn next_grapheme(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .find_map(|(ix, _)| (ix > offset).then_some(ix))
        .unwrap_or(text.len())
}

fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

pub(super) fn previous_word(text: &str, offset: usize) -> usize {
    text.split_word_bound_indices()
        .rev()
        .find_map(|(ix, word)| (ix < offset && is_word(word)).then_some(ix))
        .unwrap_or(0)
}

pub(super) fn next_word(text: &str, offset: usize) -> usize {
    text.split_word_bound_indices()
        .find_map(|(ix, word)| {
            let end = ix + word.len();
            (end > offset && is_word(word)).then_some(end)
        })
        .unwrap_or(text.len())
}

/// The word, or run of spaces, around `offset`.
pub(super) fn word_at(text: &str, offset: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .map(|(ix, word)| ix..ix + word.len())
        .find(|range| offset < range.end)
        .unwrap_or_else(|| previous_word(text, text.len())..text.len())
}

pub(super) fn utf8_offset(text: &str, utf16: usize) -> usize {
    let (mut bytes, mut units) = (0, 0);
    for ch in text.chars() {
        if units >= utf16 {
            break;
        }
        units += ch.len_utf16();
        bytes += ch.len_utf8();
    }
    bytes
}

pub(super) fn utf16_offset(text: &str, utf8: usize) -> usize {
    let (mut bytes, mut units) = (0, 0);
    for ch in text.chars() {
        if bytes >= utf8 {
            break;
        }
        bytes += ch.len_utf8();
        units += ch.len_utf16();
    }
    units
}

/// The part of `insert` that keeps the text within `max` UTF-16 units (`maxLength`).
pub(super) fn fit<'a>(
    text: &str,
    replaced: &Range<usize>,
    insert: &'a str,
    max: Option<usize>,
) -> &'a str {
    let Some(max) = max else { return insert };
    let kept =
        text[..replaced.start].encode_utf16().count() + text[replaced.end..].encode_utf16().count();
    let mut room = max.saturating_sub(kept);
    let mut end = 0;
    for ch in insert.chars() {
        if ch.len_utf16() > room {
            break;
        }
        room -= ch.len_utf16();
        end += ch.len_utf8();
    }
    &insert[..end]
}

/// Offset in the masked text of an offset in the real text.
pub(super) fn to_mask(text: &str, offset: usize) -> usize {
    text[..offset].graphemes(true).count() * MASK.len()
}

pub(super) fn from_mask(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .nth(offset / MASK.len())
        .map_or(text.len(), |(ix, _)| ix)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn snap(text: &str) -> Snapshot {
        Snapshot {
            content: text.into(),
            selected: text.len()..text.len(),
        }
    }

    #[test]
    fn typing_is_one_undo_step_and_redoes() {
        let mut history = History::default();
        let start = Instant::now();
        history.record(snap(""), EditKind::Typing, start);
        history.record(
            snap("a"),
            EditKind::Typing,
            start + Duration::from_millis(100),
        );
        history.record(
            snap("ab"),
            EditKind::Other,
            start + Duration::from_millis(200),
        );
        assert_eq!(history.undo(snap("ab!")), Some(snap("ab")));
        assert_eq!(history.undo(snap("ab")), Some(snap("")));
        assert_eq!(history.undo(snap("")), None);
        assert_eq!(history.redo(snap("")), Some(snap("ab")));
    }

    #[test]
    fn word_and_grapheme_moves() {
        let text = "hello, мир  ok";
        assert_eq!(previous_word(text, text.len()), text.find("ok").unwrap());
        assert_eq!(next_word(text, 0), 5);
        assert_eq!(&text[word_at(text, 8)], "мир");
        assert_eq!(previous_grapheme("a👍🏽", "a👍🏽".len()), 1);
    }

    #[test]
    fn max_length_counts_utf16() {
        assert_eq!(fit("ab", &(2..2), "cdef", Some(4)), "cd");
        assert_eq!(fit("ab", &(0..2), "👍👍", Some(3)), "👍");
    }

    #[test]
    fn mask_offsets_round_trip() {
        let text = "pä👍";
        for (offset, _) in text.char_indices() {
            assert_eq!(from_mask(text, to_mask(text, offset)), offset);
        }
        assert_eq!(
            utf8_offset(text, utf16_offset(text, text.len())),
            text.len()
        );
    }
}
