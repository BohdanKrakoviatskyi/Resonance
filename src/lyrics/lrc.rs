//! LRC files: line stamps `[mm:ss.xx]` and the word stamps `<mm:ss.xx>` of enhanced LRC.
//! Port of `parseLrc`, `lib/lyric-words.ts`, `lib/lrc-file.ts` and `withGaps`.

use std::sync::LazyLock;

use regex::Regex;

use crate::models::{LyricLine, LyricWord, Lyrics};

/// A line followed by a longer silence than this ends before the next one starts.
const LONGEST_LINE_MS: u64 = 14_000;
/// How long such a line is sung.
const SUNG_MS: u64 = 6_500;
const LAST_LINE_MS: u64 = 4_000;
const LAST_WORD_MS: u64 = 600;
const SHORTEST_WORD_MS: u64 = 50;

static LINE_STAMP: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[(\d+):(\d+)(?:[.:](\d+))?\]"));
static WORD_STAMP: LazyLock<Regex> = LazyLock::new(|| pattern(r"<(\d+):(\d+)(?:[.:](\d+))?>"));
static TAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[[^\]]*\]"));
static META: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^\[(ar|ti|al|offset|by|re|ve|length|au|#):([^\]]*)\]\s*$"));

pub(super) fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a valid pattern")
}

fn milliseconds(stamp: &regex::Captures<'_>) -> u64 {
    let number = |group: usize| -> u64 {
        stamp
            .get(group)
            .and_then(|digits| digits.as_str().parse().ok())
            .unwrap_or(0)
    };
    let fraction = stamp.get(3).map_or(0., |digits| {
        format!("0.{}", digits.as_str())
            .parse::<f64>()
            .unwrap_or(0.)
    });
    let whole = number(1).saturating_mul(60).saturating_add(number(2));
    whole
        .saturating_mul(1000)
        .saturating_add((fraction * 1000.).round() as u64)
}

/// The words between the stamps of an enhanced line; each lasts until the next stamp.
fn parse_words(body: &str) -> Vec<LyricWord> {
    let stamps: Vec<_> = WORD_STAMP
        .captures_iter(body)
        .filter_map(|stamp| Some((milliseconds(&stamp), stamp.get(0)?.range())))
        .collect();
    let mut words = Vec::new();
    for (index, (start_ms, range)) in stamps.iter().enumerate() {
        let next = stamps.get(index + 1);
        let text = &body[range.end..next.map_or(body.len(), |(_, range)| range.start)];
        if !text.is_empty() {
            let end_ms = next.map_or(start_ms + LAST_WORD_MS, |(start, _)| *start);
            words.push(LyricWord {
                start_ms: *start_ms,
                end_ms: end_ms.max(start_ms + SHORTEST_WORD_MS),
                text: text.to_owned(),
            });
        }
    }
    words
}

/// Sorts timed lines and says when each ends. A line without text only ends the one before it;
/// what follows is a silence the view fills by itself.
pub fn with_ends(mut lines: Vec<LyricLine>) -> Vec<LyricLine> {
    lines.sort_by_key(|line| line.start_ms);
    let following: Vec<Option<(u64, bool)>> = (1..=lines.len())
        .map(|next| {
            let next = lines.get(next)?;
            Some((next.start_ms, next.text.is_empty()))
        })
        .collect();
    for (line, next) in lines.iter_mut().zip(following) {
        let start = line.start_ms;
        line.end_ms = match (line.words.last(), next) {
            (Some(word), _) => word.end_ms,
            (None, None) => start + LAST_LINE_MS,
            (None, Some((next, silence))) if silence || next - start <= LONGEST_LINE_MS => next,
            _ => start + SUNG_MS,
        };
    }
    lines.retain(|line| !line.text.is_empty());
    lines
}

/// The timed lines of an LRC text, empty when it has no stamps.
pub fn parse(source: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    let mut offset_ms = 0;
    for row in source.lines().map(str::trim) {
        if let Some(meta) = META.captures(row) {
            if meta[1].eq_ignore_ascii_case("offset") {
                offset_ms = meta[2].trim().parse::<i64>().unwrap_or(0);
            }
            continue;
        }
        let stamps: Vec<u64> = LINE_STAMP
            .captures_iter(row)
            .map(|stamp| milliseconds(&stamp))
            .collect();
        if stamps.is_empty() {
            continue;
        }
        let body = TAG.replace_all(row, "");
        let words = parse_words(&body);
        let text = WORD_STAMP.replace_all(&body, "").trim().to_owned();
        for (index, start_ms) in stamps.into_iter().enumerate() {
            lines.push(LyricLine {
                start_ms,
                end_ms: 0,
                text: text.clone(),
                // the words are timed for the first of repeated stamps
                words: if index == 0 {
                    words.clone()
                } else {
                    Vec::new()
                },
            });
        }
    }
    // a positive offset shows the text earlier
    let shift = |ms: &mut u64| *ms = ms.saturating_add_signed(offset_ms.saturating_neg());
    for line in &mut lines {
        shift(&mut line.start_ms);
        for word in &mut line.words {
            shift(&mut word.start_ms);
            shift(&mut word.end_ms);
        }
    }
    with_ends(lines)
}

/// The lines of a text without stamps.
pub fn parse_plain(source: &str) -> Vec<LyricLine> {
    source
        .trim()
        .lines()
        .map(|row| LyricLine {
            text: row.trim().to_owned(),
            ..LyricLine::default()
        })
        .collect()
}

/// Timed lyrics when the text has stamps, plain ones otherwise, `None` for an empty text.
pub fn read(source: &str) -> Option<Lyrics> {
    let timed = parse(source);
    let synced = !timed.is_empty();
    let lines = if synced {
        timed
    } else {
        let body: Vec<_> = source
            .lines()
            .filter(|row| !META.is_match(row.trim()))
            .map(|row| TAG.replace_all(row, ""))
            .collect();
        parse_plain(&body.join("\n"))
    };
    lines
        .iter()
        .any(|line| !line.text.is_empty())
        .then_some(Lyrics {
            lines,
            synced,
            source: None,
        })
}

/// The text of a file somebody picked: UTF-8, UTF-16 with its mark, or Windows Cyrillic.
pub fn decode(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| unit([b[0], b[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|byte| windows_1251(*byte)).collect(),
        },
    }
}

fn windows_1251(byte: u8) -> char {
    match byte {
        0..=0x7F => char::from(byte),
        0xC0..=0xFF => char::from_u32(0x0410 + u32::from(byte - 0xC0)).unwrap_or('\u{FFFD}'),
        0xA8 => 'Ё',
        0xB8 => 'ё',
        0xAA => 'Є',
        0xBA => 'є',
        0xAF => 'Ї',
        0xBF => 'ї',
        0xB2 => 'І',
        0xB3 => 'і',
        0xA5 => 'Ґ',
        0xB4 => 'ґ',
        0xAB => '«',
        0xBB => '»',
        0x96 => '–',
        0x97 => '—',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x85 => '…',
        0xB9 => '№',
        0xA0 => ' ',
        _ => '\u{FFFD}',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(lines: &[LyricLine]) -> Vec<(u64, u64, &str)> {
        lines
            .iter()
            .map(|line| (line.start_ms, line.end_ms, line.text.as_str()))
            .collect()
    }

    #[test]
    fn repeated_stamps_are_sorted_and_tags_left_out() {
        let lines = parse("[ar:Someone]\n[00:12.00][00:20.5]refrain\r\n[00:01.50]first\nplain");
        assert_eq!(
            starts(&lines),
            [
                (1_500, 12_000, "first"),
                (12_000, 20_500, "refrain"),
                (20_500, 24_500, "refrain")
            ]
        );
    }

    #[test]
    fn a_silence_ends_the_line_before_it() {
        let lines = parse("[00:01.00]one\n[00:04.00]\n[00:10.00]two\n[00:40.00]three");
        assert_eq!(
            starts(&lines),
            [
                (1_000, 4_000, "one"),
                (10_000, 16_500, "two"),
                (40_000, 44_000, "three")
            ]
        );
    }

    #[test]
    fn a_positive_offset_shows_lines_earlier() {
        assert_eq!(parse("[offset:+500]\n[00:02.00]a")[0].start_ms, 1_500);
        assert_eq!(parse("[offset:-500]\n[00:02.00]a")[0].start_ms, 2_500);
    }

    #[test]
    fn word_stamps_become_words() {
        let lines = parse("[00:12.00]<00:12.00>Never <00:12.40>gonna <00:12.90>");
        assert_eq!(lines[0].text, "Never gonna");
        let words: Vec<_> = lines[0]
            .words
            .iter()
            .map(|word| (word.start_ms, word.end_ms, word.text.as_str()))
            .collect();
        assert_eq!(
            words,
            [(12_000, 12_400, "Never "), (12_400, 12_900, "gonna ")]
        );
        assert_eq!(lines[0].end_ms, 12_900);
    }

    #[test]
    fn a_file_is_timed_plain_or_empty() {
        assert!(read("[00:01.00]one").is_some_and(|lyrics| lyrics.synced));
        let plain = read("[ti:Song]\none\n\ntwo\n").expect("a text");
        assert!(!plain.synced);
        assert_eq!(plain.lines.len(), 3);
        assert_eq!(read("[ti:Song]\n\n"), None);
    }

    #[test]
    fn files_are_read_in_their_encoding() {
        assert_eq!(decode(b"\xEF\xBB\xBFabc"), "abc");
        assert_eq!(decode(&[0xFF, 0xFE, 0x3F, 0x04]), "п");
        assert_eq!(decode(&[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]), "Привет");
        assert_eq!(decode("Привет".as_bytes()), "Привет");
    }
}
