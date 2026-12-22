//! The platform input handler: plain typing and IME composition.

use std::{ops::Range, time::Instant};

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, point};

use super::{
    TextInput, TextInputEvent,
    model::{EditKind, fit, utf8_offset, utf16_offset},
};

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = utf8_offset(&self.content, range.start)..utf8_offset(&self.content, range.end);
        actual.replace(
            utf16_offset(&self.content, range.start)..utf16_offset(&self.content, range.end),
        );
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: utf16_offset(&self.content, self.selected.start)
                ..utf16_offset(&self.content, self.selected.end),
            reversed: self.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| {
            utf16_offset(&self.content, range.start)..utf16_offset(&self.content, range.end)
        })
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let range = range
            .map(|r| utf8_offset(&self.content, r.start)..utf8_offset(&self.content, r.end))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selected.clone());
        let text = if self.rows.is_some() {
            text.to_string()
        } else {
            text.replace(['\n', '\r'], " ")
        };
        let kind = if text.chars().count() == 1 && range.is_empty() {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.edit(range, &text, kind, cx);
        self.marked = None;
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        new_selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let range = range
            .map(|r| utf8_offset(&self.content, r.start)..utf8_offset(&self.content, r.end))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selected.clone());
        let text = fit(&self.content, &range, text, self.max_length);
        if self.marked.is_none() {
            self.history
                .record(self.snapshot(), EditKind::Other, Instant::now());
        }
        let start = range.start;
        self.content.replace_range(range, text);
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        self.selected = new_selection.map_or(start + text.len()..start + text.len(), |sel| {
            start + utf8_offset(text, sel.start)..start + utf8_offset(text, sel.end)
        });
        self.reversed = false;
        self.touched(cx);
        cx.emit(TextInputEvent::Change(self.content.clone()));
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let laid = self.laid.as_ref()?;
        let start = laid.position(self.shown(utf8_offset(&self.content, range.start)));
        let end = laid.position(self.shown(utf8_offset(&self.content, range.end)));
        let origin = bounds.origin - self.scroll;
        Some(Bounds::from_corners(
            origin + start,
            origin + point(end.x, end.y + laid.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16_offset(&self.content, self.index_for_mouse(position)))
    }
}
