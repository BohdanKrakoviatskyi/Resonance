//! Port of `TextInput.tsx` over a complete editor of its own: single or multi line, selection,
//! word moves, clipboard, undo, IME, masking. Call [`init`] once to bind its keys.

mod commands;
mod element;
mod ime;
mod keys;
mod layout;
mod model;

use std::{
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    IntoElement, MouseButton, MouseDownEvent, Pixels, Point, Refineable, Render, ScrollEvent,
    SharedString, StyleRefinement, Subscription, Task, Window, div, point, prelude::*, px,
};

use self::{
    element::TextArea,
    keys::*,
    layout::Laid,
    model::{EditKind, History, Snapshot, fit, from_mask, previous_grapheme, to_mask, word_at},
};
use crate::theme::{self, ActiveTheme, radius};

pub use keys::{init, init as init_text_input};

const BLINK: Duration = Duration::from_millis(500);

/// What a [`TextInput`] tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum TextInputEvent {
    /// The user changed the text.
    Change(String),
    /// Enter (Cmd/Ctrl+Enter in a multi-line field).
    Submit,
    /// Escape.
    Escape,
    /// The field took the focus.
    Focus,
    /// The field lost the focus.
    Blur,
}

/// The height preset of a [`TextInput`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputSize {
    /// 44px.
    #[default]
    Default,
    /// 36px.
    Sm,
}

type Slot = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A text field. Create it with `cx.new(|cx| TextInput::new(cx)…)` and subscribe to
/// [`TextInputEvent`]; `Styled` methods on the builder restyle the box.
pub struct TextInput {
    focus: FocusHandle,
    content: String,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    history: History,
    placeholder: SharedString,
    rows: Option<usize>,
    submit_on_enter: bool,
    password: bool,
    revealed: bool,
    max_length: Option<usize>,
    disabled: bool,
    error: bool,
    transparent: bool,
    bare: bool,
    size: InputSize,
    prefix: Option<Slot>,
    suffix: Option<Slot>,
    style: StyleRefinement,
    scroll: Point<Pixels>,
    follow_caret: bool,
    goal_x: Option<Pixels>,
    selecting: bool,
    laid: Option<Laid>,
    caret_on: bool,
    blink: Option<Task<()>>,
    focus_events: Option<[Subscription; 2]>,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Styled for TextInput {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl TextInput {
    /// An empty single-line field.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            content: String::new(),
            selected: 0..0,
            reversed: false,
            marked: None,
            history: History::default(),
            placeholder: SharedString::default(),
            rows: None,
            submit_on_enter: false,
            password: false,
            revealed: false,
            max_length: None,
            disabled: false,
            error: false,
            transparent: false,
            bare: false,
            size: InputSize::Default,
            prefix: None,
            suffix: None,
            style: StyleRefinement::default(),
            scroll: Point::default(),
            follow_caret: true,
            goal_x: None,
            selecting: false,
            laid: None,
            caret_on: true,
            blink: None,
            focus_events: None,
        }
    }

    /// Text shown while empty.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Initial text.
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.content = text.into();
        self.selected = self.content.len()..self.content.len();
        self
    }

    /// A multi-line field of this many visible rows.
    pub fn multiline(mut self, rows: usize) -> Self {
        self.rows = Some(rows.max(1));
        self
    }

    /// Enter submits a multi-line field; Shift+Enter still breaks the line.
    pub fn submit_on_enter(mut self) -> Self {
        self.submit_on_enter = true;
        self
    }

    /// Masks the text.
    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }

    /// `maxLength`, in UTF-16 units.
    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = Some(max);
        self
    }

    /// Height preset.
    pub fn input_size(mut self, size: InputSize) -> Self {
        self.size = size;
        self
    }

    /// `variant="transparent"`.
    pub fn transparent(mut self) -> Self {
        self.transparent = true;
        self
    }

    /// No box of its own: just the text, filling its parent.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// An element before the text (`icon`).
    pub fn prefix(mut self, slot: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.prefix = Some(Rc::new(slot));
        self
    }

    /// An element after the text (`rightSlot`).
    pub fn suffix(mut self, slot: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.suffix = Some(Rc::new(slot));
        self
    }

    /// The current text.
    pub fn text(&self) -> &str {
        &self.content
    }

    /// Replaces the text without emitting `Change`.
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let text = text.into();
        if text == self.content {
            return;
        }
        self.content = text;
        self.selected = self.content.len()..self.content.len();
        self.reversed = false;
        self.marked = None;
        self.history.clear();
        self.touched(cx);
    }

    /// Lowercases ASCII letters in place, keeping the selection and undo history.
    pub fn lowercase_ascii(&mut self, cx: &mut Context<Self>) {
        if self.content.bytes().any(|byte| byte.is_ascii_uppercase()) {
            self.content.make_ascii_lowercase();
            self.touched(cx);
        }
    }

    /// Changes the placeholder.
    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    /// Enables or disables editing.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    /// Red box (`hasError`).
    pub fn set_error(&mut self, error: bool, cx: &mut Context<Self>) {
        if self.error != error {
            self.error = error;
            cx.notify();
        }
    }

    /// Shows or hides a password.
    pub fn set_revealed(&mut self, revealed: bool, cx: &mut Context<Self>) {
        self.revealed = revealed;
        cx.notify();
    }

    /// Whether a password is shown.
    pub fn is_revealed(&self) -> bool {
        self.revealed
    }

    /// Takes the keyboard focus.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Selects everything.
    pub fn select_everything(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.content.len();
        self.reversed = false;
        self.touched(cx);
    }

    fn masked(&self) -> bool {
        self.password && !self.revealed
    }

    fn shown(&self, offset: usize) -> usize {
        if self.masked() {
            to_mask(&self.content, offset)
        } else {
            offset
        }
    }

    fn real(&self, shown: usize) -> usize {
        if self.masked() {
            from_mask(&self.content, shown)
        } else {
            shown.min(self.content.len())
        }
    }

    fn caret(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn touched(&mut self, cx: &mut Context<Self>) {
        self.follow_caret = true;
        self.caret_on = true;
        if self.blink.is_some() {
            self.start_blink(cx);
        }
        cx.notify();
    }

    fn start_blink(&mut self, cx: &mut Context<Self>) {
        self.caret_on = true;
        self.blink = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let alive = this.update(cx, |this, cx| {
                    this.caret_on = !this.caret_on;
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        self.history.seal();
        self.goal_x = None;
        self.touched(cx);
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        self.history.seal();
        self.goal_x = None;
        self.touched(cx);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            content: self.content.clone(),
            selected: self.selected.clone(),
        }
    }

    /// Replaces `range` as a user edit: undoable, limited by `max_length`, announced.
    fn edit(&mut self, range: Range<usize>, text: &str, kind: EditKind, cx: &mut Context<Self>) {
        let text = fit(&self.content, &range, text, self.max_length);
        if range.is_empty() && text.is_empty() {
            return;
        }
        if self.marked.is_none() {
            self.history.record(self.snapshot(), kind, Instant::now());
        }
        let end = range.start + text.len();
        self.content.replace_range(range, text);
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        self.goal_x = None;
        self.touched(cx);
        cx.emit(TextInputEvent::Change(self.content.clone()));
    }

    fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.disabled {
            self.edit(self.selected.clone(), text, EditKind::Other, cx);
        }
    }

    fn erase(&mut self, to: usize, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let range = if self.selected.is_empty() {
            let caret = self.caret();
            caret.min(to)..caret.max(to)
        } else {
            self.selected.clone()
        };
        self.edit(range, "", EditKind::Erasing, cx);
    }

    /// Start or end of the visual row holding the caret.
    fn row_edge(&self, end: bool) -> usize {
        let fallback = if end { self.content.len() } else { 0 };
        let Some(laid) = &self.laid else {
            return fallback;
        };
        if self.content.is_empty() {
            return 0;
        }
        let at = laid.position(self.shown(self.caret()));
        let x = if end { px(1_000_000.) } else { px(0.) };
        self.real(laid.index_at(point(x, at.y + laid.line_height / 2.)))
    }

    /// The offset one row up or down, keeping the column.
    fn row_step(&mut self, down: bool) -> (usize, Option<Pixels>) {
        let edge = if down { self.content.len() } else { 0 };
        let Some(laid) = self.laid.as_ref().filter(|_| self.rows.is_some()) else {
            return (edge, None);
        };
        let at = laid.position(self.shown(self.caret()));
        let x = self.goal_x.unwrap_or(at.x);
        let y = if down {
            at.y + laid.line_height * 1.5
        } else {
            at.y - laid.line_height / 2.
        };
        if y < px(0.) || y >= laid.height() {
            return (edge, Some(x));
        }
        (self.real(laid.index_at(point(x, y))), Some(x))
    }

    fn vertical(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let (offset, goal) = self.row_step(down);
        if extend {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
        self.goal_x = goal;
        // a single line field lets its owner use the arrows too (suggestion lists)
        if self.rows.is_none() {
            cx.propagate();
        }
    }

    fn index_for_mouse(&self, position: Point<Pixels>) -> usize {
        match &self.laid {
            Some(laid) if !self.content.is_empty() => {
                let mut local = position - laid.bounds.origin + self.scroll;
                if self.rows.is_none() {
                    local.y = laid.line_height / 2.;
                }
                self.real(laid.index_at(local))
            }
            _ => 0,
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        window.focus(&self.focus, cx);
        window.prevent_default();
        self.selecting = true;
        let index = self.index_for_mouse(event.position);
        match event.click_count {
            2 if !self.masked() => {
                self.selected = word_at(&self.content, index);
                self.reversed = false;
                self.touched(cx);
            }
            count if count >= 2 => self.select_everything(cx),
            _ if event.modifiers.shift => self.select_to(index, cx),
            _ => self.move_to(index, cx),
        }
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_events.is_none() {
            let focus = self.focus.clone();
            self.focus_events = Some([
                cx.on_focus(&focus, window, |this, _, cx| {
                    this.start_blink(cx);
                    this.follow_caret = true;
                    cx.emit(TextInputEvent::Focus);
                    cx.notify();
                }),
                cx.on_blur(&focus, window, |this, _, cx| {
                    this.blink = None;
                    this.selecting = false;
                    this.history.seal();
                    cx.emit(TextInputEvent::Blur);
                    cx.notify();
                }),
            ]);
            if self.focus.is_focused(window) {
                self.start_blink(cx);
            }
        }

        let prefix = self.prefix.clone().map(|slot| slot(window, cx));
        let suffix = self.suffix.clone().map(|slot| slot(window, cx));
        let focused = self.focus.is_focused(window);
        let dark = cx.theme().is_dark;
        let colors = cx.colors();
        let (height, pad, font_size) = match self.size {
            InputSize::Default => (44., 14., theme::text::LABEL),
            InputSize::Sm => (36., 12., theme::text::BODY),
        };
        let font_size = self
            .style
            .text
            .font_size
            .map_or(font_size, |s| s.to_pixels(window.rem_size()));
        let line_height = (font_size * 1.4).round();

        let mut shell = div()
            .id("text-input")
            .flex()
            .gap(px(10.))
            .w_full()
            .text_size(font_size)
            .line_height(line_height)
            .text_color(colors.text_primary)
            .key_context(CONTEXT);
        if self.rows.is_some() {
            shell = shell.items_start();
        } else {
            shell = shell.items_center();
        }
        if !self.bare {
            let edge = |light: f32, night: f32| {
                if dark {
                    theme::white(night)
                } else {
                    theme::black(light)
                }
            };
            shell = shell.rounded(radius::ITEM).border_1().px(px(pad));
            shell = if self.rows.is_some() {
                shell.py(px(10.))
            } else {
                shell.h(px(height))
            };
            let red: gpui::Hsla = gpui::rgb(0xef4444).into();
            shell = if self.error {
                shell.bg(red.opacity(0.12)).border_color(red.opacity(0.5))
            } else if self.transparent {
                let (rest, hover, active) = (edge(0.15, 0.2), edge(0.25, 0.35), edge(0.25, 0.3));
                shell
                    .border_color(if focused { active } else { rest })
                    .when(!focused, |s| s.hover(move |s| s.border_color(hover)))
            } else {
                shell
                    .bg(colors.fill)
                    .border_color(gpui::transparent_black())
            };
        }
        shell.style().refine(&self.style);

        shell = if self.disabled {
            shell.opacity(0.5)
        } else {
            shell
                .track_focus(&self.focus)
                .cursor(CursorStyle::IBeam)
                .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                    let Some(laid) = this.laid.as_ref().filter(|_| this.rows.is_some()) else {
                        return;
                    };
                    let max = (laid.height() - laid.bounds.size.height).max(px(0.));
                    let delta = event.delta.pixel_delta(window.line_height()).y;
                    let next = (this.scroll.y - delta).max(px(0.)).min(max);
                    if next != this.scroll.y {
                        this.scroll.y = next;
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
        };

        shell
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::delete_to_start))
            .on_action(cx.listener(Self::delete_to_end))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::line_start))
            .on_action(cx.listener(Self::line_end))
            .on_action(cx.listener(Self::select_line_start))
            .on_action(cx.listener(Self::select_line_end))
            .on_action(cx.listener(Self::doc_start))
            .on_action(cx.listener(Self::doc_end))
            .on_action(cx.listener(Self::select_doc_start))
            .on_action(cx.listener(Self::select_doc_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste_action))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::character_palette))
            .children(prefix.map(|prefix| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .text_color(colors.text_secondary)
                    .child(prefix)
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(TextArea { input: cx.entity() }),
            )
            .children(
                suffix.map(|suffix| div().flex().flex_shrink_0().items_center().child(suffix)),
            )
    }
}
