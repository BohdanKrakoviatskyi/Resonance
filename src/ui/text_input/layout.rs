//! The shaped text of a field and the geometry of its offsets.

use std::ops::Range;

use gpui::{Bounds, Pixels, Point, WrappedLine, point, px, size};

pub(super) struct Laid {
    pub(super) lines: Vec<(usize, WrappedLine)>,
    pub(super) bounds: Bounds<Pixels>,
    pub(super) line_height: Pixels,
}

impl Laid {
    /// Top left of the caret before `index`, relative to the text origin.
    pub(super) fn position(&self, index: usize) -> Point<Pixels> {
        let mut y = px(0.);
        for (start, line) in &self.lines {
            if index <= start + line.len() {
                let at = line
                    .position_for_index(index.saturating_sub(*start), self.line_height)
                    .unwrap_or_default();
                return point(at.x, at.y + y);
            }
            y += line.size(self.line_height).height;
        }
        point(px(0.), y)
    }

    pub(super) fn index_at(&self, position: Point<Pixels>) -> usize {
        if position.y < px(0.) {
            return 0;
        }
        let mut y = px(0.);
        for (start, line) in &self.lines {
            let height = line.size(self.line_height).height;
            if position.y < y + height {
                let local = point(position.x.max(px(0.)), position.y - y);
                let ix = match line.closest_index_for_position(local, self.line_height) {
                    Ok(ix) | Err(ix) => ix,
                };
                return start + ix;
            }
            y += height;
        }
        self.lines
            .last()
            .map_or(0, |(start, line)| start + line.len())
    }

    pub(super) fn height(&self) -> Pixels {
        self.lines.iter().fold(px(0.), |h, (_, line)| {
            h + line.size(self.line_height).height
        })
    }

    pub(super) fn width(&self) -> Pixels {
        self.lines
            .iter()
            .fold(px(0.), |w, (_, line)| w.max(line.width()))
    }

    /// Rectangles covering `range`, relative to the text origin.
    pub(super) fn rects(&self, range: &Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut rects = Vec::new();
        let mut y = px(0.);
        for (start, line) in &self.lines {
            let end = start + line.len();
            let runs = line.runs();
            let breaks: Vec<usize> = line
                .wrap_boundaries()
                .iter()
                .map(|b| runs[b.run_ix].glyphs[b.glyph_ix].index)
                .collect();
            let mut row_start = 0;
            for (row, row_end) in breaks.iter().copied().chain([line.len()]).enumerate() {
                let from = range.start.saturating_sub(*start).max(row_start);
                let to = range.end.saturating_sub(*start).min(row_end);
                let newline = range.start <= end && range.end > end && row_end == line.len();
                if range.end > *start && (from < to || newline) {
                    let layout = &line.unwrapped_layout;
                    let left = layout.x_for_index(row_start);
                    let from = from.min(row_end);
                    let x0 = layout.x_for_index(from) - left;
                    let mut x1 = layout.x_for_index(to.max(from)) - left;
                    if newline {
                        x1 += px(4.);
                    }
                    rects.push(Bounds::new(
                        point(x0, y + self.line_height * row),
                        size(x1 - x0, self.line_height),
                    ));
                }
                row_start = row_end;
            }
            y += line.size(self.line_height).height;
        }
        rects
    }
}
