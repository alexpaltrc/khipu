//! A text field, of one line or several. GPUI brings the plumbing (keys, dead keys, IME) and no
//! field, so this is the whole of it: caret, selection by letter, word and paragraph, clipboard,
//! undo, and scrolling to keep the caret in sight.
//!
//! What is typed stays in memory and is never written anywhere.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    App, Bounds, ClipboardItem, ClipboardKind, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Style, TextAlign, TextRun, UTF16Selection,
    UnderlineStyle, Window, WrapAffinity, WrappedLine, accesskit::Role, actions, div, fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::palette::Palette;
use crate::type_scale::Face;
use crate::words::questions;

actions!(field, [
    Backspace, Delete, WordBackspace, WordDelete, Left, Right, Up, Down, WordLeft, WordRight, Home, End, Top, Bottom,
    SelectLeft, SelectRight, SelectUp, SelectDown, SelectWordLeft, SelectWordRight, SelectHome, SelectEnd, SelectTop,
    SelectBottom, SelectAll, Copy, Cut, Paste, Undo, Redo, Newline
]);

pub fn bind(cx: &mut App) {
    let at = Some("Field");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, at),
        KeyBinding::new("shift-backspace", Backspace, at),
        KeyBinding::new("delete", Delete, at),
        KeyBinding::new("ctrl-backspace", WordBackspace, at),
        KeyBinding::new("ctrl-delete", WordDelete, at),
        KeyBinding::new("left", Left, at),
        KeyBinding::new("right", Right, at),
        KeyBinding::new("up", Up, Some("Field && lines")),
        KeyBinding::new("down", Down, Some("Field && lines")),
        KeyBinding::new("ctrl-left", WordLeft, at),
        KeyBinding::new("ctrl-right", WordRight, at),
        KeyBinding::new("home", Home, at),
        KeyBinding::new("end", End, at),
        KeyBinding::new("ctrl-home", Top, at),
        KeyBinding::new("ctrl-end", Bottom, at),
        KeyBinding::new("shift-left", SelectLeft, at),
        KeyBinding::new("shift-right", SelectRight, at),
        KeyBinding::new("shift-up", SelectUp, Some("Field && lines")),
        KeyBinding::new("shift-down", SelectDown, Some("Field && lines")),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, at),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, at),
        KeyBinding::new("shift-home", SelectHome, at),
        KeyBinding::new("shift-end", SelectEnd, at),
        KeyBinding::new("ctrl-shift-home", SelectTop, at),
        KeyBinding::new("ctrl-shift-end", SelectBottom, at),
        KeyBinding::new("ctrl-a", SelectAll, at),
        KeyBinding::new("ctrl-c", Copy, at),
        KeyBinding::new("ctrl-insert", Copy, at),
        KeyBinding::new("ctrl-x", Cut, at),
        KeyBinding::new("ctrl-v", Paste, at),
        KeyBinding::new("shift-insert", Paste, at),
        KeyBinding::new("ctrl-z", Undo, at),
        KeyBinding::new("ctrl-y", Redo, at),
        KeyBinding::new("enter", Newline, Some("Field && lines")),
        KeyBinding::new("shift-enter", Newline, Some("Field && lines")),
    ]);
}

/// The text was changed, by whoever is at the keyboard.
pub struct Changed;

/// One state undo can go back to.
#[derive(Clone)]
struct Moment {
    text: String,
    caret: Range<usize>,
}

pub struct Field {
    focus: FocusHandle,
    text: String,
    label: SharedString,
    placeholder: SharedString,
    lines: bool,
    face: Face,
    row: f32,
    /// What is selected, in bytes. `reversed` when the caret is at its start.
    selected: Range<usize>,
    reversed: bool,
    /// Which side of a soft wrap the caret is on, the end of one row being the start of the next.
    side: WrapAffinity,
    /// What an IME is still composing.
    marked: Option<Range<usize>>,
    past: Vec<Moment>,
    future: Vec<Moment>,
    /// Where the last typed letter ended: typing on from there joins the same step of undo.
    typing_at: Option<usize>,
    /// Where Up and Down are heading, across shorter lines on the way.
    column: Option<Pixels>,
    dragging: bool,
    caret_on: bool,
    blink: usize,
    scroll: Point<Pixels>,
    shaped: Vec<(usize, WrappedLine)>,
    bounds: Bounds<Pixels>,
    palette: Palette,
}

impl EventEmitter<Changed> for Field {}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(
        label: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        lines: bool,
        face: Face,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_focus(&focus, window, |field, window, cx| field.show_caret(window, cx)).detach();
        cx.on_blur(&focus, window, |field, window, cx| {
            field.blink += 1;
            field.dragging = false;
            // Another field took the keyboard, not another window: what was being composed stays as it is.
            if !field.focus.is_focused(window) {
                field.marked = None;
            }
            cx.notify();
        })
        .detach();
        Self {
            focus,
            text: String::new(),
            label: label.into(),
            placeholder: placeholder.into(),
            lines,
            face,
            row: 20.0,
            selected: 0..0,
            reversed: false,
            side: WrapAffinity::Downstream,
            marked: None,
            past: Vec::new(),
            future: Vec::new(),
            typing_at: None,
            column: None,
            dragging: false,
            caret_on: false,
            blink: 0,
            scroll: Point::default(),
            shaped: Vec::new(),
            bounds: Bounds::default(),
            palette,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_owned();
        self.selected = text.len()..text.len();
        self.reversed = false;
        self.side = WrapAffinity::Downstream;
        self.marked = None;
        self.past.clear();
        self.future.clear();
        self.typing_at = None;
        self.scroll = Point::default();
        cx.notify();
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    // --- The caret ---------------------------------------------------------------------------

    fn caret(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    /// Solid now, and blinking from here at the pace set in Windows. Only the field in use wakes
    /// for it, and it stops the moment the focus or the window leaves.
    fn show_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.caret_on = true;
        self.blink += 1;
        cx.notify();
        let pace = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime() };
        if pace == u32::MAX || pace == 0 {
            return;
        }
        let turn = self.blink;
        cx.spawn_in(window, async move |field, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(pace.into())).await;
                let on = field.update_in(cx, |field, window, cx| {
                    let live = field.blink == turn && field.focus.is_focused(window);
                    if live && window.is_window_active() {
                        field.caret_on = !field.caret_on;
                        cx.notify();
                    }
                    live
                });
                if !on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn move_to(&mut self, at: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let anchor = if self.reversed { self.selected.end } else { self.selected.start };
        if extend {
            self.reversed = at < anchor;
            self.selected = at.min(anchor)..at.max(anchor);
        } else {
            self.selected = at..at;
            self.reversed = false;
        }
        self.typing_at = None;
        self.column = None;
        self.side = WrapAffinity::Downstream;
        window.notify_text_selection_changed(&self.focus);
        self.show_caret(window, cx);
    }

    fn step(&mut self, to: fn(&Self, usize) -> usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(to(self, self.caret()), extend, window, cx);
    }

    /// The question whose pill `at` is inside of, where there are pills.
    fn question_at(&self, at: usize) -> Option<Range<usize>> {
        let pills = if self.lines { questions(&self.text) } else { Vec::new() };
        pills.into_iter().find(|q| q.start < at && at < q.end)
    }

    /// A question is one thing to the caret: it is stepped over, and erased, whole.
    fn before(&self, at: usize) -> usize {
        let to = self.text[..at].grapheme_indices(true).next_back().map_or(0, |(i, _)| i);
        self.question_at(to).map_or(to, |q| q.start)
    }

    fn after(&self, at: usize) -> usize {
        let to = self.text[at..].graphemes(true).next().map_or(self.text.len(), |g| at + g.len());
        self.question_at(to).map_or(to, |q| q.end)
    }

    /// Windows' own: to the start of the word behind, over the space between.
    fn word_before(&self, at: usize) -> usize {
        self.text[..at].split_word_bound_indices().rev().find(|(_, w)| !w.trim().is_empty()).map_or(0, |(i, _)| self.question_at(i).map_or(i, |q| q.start))
    }

    /// To the start of the next word.
    fn word_after(&self, at: usize) -> usize {
        self.text[at..]
            .split_word_bound_indices()
            .skip(1)
            .find(|(_, w)| !w.trim().is_empty())
            .map_or(self.text.len(), |(i, _)| self.question_at(at + i).map_or(at + i, |q| q.end))
    }

    fn word_at(&self, at: usize) -> Range<usize> {
        // The pointer in a pill has already been taken to one of its sides.
        if self.lines && let Some(q) = questions(&self.text).into_iter().find(|q| q.start <= at && at <= q.end) {
            return q;
        }
        self.text
            .split_word_bound_indices()
            .map(|(i, w)| i..i + w.len())
            .find(|r| r.contains(&at))
            .unwrap_or(at..at)
    }

    fn paragraph_at(&self, at: usize) -> Range<usize> {
        let start = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        start..self.text[at..].find('\n').map_or(self.text.len(), |i| at + i)
    }

    /// Home and End: of the row as it is seen, not of the paragraph.
    fn row_edge(&mut self, end: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spot) = self.spot(self.caret(), self.side) else { return };
        let (at, side) = self.index_at(point(if end { px(f32::MAX) } else { px(0.0) }, spot.y + px(self.row / 2.0)));
        self.move_to(at, extend, window, cx);
        self.side = side;
    }

    fn vertical(&mut self, rows: f32, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spot) = self.spot(self.caret(), self.side) else { return };
        let column = *self.column.get_or_insert(spot.x);
        let y = spot.y + px(self.row * (rows + 0.5));
        let (at, side) = if y < px(0.0) { (0, WrapAffinity::Downstream) } else { self.index_at(point(column, y)) };
        self.move_to(at, extend, window, cx);
        self.column = Some(column);
        self.side = side;
    }

    // --- Where letters are -------------------------------------------------------------------

    /// The caret, in the text and on the page.
    #[cfg(test)]
    pub fn caret_seen(&self) -> (usize, Point<Pixels>) {
        (self.caret(), self.spot(self.caret(), self.side).unwrap_or_default())
    }

    /// Where a place in the text is, from the top left of the text.
    fn spot(&self, at: usize, side: WrapAffinity) -> Option<Point<Pixels>> {
        let row = px(self.row);
        let mut top = px(0.0);
        for (start, line) in &self.shaped {
            if at <= start + line.len() {
                return place(line, at - start, row, side).map(|p| point(p.x, p.y + top));
            }
            top += line.size(row).height;
        }
        None
    }

    /// The place in the text nearest a point, and the side of the wrap it was found on.
    fn index_at(&self, p: Point<Pixels>) -> (usize, WrapAffinity) {
        let row = px(self.row);
        let mut top = px(0.0);
        for (start, line) in &self.shaped {
            let height = line.size(row).height;
            if p.y < top + height {
                let y = (p.y - top).max(px(0.0));
                let (Ok(i) | Err(i)) = line.closest_index_for_position(point(p.x, y), row);
                let ends_here = place(line, i, row, WrapAffinity::Downstream).is_some_and(|at| at.y > y);
                let side = if ends_here { WrapAffinity::Upstream } else { WrapAffinity::Downstream };
                return (self.beside_question(start + i), side);
            }
            top += height;
        }
        (self.text.len(), WrapAffinity::Downstream)
    }

    /// Out of a pill, to its nearer side.
    fn beside_question(&self, at: usize) -> usize {
        self.question_at(at).map_or(at, |q| if at - q.start < q.end - at { q.start } else { q.end })
    }

    fn index_at_pointer(&self, p: Point<Pixels>) -> (usize, WrapAffinity) {
        self.index_at(p - self.bounds.origin + self.scroll)
    }

    // --- Changing the text -------------------------------------------------------------------

    fn replace(&mut self, range: Range<usize>, with: &str, window: &mut Window, cx: &mut Context<Self>) {
        let typing = self.selected.is_empty() && range.is_empty() && self.typing_at == Some(range.start) && with != "\n";
        // What an IME finishes was one step from the moment it began.
        if !typing && self.marked.is_none() {
            self.past.push(Moment { text: self.text.clone(), caret: self.selected.clone() });
        }
        self.future.clear();
        self.text.replace_range(range.clone(), with);
        let end = range.start + with.len();
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        self.column = None;
        self.side = WrapAffinity::Downstream;
        self.typing_at = (!with.is_empty() && with.chars().count() == 1).then_some(end);
        self.changed(window, cx);
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        self.show_caret(window, cx);
        cx.emit(Changed);
    }

    fn erase(&mut self, to: fn(&Self, usize) -> usize, window: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            let (at, other) = (self.caret(), to(self, self.caret()));
            at.min(other)..at.max(other)
        } else {
            self.selected.clone()
        };
        if !range.is_empty() {
            self.replace(range, "", window, cx);
        }
    }

    fn travel(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = if back { (&mut self.past, &mut self.future) } else { (&mut self.future, &mut self.past) };
        let Some(then) = from.pop() else { return };
        to.push(Moment { text: std::mem::replace(&mut self.text, then.text), caret: self.selected.clone() });
        self.selected = then.caret;
        self.reversed = false;
        self.typing_at = None;
        self.marked = None;
        self.column = None;
        self.side = WrapAffinity::Downstream;
        self.changed(window, cx);
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            let text = self.text[self.selected.clone()].to_owned();
            cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_clipboard(ClipboardKind::Standard).and_then(|item| item.text()) else { return };
        let text = text.replace("\r\n", "\n");
        let text = if self.lines { text } else { text.replace('\n', " ") };
        self.replace(self.selected.clone(), &text, window, cx);
    }

    // --- The mouse ---------------------------------------------------------------------------

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (at, side) = self.index_at_pointer(event.position);
        self.column = None;
        match event.click_count {
            1 => {
                self.dragging = true;
                self.move_to(at, event.modifiers.shift, window, cx);
                self.side = side;
            }
            2 => {
                self.selected = self.word_at(at);
                self.reversed = false;
                self.show_caret(window, cx);
            }
            _ => {
                self.selected = self.paragraph_at(at);
                self.reversed = false;
                self.show_caret(window, cx);
            }
        }
    }

    // --- UTF-16, which is how Windows counts -------------------------------------------------

    fn bytes_of(&self, range: &Range<usize>) -> Range<usize> {
        let find = |units: usize| {
            let mut seen = 0;
            self.text.char_indices().find(|(_, c)| {
                let here = seen >= units;
                seen += c.len_utf16();
                here
            }).map_or(self.text.len(), |(i, _)| i)
        };
        find(range.start)..find(range.end)
    }

    fn units_of(&self, range: &Range<usize>) -> Range<usize> {
        let count = |at: usize| self.text[..at].encode_utf16().count();
        count(range.start)..count(range.end)
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(&mut self, range: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let range = self.bytes_of(&range);
        actual.replace(self.units_of(&range));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.units_of(&self.selected), reversed: self.reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.units_of(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let range = range.map(|r| self.bytes_of(&r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        self.replace(range, text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.bytes_of(&r)).or(self.marked.clone()).unwrap_or(self.selected.clone());
        if self.marked.is_none() {
            self.past.push(Moment { text: self.text.clone(), caret: self.selected.clone() });
        }
        self.text.replace_range(range.clone(), text);
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        let base = self.units_of(&(range.start..range.start)).start;
        let end = range.start + text.len();
        self.selected = selected.map_or(end..end, |s| self.bytes_of(&(base + s.start..base + s.end)));
        self.changed(window, cx);
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let range = self.bytes_of(&range);
        let start = self.spot(range.start, WrapAffinity::Downstream)?;
        let end = self.spot(range.end, WrapAffinity::Upstream).filter(|e| e.y == start.y).unwrap_or(start);
        let origin = self.bounds.origin - self.scroll;
        Some(Bounds::new(origin + start, size(end.x - start.x, px(self.row))))
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let (at, _) = self.index_at_pointer(p);
        Some(self.units_of(&(at..at)).start)
    }
}

/// Where a place in one shaped paragraph is.
fn place(line: &WrappedLine, at: usize, row: Pixels, side: WrapAffinity) -> Option<Point<Pixels>> {
    line.placed(row, TextAlign::Left, line.width()).position_for_index(at, side)
}

/// The letters themselves, the selection behind them and the caret.
struct Letters(Entity<Field>);

impl Element for Letters {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let field = self.0.read(cx);
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = if field.lines { relative(1.0).into() } else { px(field.row).into() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.update(cx, |field, _| {
            let run = |len, underline| TextRun {
                len,
                font: field.face.font(),
                color: field.palette.text,
                background_color: None,
                underline,
                strikethrough: None,
            };
            let line = UnderlineStyle { thickness: px(1.0), color: Some(field.palette.text), wavy: false };
            let runs = match &field.marked {
                Some(m) => vec![run(m.start, None), run(m.len(), Some(line)), run(field.text.len() - m.end, None)],
                None if field.lines => {
                    let ink = |len, color| TextRun { color, ..run(len, None) };
                    let hidden = gpui::transparent_black();
                    let mut runs = Vec::new();
                    let mut at = 0;
                    for q in questions(&field.text) {
                        runs.extend([run(q.start - at, None), ink(2, hidden), ink(q.len() - 4, field.palette.accent), ink(2, hidden)]);
                        at = q.end;
                    }
                    runs.push(run(field.text.len() - at, None));
                    runs
                }
                None => vec![run(field.text.len(), None)],
            };
            let wrap = field.lines.then_some(bounds.size.width);
            let shaped = window.text_system().shape_text(field.text.clone().into(), field.face.size(), &runs, wrap, None);
            let mut start = 0;
            field.shaped = shaped
                .unwrap_or_default()
                .into_iter()
                .map(|line| {
                    let at = start;
                    start += line.len() + 1;
                    (at, line)
                })
                .collect();
            field.bounds = bounds;

            // The caret is kept in sight, with room for itself at the right edge.
            let row = px(field.row);
            let full = field.shaped.iter().fold(size(px(0.0), px(0.0)), |full, (_, line)| {
                let s = line.size(row);
                size(full.width.max(s.width), full.height + s.height)
            });
            if let Some(caret) = field.spot(field.caret(), field.side) {
                let follow = |scroll: Pixels, at: Pixels, len: Pixels, view: Pixels, full: Pixels| {
                    let scroll = scroll.min(at).max(at + len - view);
                    scroll.min(full + len - view).max(px(0.0))
                };
                let x = if field.lines { px(0.0) } else { follow(field.scroll.x, caret.x, px(2.0), bounds.size.width, full.width) };
                let y = if field.lines { follow(field.scroll.y, caret.y, row, bounds.size.height, full.height - row) } else { px(0.0) };
                field.scroll = window.pixel_snap_point(point(x, y));
            }
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.0.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        let field = self.0.read(cx);
        let focused = focus.is_focused(window);
        let row = px(field.row);
        let origin = bounds.origin - field.scroll;
        let lift = field.face.lift_beside(field.face, row, window);

        if field.lines && field.marked.is_none() {
            for q in questions(&field.text) {
                if let (Some(a), Some(b)) = (field.spot(q.start, WrapAffinity::Downstream), field.spot(q.end, WrapAffinity::Upstream))
                    && a.y == b.y
                {
                    let area = Bounds::new(origin + a + point(px(0.0), px(1.0)), size(b.x - a.x, row - px(2.0)));
                    let pill = fill(window.pixel_snap_bounds(area), field.palette.pill());
                    window.paint_quad(pill.corner_radii((row - px(2.0)) / 2.0));
                }
            }
        }

        if focused && !field.selected.is_empty() {
            let color = field.palette.selection();
            let mut top = px(0.0);
            for (start, line) in &field.shaped {
                let height = line.size(row).height;
                let (from, to) = (field.selected.start.max(*start), field.selected.end.min(start + line.len()));
                let breaks = field.selected.start <= start + line.len() && field.selected.end > start + line.len();
                if (from < to || breaks)
                    && let (Some(a), Some(b)) = (place(line, from.max(*start) - start, row, WrapAffinity::Downstream), place(line, to.max(from) - start, row, WrapAffinity::Upstream))
                {
                    let (mut y, last) = (a.y, b.y);
                    while y <= last {
                        let left = if y == a.y { a.x } else { px(0.0) };
                        let right = if y == last { b.x + if breaks { px(4.0) } else { px(0.0) } } else { line.width().min(bounds.size.width) };
                        let area = Bounds::new(origin + point(left, top + y), size(right - left, row));
                        window.paint_quad(fill(window.pixel_snap_bounds(area), color));
                        y += row;
                    }
                }
                top += height;
            }
        }

        let shaped = self.0.update(cx, |field, _| std::mem::take(&mut field.shaped));
        let mut top = px(0.0);
        for (_, line) in &shaped {
            // Nothing to be done about a line that will not paint; the rest still do.
            let _ = line.paint(origin + point(px(0.0), top + lift), row, TextAlign::Left, None, window, cx);
            top += line.size(row).height;
        }
        self.0.update(cx, |field, _| field.shaped = shaped);

        let field = self.0.read(cx);
        if focused && field.caret_on && window.is_window_active() && let Some(at) = field.spot(field.caret(), field.side) {
            let (inset, wide) = (px(1.0), window.pixel_snap(px(1.0)).max(px(1.0) / window.scale_factor()));
            let caret = Bounds::new(window.pixel_snap_point(origin + at + point(px(0.0), inset)), size(wide, row - inset * 2.0));
            window.paint_quad(fill(caret, field.palette.text));
        }

        // A selection being dragged goes on outside the field, and ends wherever it is let go.
        if field.dragging {
            let this = self.0.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() {
                    this.update(cx, |field, cx| {
                        // Let go where the window could not hear it.
                        if !event.dragging() {
                            field.dragging = false;
                            cx.notify();
                            return;
                        }
                        let (at, side) = field.index_at_pointer(event.position);
                        if (at, side) != (field.caret(), field.side) {
                            field.move_to(at, true, window, cx);
                            field.side = side;
                        }
                    });
                }
            });
            let this = self.0.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| this.update(cx, |field, cx| {
                field.dragging = false;
                cx.notify();
            }));
        }
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut context = gpui::KeyContext::default();
        context.add("Field");
        if self.lines {
            context.add("lines");
        }
        macro_rules! on {
            ($el:expr; $($action:ident => |$f:ident, $w:ident, $c:ident| $body:expr),* $(,)?) => {
                $el$(.on_action(cx.listener(|$f, _: &$action, $w, $c| $body)))*
            };
        }
        let base = div()
            .id("field")
            .key_context(context)
            .track_focus(&self.focus)
            .role(if self.lines { Role::MultilineTextInput } else { Role::TextInput })
            .aria_label(self.label.clone())
            .aria_value(self.text.clone())
            .aria_placeholder(self.placeholder.clone())
            .size_full()
            .overflow_hidden()
            .relative()
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press));
        let base = on!(base;
            Backspace => |f, w, c| f.erase(Self::before, w, c),
            Delete => |f, w, c| f.erase(Self::after, w, c),
            WordBackspace => |f, w, c| f.erase(Self::word_before, w, c),
            WordDelete => |f, w, c| f.erase(Self::word_after, w, c),
            Left => |f, w, c| if f.selected.is_empty() { f.step(Self::before, false, w, c) } else { f.move_to(f.selected.start, false, w, c) },
            Right => |f, w, c| if f.selected.is_empty() { f.step(Self::after, false, w, c) } else { f.move_to(f.selected.end, false, w, c) },
            WordLeft => |f, w, c| f.step(Self::word_before, false, w, c),
            WordRight => |f, w, c| f.step(Self::word_after, false, w, c),
            Home => |f, w, c| f.row_edge(false, false, w, c),
            End => |f, w, c| f.row_edge(true, false, w, c),
            Top => |f, w, c| f.step(|_, _| 0, false, w, c),
            Bottom => |f, w, c| f.step(|f, _| f.text.len(), false, w, c),
            Up => |f, w, c| f.vertical(-1.0, false, w, c),
            Down => |f, w, c| f.vertical(1.0, false, w, c),
            SelectLeft => |f, w, c| f.step(Self::before, true, w, c),
            SelectRight => |f, w, c| f.step(Self::after, true, w, c),
            SelectWordLeft => |f, w, c| f.step(Self::word_before, true, w, c),
            SelectWordRight => |f, w, c| f.step(Self::word_after, true, w, c),
            SelectHome => |f, w, c| f.row_edge(false, true, w, c),
            SelectEnd => |f, w, c| f.row_edge(true, true, w, c),
            SelectTop => |f, w, c| f.step(|_, _| 0, true, w, c),
            SelectBottom => |f, w, c| f.step(|f, _| f.text.len(), true, w, c),
            SelectUp => |f, w, c| f.vertical(-1.0, true, w, c),
            SelectDown => |f, w, c| f.vertical(1.0, true, w, c),
            SelectAll => |f, w, c| { f.selected = 0..f.text.len(); f.reversed = false; f.column = None; f.show_caret(w, c) },
            Copy => |f, _w, c| f.copy(c),
            Cut => |f, w, c| { f.copy(c); if !f.selected.is_empty() { f.replace(f.selected.clone(), "", w, c) } },
            Paste => |f, w, c| f.paste(w, c),
            Undo => |f, w, c| f.travel(true, w, c),
            Redo => |f, w, c| f.travel(false, w, c),
            Newline => |f, w, c| f.replace(f.selected.clone(), "\n", w, c),
        );
        base.when(self.text.is_empty(), |el| {
            el.child(self.face.line(self.row, window).absolute().left_0().text_color(self.palette.tertiary).child(self.placeholder.clone()))
        })
        .child(Letters(cx.entity()))
    }
}
