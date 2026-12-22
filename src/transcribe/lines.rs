//! Recognized tokens into lines of timed words.

use crate::models::{LyricLine, LyricWord};

const LONGEST_WORD_MS: i64 = 2_000;
/// A first word held longer than this has an instrumental part glued onto it.
const STRETCHED_MS: i64 = 2_500;
const FIRST_WORD_MS: i64 = 600;
const PAUSE_MS: i64 = 1_800;
const WORDS_PER_LINE: usize = 9;
/// So few words before the end of a phrase stay on its line.
const LEFTOVER_WORDS: usize = 2;

/// All times are in hundredths of a second.
pub struct Token {
    pub text: String,
    pub start: i64,
    pub end: i64,
    /// The start by alignment, far closer to the voice; negative when unknown.
    pub aligned: i64,
}

pub struct Segment {
    pub start: i64,
    pub end: i64,
    /// How likely nobody speaks, 0..1.
    pub silence: f32,
    pub tokens: Vec<Token>,
}

/// "[Music]", "♪" and the credits subtitle files end with.
fn is_noise(text: &str) -> bool {
    const MARKS: [&str; 8] = [
        "music",
        "music playing",
        "музыка",
        "instrumental",
        "applause",
        "silence",
        "blank_audio",
        "no speech",
    ];
    let text = text
        .trim_matches(|c| "♪♫[]()*-.… ".contains(c))
        .to_lowercase();
    text.is_empty()
        || MARKS.contains(&text.as_str())
        || text.starts_with("субтитры")
        || text.contains("subtitles by")
}

fn ends_sentence(word: &str) -> bool {
    word.trim_end().ends_with(['.', '!', '?', '…'])
}

struct Word {
    start: i64,
    text: String,
}

/// A leading space starts a new word; words keep the space after them.
fn words(segment: &Segment) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for token in &segment.tokens {
        let text = token.text.as_str();
        if text.is_empty() || text.starts_with("[_") || text.starts_with("<|") {
            continue;
        }
        match words.last_mut() {
            Some(word) if !text.starts_with(' ') => word.text.push_str(text),
            previous => {
                if let Some(word) = previous {
                    word.text.push(' ');
                }
                let start = if token.aligned >= 0 {
                    token.aligned
                } else {
                    token.start
                };
                words.push(Word {
                    start: start.max(segment.start) * 10,
                    text: text.trim_start().to_owned(),
                });
            }
        }
    }
    words
}

fn line(words: Vec<LyricWord>) -> Option<LyricLine> {
    let (start_ms, end_ms) = (words.first()?.start_ms, words.last()?.end_ms);
    let text: String = words.iter().map(|word| word.text.as_str()).collect();
    Some(LyricLine {
        start_ms,
        end_ms,
        text: text.trim().to_owned(),
        words,
    })
}

pub fn build(segments: &[Segment]) -> Vec<LyricLine> {
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut heard: Vec<String> = Vec::new();
    for segment in segments.iter().filter(|segment| segment.silence <= 0.6) {
        let mut words = words(segment);
        let text: String = words.iter().map(|word| word.text.as_str()).collect();
        let text = text.trim().to_owned();
        if is_noise(&text) {
            continue;
        }
        // in silence a phrase is repeated over and over; a third time in a row is not sung
        if let [.., a, b] = heard.as_slice()
            && *a == text
            && *b == text
        {
            continue;
        }
        heard.push(text);
        if let [first, second, ..] = words.as_mut_slice()
            && second.start - first.start > STRETCHED_MS
        {
            first.start = second.start - FIRST_WORD_MS;
        }
        let starts: Vec<i64> = words.iter().map(|word| word.start).collect();
        let ends: Vec<bool> = words.iter().map(|word| ends_sentence(&word.text)).collect();
        let mut row: Vec<LyricWord> = Vec::new();
        for (index, word) in words.into_iter().enumerate() {
            let next = starts.get(index + 1).copied();
            let until = next.unwrap_or(segment.end * 10);
            let length = (until - word.start).clamp(1, LONGEST_WORD_MS);
            let left = &ends[index + 1..];
            let left = left
                .iter()
                .position(|end| *end)
                .map_or(left.len(), |at| at + 1);
            let full = row.len() + 1 >= WORDS_PER_LINE && left > LEFTOVER_WORDS;
            let pause = next.is_some_and(|next| next - word.start > PAUSE_MS);
            row.push(LyricWord {
                start_ms: word.start.max(0) as u64,
                end_ms: (word.start + length).max(0) as u64,
                text: word.text,
            });
            if ends[index] || full || (pause && row.len() >= 2) {
                lines.extend(line(std::mem::take(&mut row)));
            }
        }
        lines.extend(line(row));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(text: &str, start: i64, end: i64) -> Token {
        Token {
            text: text.into(),
            start,
            end,
            aligned: -1,
        }
    }

    fn segment(start: i64, end: i64, tokens: Vec<Token>) -> Segment {
        Segment {
            start,
            end,
            silence: 0.1,
            tokens,
        }
    }

    #[test]
    fn tokens_are_joined_into_words() {
        let lines = build(&[segment(
            100,
            300,
            vec![
                token("[_BEG_]", 100, 100),
                token(" Hel", 100, 120),
                token("lo", 120, 150),
                token(" world", 160, 220),
                token("<|endoftext|>", 300, 300),
            ],
        )]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Hello world");
        let words: Vec<_> = lines[0]
            .words
            .iter()
            .map(|word| (word.text.as_str(), word.start_ms, word.end_ms))
            .collect();
        assert_eq!(words, [("Hello ", 1000, 1600), ("world", 1600, 3000)]);
    }

    #[test]
    fn a_first_word_stretched_over_an_intro_is_moved() {
        let mut first = token(" We're", 0, 10);
        first.aligned = 100;
        let mut second = token(" no", 10, 20);
        second.aligned = 1890;
        let lines = build(&[segment(0, 2000, vec![first, second])]);
        assert_eq!(lines[0].start_ms, 18_300);
    }

    #[test]
    fn long_segments_are_split_at_sentences() {
        let tokens = [" One", " more", " time.", " We're", " gonna", " go"];
        let tokens = tokens
            .iter()
            .zip(0..)
            .map(|(text, at)| token(text, at * 10, at * 10 + 10));
        let lines = build(&[segment(0, 70, tokens.collect())]);
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["One more time.", "We're gonna go"]);
        assert_eq!(lines[1].start_ms, 300);
    }

    #[test]
    fn a_long_phrase_leaves_no_stray_words() {
        let count = |words: i64| -> Vec<usize> {
            let tokens = (0..words).map(|at| token(" la", at * 10, at * 10 + 10));
            let lines = build(&[segment(0, words * 10, tokens.collect())]);
            lines.iter().map(|line| line.words.len()).collect()
        };
        assert_eq!(count(9), [9]);
        assert_eq!(count(11), [11]);
        assert_eq!(count(12), [9, 3]);
    }

    #[test]
    fn music_silence_and_loops_are_left_out() {
        let said = |at: i64, text: &str, silence: f32| Segment {
            silence,
            ..segment(at, at + 100, vec![token(&format!(" {text}"), at, at + 50)])
        };
        let lines = build(&[
            said(0, "[Music]", 0.1),
            said(100, "♪", 0.1),
            said(200, "real line", 0.9),
            said(300, "again", 0.1),
            said(400, "again", 0.1),
            said(500, "again", 0.1),
            said(600, "end", 0.1),
        ]);
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["again", "again", "end"]);
    }
}
