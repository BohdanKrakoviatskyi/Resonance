//! Port of `canvas/{buildLines,tokens,timing,exitClock,easing,instrumentalTiming}.ts`: lines, words
//! and the highlight math, free of any drawing.

use crate::{models::Lyrics, util::ease::cubic_bezier};

const LINE_SYNCED_DELAY_MS: i64 = 50;
const RICHSYNC_SHIFT_MS: i64 = 150;
const LINE_SYNC_SHIFT_MS: i64 = 115;
/// A silence this long before a line gets the note of an interlude.
const INTERLUDE_MIN_MS: i64 = 5_000;

const SWIPE_LEAD_RATIO: f32 = 0.1;
const SWIPE_DURATION_RATIO: f32 = 1.6;
const SWIPE_START_FROM: f32 = -0.2;
/// The sweep position of a fully lit word.
pub const SWIPE_DONE: f32 = 1.4;
/// Width of the soft edge of the sweep, as a fraction of the word.
pub const SWIPE_WIDTH: f32 = 0.1;
const FADE_IN_MS: f32 = 330.;
const SETUP_EARLY_MS: i64 = 2_000;
const FADE_OUT_MS: f32 = 500.;
const LINE_END_PAD_MS: i64 = 50;
const FILL_FADE_MS: f32 = 150.;

/// A word, or the whitespace between two words.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub text: String,
    pub start_ms: i64,
    pub duration_ms: i64,
    pub space: bool,
}

/// One row of the view before wrapping.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start_ms: i64,
    pub end_ms: i64,
    /// `i64::MAX` for the last line.
    pub next_start_ms: i64,
    pub instrumental: bool,
    pub tokens: Vec<Token>,
}

impl Line {
    /// When the highlight starts to fade out.
    pub fn exit_ms(&self) -> i64 {
        self.next_start_ms.max(self.end_ms + LINE_END_PAD_MS)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub lines: Vec<Line>,
    /// Added to the media time, so words light up slightly early.
    pub shift_ms: i64,
    /// `false`: plain text, nothing follows the position.
    pub timed: bool,
}

fn chunks(text: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut space = None;
    for (index, ch) in text.char_indices() {
        let is_space = ch.is_whitespace();
        match space {
            Some(previous) if previous != is_space => {
                out.push((&text[start..index], previous));
                start = index;
            }
            _ => {}
        }
        space = Some(is_space);
    }
    if let Some(space) = space {
        out.push((&text[start..], space));
    }
    out
}

/// Splits one timed part into words, sharing its duration by letters (`splitPart`).
fn split_part(text: &str, start_ms: i64, duration_ms: i64, out: &mut Vec<Token>) {
    let parts = chunks(text);
    let letters: usize = parts
        .iter()
        .filter(|(_, space)| !space)
        .map(|(chunk, _)| chunk.chars().count())
        .sum();
    let mut cursor = 0;
    for (chunk, space) in parts {
        if space {
            out.push(Token {
                text: chunk.to_owned(),
                start_ms: 0,
                duration_ms: 0,
                space: true,
            });
            continue;
        }
        let at = |offset: usize| {
            start_ms + (duration_ms as f64 * offset as f64 / letters.max(1) as f64).round() as i64
        };
        let from = at(cursor);
        cursor += chunk.chars().count();
        out.push(Token {
            text: chunk.to_owned(),
            start_ms: from,
            duration_ms: at(cursor) - from,
            space: false,
        });
    }
}

/// Words of a line that is only timed as a whole: each fades in 50ms after the previous.
fn line_synced_tokens(text: &str, start_ms: i64) -> Vec<Token> {
    let mut word = 0;
    let mut out = Vec::new();
    for (chunk, space) in chunks(text) {
        out.push(Token {
            text: chunk.to_owned(),
            start_ms: start_ms + word * LINE_SYNCED_DELAY_MS,
            duration_ms: 0,
            space,
        });
        if !space {
            word += 1;
        }
    }
    out
}

/// Whether a line stands for music without words.
pub fn is_instrumental_text(text: &str) -> bool {
    let text = text.trim();
    text.eq_ignore_ascii_case("[instrumental]")
        || text.chars().all(|c| matches!(c, '♪' | '♫' | ' '))
}

fn interlude(start_ms: i64, end_ms: i64) -> Line {
    Line {
        start_ms,
        end_ms,
        next_start_ms: end_ms,
        instrumental: true,
        tokens: Vec::new(),
    }
}

/// Builds the lines of a text, shifted by the user's `offset_ms`.
pub fn build(lyrics: &Lyrics, offset_ms: i64) -> Model {
    let timed = lyrics.synced
        && lyrics
            .lines
            .iter()
            .any(|line| line.start_ms != 0 || line.end_ms != 0);
    let offset = if timed { offset_ms } else { 0 };
    let shift = |ms: u64| (ms as i64 + offset).max(0);
    let mut lines: Vec<Line> = Vec::with_capacity(lyrics.lines.len());
    for line in &lyrics.lines {
        if !timed {
            let mut tokens = Vec::new();
            split_part(line.text.trim(), 0, 0, &mut tokens);
            lines.push(Line {
                start_ms: 0,
                end_ms: 0,
                next_start_ms: i64::MAX,
                instrumental: false,
                tokens,
            });
            continue;
        }
        let start_ms = shift(line.start_ms);
        let end_ms = shift(line.end_ms).max(start_ms);
        let previous_end = lines.last().map_or(0, |line| line.end_ms);
        let after_note = lines.last().is_some_and(|line| line.instrumental);
        let instrumental = line.words.is_empty() && is_instrumental_text(&line.text);
        if !instrumental && !after_note && start_ms - previous_end >= INTERLUDE_MIN_MS {
            lines.push(interlude(previous_end, start_ms));
        }
        let tokens = if instrumental {
            Vec::new()
        } else if line.words.is_empty() {
            line_synced_tokens(line.text.trim(), start_ms)
        } else {
            let mut tokens = Vec::new();
            for word in &line.words {
                let from = shift(word.start_ms);
                let length = shift(word.end_ms) - from;
                split_part(&word.text, from, length.max(0), &mut tokens);
            }
            tokens
        };
        lines.push(Line {
            start_ms,
            end_ms,
            next_start_ms: i64::MAX,
            instrumental,
            tokens,
        });
    }
    for index in 1..lines.len() {
        if timed {
            lines[index - 1].next_start_ms = lines[index].start_ms;
        }
    }
    let by_word = lyrics.lines.iter().any(|line| !line.words.is_empty());
    Model {
        lines,
        shift_ms: if by_word {
            RICHSYNC_SHIFT_MS
        } else {
            LINE_SYNC_SHIFT_MS
        },
        timed,
    }
}

/// CSS `ease`.
pub fn css_ease(t: f32) -> f32 {
    cubic_bezier(0.25, 0.1, 0.25, 1.)(t.clamp(0., 1.))
}

/// How far a word is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Highlight {
    pub opacity: f32,
    /// Lit up to this fraction of the word.
    pub solid: f32,
    /// Fades to unlit at this fraction.
    pub clear: f32,
}

fn full(opacity: f32) -> Highlight {
    Highlight {
        opacity,
        solid: SWIPE_DONE,
        clear: SWIPE_DONE,
    }
}

/// Opacity of a highlight that is leaving, 1 before the line is over.
pub fn exit_fade(line: &Line, time_ms: i64) -> f32 {
    let elapsed = time_ms.saturating_sub(line.exit_ms());
    if elapsed < 0 {
        return 1.;
    }
    1. - css_ease(elapsed as f32 / FADE_OUT_MS)
}

/// The highlight of `token` at `time_ms`, or `None` while it is unlit (`tokenHighlight`).
pub fn token_highlight(token: &Token, line: &Line, time_ms: i64) -> Option<Highlight> {
    let exit = line.exit_ms();
    if time_ms < token.start_ms || token.start_ms > exit {
        return None;
    }
    let elapsed = (time_ms - token.start_ms) as f32;
    if time_ms >= exit {
        let opacity = exit_fade(line, time_ms);
        return (opacity > 0.).then(|| full(opacity));
    }
    if token.duration_ms <= 0 {
        return Some(full(css_ease(elapsed / FADE_IN_MS)));
    }
    let duration = token.duration_ms as f32;
    let sweep = duration * SWIPE_DURATION_RATIO;
    let swiped = (elapsed + duration * SWIPE_LEAD_RATIO).min(sweep);
    let solid = SWIPE_START_FROM + (SWIPE_DONE - SWIPE_START_FROM) * swiped / sweep;
    Some(Highlight {
        opacity: 1.,
        solid,
        clear: solid + SWIPE_WIDTH,
    })
}

/// Whether the line changes from one frame to the next at `time_ms`.
pub fn is_animating(line: &Line, time_ms: i64) -> bool {
    let exit = line.exit_ms();
    if time_ms >= exit {
        return time_ms - exit < FADE_OUT_MS as i64 + 50;
    }
    if time_ms + SETUP_EARLY_MS < line.start_ms {
        return false;
    }
    if line.instrumental {
        return true;
    }
    line.tokens.iter().any(|token| {
        let settle = if token.duration_ms <= 0 {
            FADE_IN_MS
        } else {
            token.duration_ms as f32 * SWIPE_DURATION_RATIO
        };
        !token.space
            && time_ms >= token.start_ms - 50
            && time_ms <= token.start_ms + settle as i64 + 50
    })
}

/// The filling of an interlude note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub opacity: f32,
    /// Share of the note below which it is filled: 0.78 empty, -0.04 full.
    pub level: f32,
    /// Height of the wave on the surface, 1.2 down to flat.
    pub wave: f32,
    pub phase_ms: i64,
}

/// `instrumentalState`: `None` while the note is not being filled.
pub fn note_state(line: &Line, time_ms: i64) -> Option<Note> {
    if time_ms >= line.exit_ms() {
        let opacity = exit_fade(line, time_ms);
        return (opacity > 0.).then_some(Note {
            opacity,
            level: 0.,
            wave: 1.2,
            phase_ms: 0,
        });
    }
    if time_ms + SETUP_EARLY_MS < line.start_ms {
        return None;
    }
    let elapsed = time_ms - line.start_ms;
    let duration = (line.end_ms - line.start_ms).max(1);
    let progress = (elapsed as f32 / duration as f32).clamp(0., 1.);
    let flatten = cubic_bezier(0.42, 0., 1., 1.)(progress);
    Some(Note {
        opacity: if elapsed < 0 {
            1.
        } else {
            css_ease(elapsed as f32 / FILL_FADE_MS)
        },
        level: 0.78 + (-0.04 - 0.78) * progress,
        wave: 1.2 + (0.0001 - 1.2) * flatten,
        phase_ms: elapsed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LyricLine, LyricWord};

    fn line(start_ms: u64, end_ms: u64, text: &str) -> LyricLine {
        LyricLine {
            start_ms,
            end_ms,
            text: text.into(),
            words: Vec::new(),
        }
    }

    fn lyrics(synced: bool, lines: Vec<LyricLine>) -> Lyrics {
        Lyrics {
            lines,
            synced,
            source: None,
        }
    }

    #[test]
    fn line_timed_words_fade_in_one_after_another() {
        let model = build(
            &lyrics(true, vec![line(1_000, 3_000, "paper boats drift")]),
            200,
        );
        assert!(model.timed);
        assert_eq!(model.shift_ms, LINE_SYNC_SHIFT_MS);
        let words: Vec<i64> = model.lines[0]
            .tokens
            .iter()
            .filter(|token| !token.space)
            .map(|token| token.start_ms)
            .collect();
        assert_eq!(words, [1_200, 1_250, 1_300]);
    }

    #[test]
    fn long_silences_get_an_interlude() {
        let model = build(
            &lyrics(
                true,
                vec![
                    line(9_000, 10_000, "green kettle"),
                    line(10_500, 12_000, "slow river"),
                    line(20_000, 21_000, "open window"),
                ],
            ),
            0,
        );
        let kinds: Vec<bool> = model.lines.iter().map(|line| line.instrumental).collect();
        assert_eq!(kinds, [true, false, false, true, false]);
        assert_eq!(model.lines[0].end_ms, 9_000);
        assert_eq!(model.lines[3].start_ms, 12_000);
        assert_eq!(model.lines[3].next_start_ms, 20_000);
    }

    #[test]
    fn plain_text_is_untimed() {
        let model = build(
            &lyrics(false, vec![line(0, 0, "one lamp"), line(0, 0, "")]),
            500,
        );
        assert!(!model.timed);
        assert_eq!(model.lines.len(), 2);
        assert!(model.lines[1].tokens.is_empty() && !model.lines[1].instrumental);
    }

    #[test]
    fn a_timed_word_sweeps_and_then_leaves() {
        let mut source = line(0, 2_000, "lantern");
        source.words = vec![LyricWord {
            start_ms: 0,
            end_ms: 1_000,
            text: "lantern".into(),
        }];
        let model = build(&lyrics(true, vec![source]), 0);
        assert_eq!(model.shift_ms, RICHSYNC_SHIFT_MS);
        let mut row = model.lines[0].clone();
        row.next_start_ms = 2_000;
        let token = &row.tokens[0];
        let early = token_highlight(token, &row, 100).unwrap();
        let later = token_highlight(token, &row, 900).unwrap();
        assert!(early.solid < later.solid && early.clear > early.solid);
        assert_eq!(token_highlight(token, &row, 1_900).unwrap().solid, 1.4);
        assert!(token_highlight(token, &row, 2_300).unwrap().opacity < 1.);
        assert_eq!(token_highlight(token, &row, 3_000), None);
    }

    #[test]
    fn the_note_fills_over_the_silence() {
        let row = interlude(0, 8_000);
        let start = note_state(&row, 0).unwrap();
        let end = note_state(&row, 7_999).unwrap();
        assert!(start.level > end.level && start.wave > end.wave);
        assert!(note_state(&row, 9_000).is_none());
    }
}
