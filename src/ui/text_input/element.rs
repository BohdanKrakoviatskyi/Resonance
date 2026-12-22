//! The element that shapes, scrolls and paints the text, selection and caret.

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseMoveEvent, MouseUpEvent,
    PaintQuad, Pixels, Point, SharedString, Style, TextRun, UnderlineStyle, Window, fill, point,
    prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use super::{TextInput, layout::Laid, model::MASK};
use crate::theme::ActiveTheme;

pub(super) struct TextArea {
    pub(super) input: Entity<TextInput>,
}

pub(super) struct Frame {
    laid: Laid,
    selection: Vec<PaintQuad>,
    caret: Option<PaintQuad>,
    scroll: Point<Pixels>,
}

impl Element for TextArea {
    type RequestLayoutState = ();
    type PrepaintState = Option<Frame>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let rows = self.input.read(cx).rows.unwrap_or(1);
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = (window.line_height() * rows).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Frame> {
        let colors = cx.colors().clone();
        let input = self.input.read(cx);
        let focused = input.focus.is_focused(window) && window.is_window_active();
        let line_height = window.line_height();
        let style = window.text_style();
        let empty = input.content.is_empty();
        let text: SharedString = if empty {
            input.placeholder.clone()
        } else if input.masked() {
            MASK.repeat(input.content.graphemes(true).count()).into()
        } else {
            input.content.clone().into()
        };
        let selected = input.shown(input.selected.start)..input.shown(input.selected.end);
        let marked = input
            .marked
            .as_ref()
            .map(|r| input.shown(r.start)..input.shown(r.end));
        let highlight = focused && !empty && !selected.is_empty();

        let mut cuts = vec![0, text.len()];
        if !empty {
            for range in [Some(&selected), marked.as_ref()].into_iter().flatten() {
                cuts.extend([range.start, range.end]);
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        let runs: Vec<TextRun> = cuts
            .windows(2)
            .map(|cut| {
                let inside = |r: &Range<usize>| r.start <= cut[0] && cut[1] <= r.end;
                let in_selection = highlight && inside(&selected);
                let color = if empty {
                    colors.text_tertiary
                } else if in_selection {
                    colors.btn_primary_text
                } else {
                    style.color
                };
                let underline = if in_selection {
                    Some(UnderlineStyle {
                        color: Some(colors.btn_primary_text.opacity(0.5)),
                        thickness: px(2.),
                        wavy: false,
                    })
                } else if !empty && marked.as_ref().is_some_and(inside) {
                    Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.),
                        wavy: false,
                    })
                } else {
                    None
                };
                TextRun {
                    len: cut[1] - cut[0],
                    font: style.font(),
                    color,
                    background_color: None,
                    underline,
                    strikethrough: None,
                }
            })
            .collect();

        let font_size = style.font_size.to_pixels(window.rem_size());
        let wrap = input.rows.map(|_| bounds.size.width);
        let shaped = window
            .text_system()
            .shape_text(text, font_size, &runs, wrap, None)
            .ok()?;
        let mut start = 0;
        let lines = shaped
            .into_iter()
            .map(|line| {
                let at = start;
                start += line.len() + 1;
                (at, line)
            })
            .collect();
        let laid = Laid {
            lines,
            bounds,
            line_height,
        };

        let caret_at = if empty {
            point(px(0.), px(0.))
        } else {
            laid.position(input.shown(input.caret()))
        };
        let caret_width = px(1.5);
        let mut scroll = input.scroll;
        if input.rows.is_some() {
            scroll.x = px(0.);
            if input.follow_caret && focused {
                scroll.y = scroll
                    .y
                    .min(caret_at.y)
                    .max(caret_at.y + line_height - bounds.size.height);
            }
            scroll.y = scroll.y.min(laid.height() - bounds.size.height).max(px(0.));
        } else {
            scroll.y = px(0.);
            if !focused {
                scroll.x = px(0.);
            } else if input.follow_caret {
                scroll.x = scroll
                    .x
                    .min(caret_at.x)
                    .max(caret_at.x + caret_width - bounds.size.width);
            }
            let widest = if empty { px(0.) } else { laid.width() };
            scroll.x = scroll
                .x
                .min(widest + caret_width - bounds.size.width)
                .max(px(0.));
        }

        let origin = bounds.origin - scroll;
        let selection = if highlight {
            laid.rects(&selected)
                .into_iter()
                .map(|rect| {
                    fill(
                        Bounds::new(origin + rect.origin, rect.size),
                        colors.accent_brand,
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let caret =
            (focused && input.caret_on && selected.is_empty() && !input.disabled).then(|| {
                fill(
                    Bounds::new(origin + caret_at, size(caret_width, line_height)),
                    colors.accent_brand,
                )
            });

        Some(Frame {
            laid,
            selection,
            caret,
            scroll,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Option<Frame>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(frame) = frame.take() else { return };
        let (focus, disabled) = {
            let input = self.input.read(cx);
            (input.focus.clone(), input.disabled)
        };
        if !disabled {
            window.handle_input(
                &focus,
                ElementInputHandler::new(bounds, self.input.clone()),
                cx,
            );
        }

        let input = self.input.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.bubble() && input.read(cx).selecting {
                input.update(cx, |input, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        let index = input.index_for_mouse(event.position);
                        input.select_to(index, cx);
                    } else {
                        input.selecting = false;
                    }
                });
            }
        });
        let input = self.input.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() && input.read(cx).selecting {
                input.update(cx, |input, _| input.selecting = false);
            }
        });

        let origin = bounds.origin - frame.scroll;
        let line_height = frame.laid.line_height;
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for quad in frame.selection {
                window.paint_quad(quad);
            }
            let mut y = px(0.);
            for (_, line) in &frame.laid.lines {
                if let Err(error) = line.paint(
                    origin + point(px(0.), y),
                    line_height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                ) {
                    log::warn!("text input paint: {error}");
                }
                y += line.size(line_height).height;
            }
            if let Some(caret) = frame.caret {
                window.paint_quad(caret);
            }
        });

        let (laid, scroll) = (frame.laid, frame.scroll);
        self.input.update(cx, |input, _| {
            input.laid = Some(laid);
            input.scroll = scroll;
            input.follow_caret = false;
        });
    }
}
