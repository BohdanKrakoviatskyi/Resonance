//! Port of `overlayLyrics.ts`: the line being sung.

use crate::models::LyricLine;

/// The last line that has started at `position_ms`; `None` before the first.
pub fn cursor(lines: &[LyricLine], position_ms: i64, offset_ms: i64) -> Option<usize> {
    lines
        .partition_point(|line| (line.start_ms as i64 + offset_ms).max(0) <= position_ms)
        .checked_sub(1)
}

/// What the tray writes for a line; empty for an instrumental break.
pub fn text(line: &LyricLine) -> &str {
    let text = line.text.trim();
    if text.chars().all(|c| matches!(c, '♪' | '♫' | ' ')) {
        ""
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: u64, text: &str) -> LyricLine {
        LyricLine {
            start_ms,
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn follows_the_position_and_the_offset() {
        let lines = [line(1000, "a"), line(3000, "♪")];
        assert_eq!(cursor(&lines, 999, 0), None);
        assert_eq!(cursor(&lines, 1000, 0), Some(0));
        assert_eq!(cursor(&lines, 9000, 0), Some(1));
        assert_eq!(cursor(&lines, 1000, 500), None);
        assert_eq!(text(&lines[1]), "");
    }
}
