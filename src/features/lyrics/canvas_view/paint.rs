//! Port of `canvas/{layoutLines,drawLine,drawWord,drawInstrumental}.ts`: words measured and
//! wrapped once per width, then painted each frame with their highlight.
//! GPUI has no text gradient or glow: the soft edge of the sweep is three clipped steps.

use std::sync::LazyLock;

use gpui::{
    App, Bounds, ContentMask, FontWeight, Hsla, Pixels, Point, SharedString, ShapedLine,
    TextAlign, TextRun, TransformationMatrix, Window, font, point, px, size,
};
use parking_lot::Mutex;

use super::super::{
    model::{self, Highlight, Model, Note},
    scroll::{Motion, Run, Span, wrap},
};
use crate::{
    theme::{self, white},
    util::blur::Lru,
};

const SIZE: f32 = 32.;
const LINE_HEIGHT: f32 = 44.8;
const PADDING_Y: f32 = 20.;
const SIDE: f32 = 24. + 8.;
const TOP_INSET: f32 = 32.;
const INACTIVE_ALPHA: f32 = 0.3;
const NOTE_PATH: &str = "M10 21q-1.65 0-2.825-1.175T6 17t1.175-2.825T10 13q.575 0 1.063.138t.937.412V4q0-.425.288-.712T13 3h4q.425 0 .713.288T18 4v2q0 .425-.288.713T17 7h-3v10q0 1.65-1.175 2.825T10 21";
const OSCILLATION_MS: i64 = 1_250;

/// A word, or a part of a word too long for a row.
struct Piece {
    token: usize,
    text: SharedString,
    /// From the left edge of the column.
    x: f32,
    row: usize,
    width: f32,
    /// Where the piece starts inside its token.
    offset: f32,
    token_width: f32,
}

struct LaidLine {
    pieces: Vec<Piece>,
    rtl: bool,
}

#[derive(Default)]
pub(super) struct Laid {
    lines: Vec<LaidLine>,
    pub spans: Vec<Span>,
}

fn text_run(len: usize, color: Hsla) -> TextRun {
    let mut face = font(theme::font::DISPLAY);
    face.weight = FontWeight::SEMIBOLD;
    TextRun {
        len,
        font: face,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn measure(text: &str, window: &mut Window) -> f32 {
    let run = text_run(text.len(), white(1.));
    f32::from(
        window
            .text_system()
            .shape_line(text.to_owned().into(), px(SIZE), &[run], None)
            .width(),
    )
}

fn is_rtl(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(
        |c| matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF),
    )
}

pub(super) fn lay_out(model: &Model, width: f32, window: &mut Window) -> Laid {
    let column = (width - SIDE * 2.).max(1.);
    let space = measure(" ", window);
    let mut laid = Laid::default();
    let mut top = TOP_INSET;
    for line in &model.lines {
        // (token, text, width, offset, token width, whether a row may break before it)
        let mut parts: Vec<(usize, String, f32, f32, f32, bool)> = Vec::new();
        for (index, token) in line.tokens.iter().enumerate() {
            if token.space {
                parts.push((index, String::new(), space, 0., space, true));
                continue;
            }
            let width = measure(&token.text, window);
            if width <= column {
                parts.push((index, token.text.clone(), width, 0., width, false));
                continue;
            }
            let mut offset = 0.;
            for ch in token.text.chars() {
                let text = ch.to_string();
                let advance = measure(&text, window);
                parts.push((index, text, advance, offset, width, false));
                offset += advance;
            }
        }
        // syllables of one word stay together
        let mut runs: Vec<Run> = Vec::new();
        let mut members: Vec<Vec<usize>> = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let split = part.4 > column;
            match (runs.last_mut(), members.last_mut()) {
                (Some(run), Some(group))
                    if !part.5 && !run.space && !split && parts[index - 1].4 <= column =>
                {
                    run.width += part.2;
                    group.push(index);
                }
                _ => {
                    runs.push(Run {
                        width: part.2,
                        space: part.5,
                    });
                    members.push(vec![index]);
                }
            }
        }
        let placed = wrap(&runs, column);
        let rows = placed.last().map_or(0, |(row, _)| row + 1);
        let mut extents = vec![0f32; rows];
        for (run, &(row, x)) in runs.iter().zip(&placed) {
            if !run.space {
                extents[row] = extents[row].max(x + run.width);
            }
        }
        let rtl = line.tokens.iter().any(|t| !t.space && is_rtl(&t.text));
        let mut pieces = Vec::new();
        for (group, &(row, start)) in members.iter().zip(&placed) {
            let mut x = start;
            for &index in group {
                let (token, text, width, offset, token_width, is_space) = &parts[index];
                if !is_space {
                    pieces.push(Piece {
                        token: *token,
                        text: text.clone().into(),
                        x: SIDE + if rtl { column - x - width } else { x },
                        row,
                        width: *width,
                        offset: *offset,
                        token_width: *token_width,
                    });
                }
                x += width;
            }
        }
        let height = if line.instrumental {
            PADDING_Y * 2. + SIZE
        } else {
            PADDING_Y * 2. + rows as f32 * LINE_HEIGHT
        };
        laid.spans.push(Span { top, height });
        laid.lines.push(LaidLine { pieces, rtl });
        top += height;
    }
    laid
}

/// One thing to paint, placed relative to the view.
pub(super) enum Draw {
    Word {
        text: SharedString,
        x: f32,
        y: f32,
        width: f32,
        alpha: f32,
        /// Highlight, its left edge and width, and the direction.
        lit: Option<(Highlight, f32, f32, bool)>,
    },
    Note {
        y: f32,
        alpha: f32,
        fill: Option<Note>,
        fog: f32,
    },
}

/// Alpha left at `y` under the edge fades.
fn fog_at(y: f32, height: f32, (top, bottom): (f32, f32)) -> f32 {
    let mut alpha = 1.;
    if top > 0.5 {
        alpha *= (y / top).clamp(0., 1.);
    }
    if bottom > 0.5 {
        alpha *= ((height - y) / bottom).clamp(0., 1.);
    }
    alpha
}

/// What is visible, and whether any of it changes with time.
pub(super) fn draws(
    model: &Model,
    laid: &Laid,
    motion: &Motion,
    (_, height): (f32, f32),
    fog: (f32, f32),
    time: i64,
    now: f32,
) -> (Vec<Draw>, bool) {
    let mut out = Vec::new();
    let mut animating = false;
    for (index, ((line, text), span)) in model
        .lines
        .iter()
        .zip(&laid.lines)
        .zip(&laid.spans)
        .enumerate()
    {
        let top = span.top - motion.position + motion.offset_for(index, now);
        if top + span.height < 0. || top > height {
            continue;
        }
        animating |= model.timed && model::is_animating(line, time);
        if line.instrumental {
            let y = top + PADDING_Y;
            out.push(Draw::Note {
                y,
                alpha: INACTIVE_ALPHA,
                fill: model::note_state(line, time),
                fog: fog_at(y + SIZE / 2., height, fog),
            });
            continue;
        }
        for piece in &text.pieces {
            let y = top + PADDING_Y + piece.row as f32 * LINE_HEIGHT;
            let alpha = fog_at(y + LINE_HEIGHT / 2., height, fog);
            if alpha <= 0. {
                continue;
            }
            let lit = model
                .timed
                .then(|| model::token_highlight(&line.tokens[piece.token], line, time))
                .flatten()
                .map(|mut highlight| {
                    highlight.opacity *= alpha;
                    let left = if text.rtl {
                        piece.x - (piece.token_width - piece.offset - piece.width)
                    } else {
                        piece.x - piece.offset
                    };
                    (highlight, left, piece.token_width, text.rtl)
                });
            out.push(Draw::Word {
                text: piece.text.clone(),
                x: piece.x,
                y,
                width: piece.width,
                alpha: INACTIVE_ALPHA * alpha,
                lit,
            });
        }
    }
    (out, animating)
}

fn paint_text(
    text: &SharedString,
    at: Point<Pixels>,
    alpha: f32,
    window: &mut Window,
    cx: &mut App,
) {
    // fog changes alpha gradually; a hundred steps are indistinguishable and keep the cache warm
    let alpha = (alpha * 100.).round() / 100.;
    static SHAPED: LazyLock<Mutex<Lru<(SharedString, u32), ShapedLine>>> =
        LazyLock::new(|| Mutex::new(Lru::new(512)));
    let key = (text.clone(), alpha.to_bits());
    let cached = SHAPED.lock().get(&key);
    let line = match cached {
        Some(line) => line,
        None => {
            let run = text_run(text.len(), white(alpha));
            let line = window
                .text_system()
                .shape_line(text.clone(), px(SIZE), &[run], None);
            SHAPED.lock().insert(key, line.clone());
            line
        }
    };
    if let Err(error) = line.paint(at, px(LINE_HEIGHT), TextAlign::Left, None, window, cx) {
        log::debug!("lyrics word not painted: {error}");
    }
}

fn clip(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

fn paint_note(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &mut App) {
    static NOTE_SVG: LazyLock<String> = LazyLock::new(|| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#000" d="{NOTE_PATH}"/></svg>"##
        )
    });
    if let Err(error) = window.paint_svg(
        bounds,
        "resonance-inline/interlude-note".into(),
        Some(NOTE_SVG.as_bytes()),
        TransformationMatrix::unit(),
        color,
        cx,
    ) {
        log::debug!("interlude note not painted: {error}");
    }
}

impl Draw {
    pub(super) fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let (ox, oy) = (f32::from(origin.x), f32::from(origin.y));
        match self {
            Self::Word {
                text,
                x,
                y,
                width,
                alpha,
                lit,
            } => {
                let at = point(px(ox + x), px(oy + y));
                paint_text(text, at, *alpha, window, cx);
                let Some((highlight, left, token_width, rtl)) = lit else {
                    return;
                };
                let solid = highlight.solid;
                let step = (highlight.clear - solid) / 3.;
                let steps = [
                    (-1., solid, 1.),
                    (solid, solid + step, 0.75),
                    (solid + step, solid + step * 2., 0.5),
                    (solid + step * 2., highlight.clear, 0.25),
                ];
                for (from, to, share) in steps {
                    let (mut a, mut b) = (from * token_width, to * token_width);
                    if *rtl {
                        (a, b) = (token_width - b, token_width - a);
                    }
                    let start = (left + a).max(x - 4.);
                    let end = (left + b).min(x + width + 4.);
                    if end <= start {
                        continue;
                    }
                    let mask = clip(ox + start, oy + y - 8., end - start, LINE_HEIGHT + 16.);
                    window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                        paint_text(text, at, highlight.opacity * share, window, cx)
                    });
                }
            }
            Self::Note {
                y,
                alpha,
                fill,
                fog,
            } => {
                let left = ox + SIDE - SIZE / 6.;
                let top = oy + y;
                let bounds = clip(left, top, SIZE, SIZE);
                paint_note(bounds, white(alpha * fog), window, cx);
                let Some(note) = fill else {
                    return;
                };
                let phase = note.phase_ms.rem_euclid(OSCILLATION_MS) as f32 / OSCILLATION_MS as f32;
                let swing = (phase * std::f32::consts::TAU).cos();
                const SLICES: usize = 16;
                let slice = SIZE / SLICES as f32;
                for i in 0..SLICES {
                    // the wave in the note's 24 unit box: crests every 16 units
                    let at = (i as f32 + 0.5) * 24. / SLICES as f32;
                    let wave = swing * -(std::f32::consts::PI * (at - 1.) / 8.).sin() * 0.5;
                    let shift = note.level * 24.;
                    let surface = (4. + (3. + wave - 4.) * note.wave + shift).min(3.9 + shift);
                    let from = (surface * SIZE / 24.).max(0.);
                    if from >= SIZE {
                        continue;
                    }
                    let mask = clip(left + i as f32 * slice, top + from, slice, SIZE - from);
                    window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                        paint_note(bounds, white(note.opacity * fog), window, cx)
                    });
                }
            }
        }
    }
}
