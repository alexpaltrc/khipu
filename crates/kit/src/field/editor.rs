/*
 * This file is part of Khipu.
 *
 * Copyright (C) 2026 Alex Palacios
 *
 * Khipu is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * Khipu is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with Khipu.  If not, see <https://www.gnu.org/licenses/>.
 */

//! What a field does: the keys, the pointer, the clipboard, the IME, the caret and scrolling, over a
//! [`Draft`]. The view owns one [`Editor`] for each field, which outlives whatever it is drawn in.
//!
//! What is written lives in memory and nowhere else: nothing here prints it, not even when it fails.
//!
//! Where things are on the page is asked of [`Lines`], always shaped for the text of this very
//! moment, so two keys in one frame, or an IME asking between frames, are never answered with what
//! was there before.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Action, App, Bounds, ClipboardItem, ClipboardKind, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Instant, KeyBinding, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, ScrollEvent, SharedString, Subscription, Task, UTF16Selection, Window, actions, point, px, size,
};
use unicode_segmentation::UnicodeSegmentation;

use super::caret;
use super::draft::{Draft, Kind, Pill, Selection};
use super::ime;
use super::lines::{Ink, Lines};
use super::lit::Lit;
use super::refusal::{LONGEST_TEXT, Refusal};
use crate::label::Face;
use crate::motion::{ARRIVE, BOUNCE, LEAVE, Presence, SETTLE, Spring, elapsed};
use crate::scroll::Reel;
use crate::theme::Theme;

actions!(
    field,
    [
        Cut,
        Copy,
        Paste,
        Undo,
        Redo,
        SelectAll,
        /// The menu key.
        OpenMenu,
        /// Puts back the pill that is being carried.
        PutBack
    ]
);

/// Moves the caret, or stretches the selection.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = field, no_json)]
pub(super) struct Go {
    to: To,
    select: bool,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = field, no_json)]
pub(super) struct Erase(To);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = field, no_json)]
pub(super) struct Enter {
    shift: bool,
    ctrl: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum To {
    Before,
    After,
    WordBefore,
    WordAfter,
    RowStart,
    RowEnd,
    Up,
    Down,
    PageUp,
    PageDown,
    ParagraphUp,
    ParagraphDown,
    Start,
    End,
}

/// The keys of every field. Those that only mean something with several lines are left alone in one
/// of a single line, where whatever holds it may want them.
pub(crate) fn bind(cx: &mut App) {
    const FIELD: Option<&str> = Some("Field");
    const LINES: Option<&str> = Some("Field && lines");
    let moves = [
        ("left", "shift-left", To::Before, FIELD),
        ("right", "shift-right", To::After, FIELD),
        ("ctrl-left", "shift-ctrl-left", To::WordBefore, FIELD),
        ("ctrl-right", "shift-ctrl-right", To::WordAfter, FIELD),
        ("home", "shift-home", To::RowStart, FIELD),
        ("end", "shift-end", To::RowEnd, FIELD),
        ("ctrl-home", "shift-ctrl-home", To::Start, FIELD),
        ("ctrl-end", "shift-ctrl-end", To::End, FIELD),
        ("up", "shift-up", To::Up, LINES),
        ("down", "shift-down", To::Down, LINES),
        ("pageup", "shift-pageup", To::PageUp, LINES),
        ("pagedown", "shift-pagedown", To::PageDown, LINES),
        ("ctrl-up", "shift-ctrl-up", To::ParagraphUp, LINES),
        ("ctrl-down", "shift-ctrl-down", To::ParagraphDown, LINES),
    ];
    cx.bind_keys(moves.into_iter().flat_map(|(key, stretched, to, at)| {
        [KeyBinding::new(key, Go { to, select: false }, at), KeyBinding::new(stretched, Go { to, select: true }, at)]
    }));
    cx.bind_keys([
        KeyBinding::new("backspace", Erase(To::Before), FIELD),
        KeyBinding::new("shift-backspace", Erase(To::Before), FIELD),
        KeyBinding::new("delete", Erase(To::After), FIELD),
        KeyBinding::new("ctrl-backspace", Erase(To::WordBefore), FIELD),
        KeyBinding::new("ctrl-delete", Erase(To::WordAfter), FIELD),
        KeyBinding::new("enter", Enter { shift: false, ctrl: false }, FIELD),
        KeyBinding::new("shift-enter", Enter { shift: true, ctrl: false }, FIELD),
        KeyBinding::new("ctrl-enter", Enter { shift: false, ctrl: true }, FIELD),
        // Of several keys for one thing, the last is the one a menu shows.
        KeyBinding::new("shift-delete", Cut, FIELD),
        KeyBinding::new("ctrl-x", Cut, FIELD),
        KeyBinding::new("ctrl-insert", Copy, FIELD),
        KeyBinding::new("ctrl-c", Copy, FIELD),
        KeyBinding::new("shift-insert", Paste, FIELD),
        KeyBinding::new("ctrl-v", Paste, FIELD),
        KeyBinding::new("alt-backspace", Undo, FIELD),
        KeyBinding::new("ctrl-z", Undo, FIELD),
        KeyBinding::new("ctrl-shift-z", Redo, FIELD),
        KeyBinding::new("ctrl-y", Redo, FIELD),
        KeyBinding::new("ctrl-a", SelectAll, FIELD),
        KeyBinding::new("menu", OpenMenu, FIELD),
        KeyBinding::new("shift-f10", OpenMenu, FIELD),
        KeyBinding::new("escape", PutBack, Some("Field && carrying")),
    ]);
}

/// What a field tells whoever owns it.
#[derive(Clone, PartialEq, Debug)]
pub enum FieldEvent {
    /// The text is another, by whatever hand but [`Editor::set_text`].
    Changed,
    /// Enter, where it does not break the line.
    Enter { shift: bool, ctrl: bool },
    /// A pill was clicked, or Enter pressed with it selected. Its chip is at `bounds`, in the window.
    PillPressed { range: Range<usize>, bounds: Bounds<Pixels> },
    /// The right button or the menu key: a menu belongs at `at`, in the window. What is selected
    /// stays in sight until the field has the keyboard again or [`Editor::menu_closed`].
    Menu { at: Point<Pixels> },
}

/// How much is taken at a time while a selection is dragged.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Letter,
    Word,
    Paragraph,
}

/// What the pointer is in the middle of.
#[derive(Clone, PartialEq)]
enum Hand {
    Empty,
    /// Selecting, from what the first click took.
    Selecting { unit: Unit, first: Range<usize> },
    /// Pressing the pill that starts there. Far enough from `from` it is carried.
    Pressing { pill: usize, from: Point<Pixels> },
    /// Carrying it, held by the point `grip` of its chip, to wherever `to` is.
    Carrying { pill: usize, grip: Point<Pixels>, to: Option<usize> },
}

/// Whether it is the field Narrator is told of, or the line that is lit in the list under it.
#[derive(Clone, PartialEq)]
enum Lead {
    /// The keyboard has just come: first of all it hears where it is.
    Fresh,
    /// With this text and this line, and not until either is another.
    Field(usize, Lit),
    Line,
}

/// A pill let go, on its way from the pointer to its place.
struct Landing {
    pill: usize,
    from: Point<Pixels>,
    way: Spring,
}

/// How far a pill is pulled before it comes away.
const PULL: f32 = 4.0;
/// How much faster the text runs the further past the edge the pointer is, and how fast at most, in
/// pixels a second.
const RUN: f32 = 12.0;
const RUN_MOST: f32 = 1600.0;
/// Between the caret and the edge of the page it is kept in sight of.
const PAGE_MARGIN: Pixels = px(12.0);
/// The room kept for the caret at the end of a row, at any scale.
const CARET: Pixels = px(2.0);
/// In a line that goes on past an edge, how near to it the caret gets.
pub(super) const FADE: Pixels = px(20.0);

/// What the lines were shaped for.
#[derive(Clone, PartialEq)]
struct Shaped {
    revision: usize,
    wrap: Option<Pixels>,
    ink: Ink,
    scale: f32,
}

pub struct Editor {
    pub(super) focus: FocusHandle,
    pub(super) draft: Draft,
    pub(super) face: Face,
    /// Several lines.
    pub(super) several: bool,
    pub(super) enter_breaks: bool,
    /// The page to scroll for the caret to be seen, for a field that is not scrolled itself.
    pub(super) page: Option<ScrollHandle>,

    /// The caret is at the end of a row, not at the start of the next, where the two are one place.
    up: bool,
    /// Where Up and Down are heading, across shorter rows on the way.
    column: Option<Pixels>,
    pub(super) caret_on: bool,
    blink: Option<Task<()>>,

    /// What the last change typed.
    typed: Option<String>,
    revision: usize,
    lines: Option<(Shaped, Rc<Lines>)>,
    /// The width its rows were counted for.
    measured: Pixels,
    /// Where the text was drawn last.
    pub(super) view: Bounds<Pixels>,
    /// How far a single line is scrolled, and how far it can be.
    across: Pixels,
    most_across: Pixels,
    /// The same of several, which their bar moves too.
    pub(super) reel: Reel,
    /// The caret has moved, and has to be seen.
    reveal: bool,
    /// The window went away with the keyboard in here.
    away: bool,
    lead: Lead,

    hand: Hand,
    pointer: Point<Pixels>,
    ran: Option<Instant>,
    landing: Option<Landing>,
    /// The pill under the pointer.
    pub(super) over: Presence<usize>,
    /// The pills that have just come, on their way to their size.
    pub(super) pop: Spring,
    /// Whoever has the field opens a menu when it asks for one ([`Editor::with_menu`]).
    has_menu: bool,
    /// A menu of the field's is open, and has the keyboard.
    menu: bool,

    /// That a text was too long to be put in, said for a while.
    pub(super) refusal: Refusal,

    /// How much of the box's hover and of its focus there is to see.
    pub(super) hover: Spring,
    pub(super) lit: Spring,

    _focus: [Subscription; 2],
}

impl EventEmitter<FieldEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// For the view that owns it.
impl Editor {
    /// Of one line. Enter is told to the owner.
    pub fn line(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(false, window, cx)
    }

    /// Of several lines. Enter and Shift + Enter break the line, Ctrl + Enter is told to the owner.
    pub fn area(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(true, window, cx)
    }

    /// Tells the owner of Enter too, and leaves only Shift + Enter to break the line.
    pub fn enter_is_told(mut self) -> Self {
        self.enter_breaks = false;
        self
    }

    /// What in the text is shown as a pill. Asked again after every change, so it has to be quick.
    pub fn with_pills(mut self, read: impl Fn(&str) -> Vec<Pill> + 'static) -> Self {
        self.draft.read_with(Rc::new(read));
        self
    }

    /// [`FieldEvent::Menu`] will be answered with a menu, and [`Editor::menu_closed`] will be told.
    pub fn with_menu(mut self) -> Self {
        self.has_menu = true;
        self
    }

    pub fn with_text(mut self, text: &str) -> Self {
        self.draft.reset(self.clean(text));
        self
    }

    fn new(several: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        // Back from another window or from its own menu, the text is where it was left.
        let gained = cx.on_focus(&focus, window, |field, window, cx| {
            if !std::mem::take(&mut field.away) && !field.menu {
                (field.reveal, field.lead) = (true, Lead::Fresh);
            }
            field.wake(window, cx);
        });
        // Of the window too: a caret that nobody can type at does not blink.
        let lost = cx.on_blur(&focus, window, |field, window, cx| {
            field.blink = None;
            field.refusal.over();
            field.put_back(cx);
            field.away = field.focus.is_focused(window);
            if !field.away && field.draft.marked().is_some() {
                field.draft.unmark();
                field.revision += 1;
                ime::forget(window, cx);
            }
            // This is said in the middle of a frame, when nobody would be told of a change.
            cx.defer_in(window, |_, _, cx| cx.notify());
        });
        Self {
            focus,
            draft: Draft::default(),
            face: Face::BODY,
            several,
            enter_breaks: several,
            page: None,
            up: false,
            column: None,
            caret_on: false,
            blink: None,
            typed: None,
            revision: 0,
            lines: None,
            measured: px(0.0),
            view: Bounds::default(),
            across: px(0.0),
            most_across: px(0.0),
            reel: Reel::default(),
            reveal: false,
            away: false,
            lead: Lead::Fresh,
            hand: Hand::Empty,
            pointer: Point::default(),
            ran: None,
            landing: None,
            over: Presence::default(),
            pop: Spring::phase(1.0),
            has_menu: false,
            menu: false,
            refusal: Refusal::default(),
            hover: Spring::phase(0.0),
            lit: Spring::phase(0.0),
            _focus: [gained, lost],
        }
    }

    /// The whole text, the markers of the pills included.
    pub fn text(&self) -> &str {
        self.draft.text()
    }

    /// What the last change typed: a letter of the keyboard, or what an IME settled on. `None` if it was
    /// made in any other way.
    pub fn typed(&self) -> Option<&str> {
        self.typed.as_deref()
    }

    /// Another text altogether: nothing to undo, the caret at its end, and nobody is told.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.draft.reset(self.clean(text));
        self.pop.jump(1.0);
        self.over.hide();
        self.is_another();
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// In bytes. Empty where the caret is.
    pub fn selection(&self) -> Range<usize> {
        self.draft.selection().range()
    }

    /// Selects from the start of `range` to its end, where the caret goes.
    pub fn select(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(Selection { anchor: range.start, caret: range.end }, false, window, cx);
    }

    pub fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(0..self.text().len(), window, cx);
    }

    /// Puts `text` in the place of a range, with the caret after it. One step to undo.
    pub fn replace(&mut self, range: Range<usize>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.draft.replace(range, &self.clean(text), Kind::Whole);
        self.changed(changed, window, cx);
    }

    /// Changes several ranges, first to last, while the user writes somewhere else: a question
    /// renamed. The caret stays where it was, and one after another they are a single step to undo.
    pub fn follow(&mut self, changes: &[(Range<usize>, String)], window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.draft.rewrite(changes, Kind::Following);
        self.changed(changed, window, cx);
    }

    pub fn pills(&self) -> &[Pill] {
        self.draft.pills()
    }

    /// Lights the pill that starts there while its bubble is open. It stays the same one through
    /// every change until it is gone.
    pub fn set_open_pill(&mut self, start: Option<usize>, cx: &mut Context<Self>) {
        self.draft.set_open(start);
        cx.notify();
    }

    /// The pill that is lit, wherever it is by now.
    pub fn open_pill(&self) -> Option<&Pill> {
        self.pills().iter().find(|pill| Some(pill.range.start) == self.draft.open())
    }

    /// Where the chip of the pill that starts there is, in the window.
    pub fn pill_bounds(&mut self, start: usize, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let pill = self.pills().iter().position(|pill| pill.range.start == start)?;
        let chip = self.lines(window, cx).chips().find(|(i, _)| *i == pill)?.1;
        Some(chip + self.origin())
    }

    /// Where what is selected is, or the caret, in the window: the first row of it that can be seen.
    pub fn selection_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let (lines, origin) = (self.lines(window, cx), self.origin());
        let boxes = lines.boxes(&self.selection());
        let boxes = if boxes.is_empty() { vec![self.caret_box(&lines)] } else { boxes };
        boxes.into_iter().map(|area| area + origin).find(|area| area.bottom() > self.view.top() && area.top() < self.view.bottom())
    }

    /// The menu that [`FieldEvent::Menu`] asked for is gone, wherever the keyboard went from it.
    pub fn menu_closed(&mut self, cx: &mut Context<Self>) {
        self.menu = false;
        cx.notify();
    }

    pub fn can_undo(&self) -> bool {
        self.draft.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.draft.can_redo()
    }

    pub fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selection().is_empty() {
            self.copy(cx);
            self.put(self.selection(), "", Kind::Whole, window, cx);
        }
    }

    pub fn copy(&self, cx: &mut App) {
        if !self.selection().is_empty() {
            cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(self.text()[self.selection()].to_owned()));
        }
    }

    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_clipboard(ClipboardKind::Standard).and_then(|item| item.text()) {
            let text = self.admit(&self.selection(), &text, cx).unwrap_or_default();
            if !text.is_empty() {
                self.put(self.selection(), &text, Kind::Whole, window, cx);
            }
        }
    }

    pub fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.can_undo() && self.draft.undo();
        self.changed(changed, window, cx);
    }

    pub fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.can_redo() && self.draft.redo();
        self.changed(changed, window, cx);
    }
}

/// The keyboard.
impl Editor {
    /// The keyboard is here: the caret is lit, and blinks from now on for as long as Windows has it.
    fn wake(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.caret_on, self.blink) = (true, None);
        cx.notify();
        if !self.focus.is_focused(window) {
            return;
        }
        self.menu = false;
        if !window.is_window_active() || !self.draft.selection().is_empty() {
            return;
        }
        let Some((pace, turns)) = caret::blinks() else { return };
        self.blink = Some(cx.spawn(async move |field, cx| {
            for _ in 0..turns {
                cx.background_executor().timer(pace).await;
                let blinked = field.update(cx, |field, cx| {
                    field.caret_on = !field.caret_on;
                    cx.notify();
                });
                if blinked.is_err() {
                    return;
                }
            }
        }));
    }

    fn select_to(&mut self, selection: Selection, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.select(selection);
        (self.up, self.column, self.reveal) = (up, None, true);
        window.notify_text_selection_changed(&self.focus);
        self.wake(window, cx);
    }

    /// The text is another: whatever was known of the places in the old one is over, and so is what
    /// the pointer was doing to it.
    fn is_another(&mut self) {
        self.revision += 1;
        (self.up, self.column, self.reveal) = (false, None, true);
        (self.hand, self.landing) = (Hand::Empty, None);
    }

    /// After whatever may have changed the text.
    fn changed(&mut self, changed: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !changed {
            return;
        }
        self.typed = None;
        self.refusal.over();
        self.is_another();
        if self.draft.arrived().is_empty() {
            self.pop.jump(1.0);
        } else {
            self.pop.jump(0.0);
            self.pop.to(1.0, BOUNCE);
        }
        window.notify_text_input_changed(&self.focus);
        self.wake(window, cx);
        cx.emit(FieldEvent::Changed);
    }

    /// A change by whoever is at the keyboard, which a field that is only read does not take.
    fn put(&mut self, range: Range<usize>, text: &str, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.draft.replace(range, text, kind);
        self.changed(changed, window, cx);
    }

    /// A text from outside, cleaned, to go in the place of `range`. `None` if the field would then hold
    /// more than fits, which it says.
    fn admit(&mut self, range: &Range<usize>, text: &str, cx: &mut Context<Self>) -> Option<String> {
        if self.text().len() - range.len() + text.len() <= LONGEST_TEXT {
            return Some(self.clean(text));
        }
        self.refusal.say(cx);
        cx.notify();
        None
    }

    /// What a text from outside is here: line breaks of one kind, or none in a single line, and no
    /// signs that cannot be seen.
    fn clean(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n").replace(['\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'], "\n");
        let text = if self.several {
            text
        } else {
            let lines: Vec<&str> = text.trim_matches('\n').split('\n').filter(|line| !line.is_empty()).collect();
            lines.join(" ").replace('\t', " ")
        };
        text.replace(|sign: char| sign.is_control() && !matches!(sign, '\n' | '\t'), "")
    }

    /// The whole text, from Narrator or whatever speaks for the user.
    pub(super) fn dictate(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let all = 0..self.text().len();
        if let Some(text) = self.admit(&all, text, cx) {
            self.put(all, &text, Kind::Whole, window, cx);
        }
    }

    pub(super) fn go(&mut self, go: &Go, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.draft.selection();
        let column = self.column;
        let ((at, up), column) = match go.to {
            To::Before if !go.select && !selection.is_empty() => ((selection.range().start, false), None),
            To::After if !go.select && !selection.is_empty() => ((selection.range().end, false), None),
            To::Up | To::Down | To::PageUp | To::PageDown => {
                let lines = self.lines(window, cx);
                let column = column.unwrap_or_else(|| lines.point_of(selection.caret, self.up).x);
                (self.rows_away(go.to, &lines, column), Some(column))
            }
            to => (self.place(to, window, cx), None),
        };
        self.select_to(Selection { anchor: if go.select { selection.anchor } else { at }, caret: at }, up, window, cx);
        self.column = column;
    }

    fn rows_away(&self, to: To, lines: &Lines, column: Pixels) -> (usize, bool) {
        let caret = self.draft.selection().caret;
        let row = lines.row_of(caret, self.up);
        let page = ((self.view.size.height / lines.ink.row) as usize).saturating_sub(1).max(1);
        let target = match to {
            To::Up => row.saturating_sub(1),
            To::Down => row + 1,
            To::PageUp => row.saturating_sub(page),
            _ => row + page,
        };
        let target = target.min(lines.rows.len() - 1);
        if target == row { (caret, self.up) } else { self.nearest_in(lines, target, column) }
    }

    /// The place in a row nearest to `x`, between two letters.
    fn nearest_in(&self, lines: &Lines, row: usize, x: Pixels) -> (usize, bool) {
        let (at, up) = lines.nearest_in(row, x);
        (self.draft.letter(at), up)
    }

    /// Where a key takes the caret.
    fn place(&mut self, to: To, window: &mut Window, cx: &mut App) -> (usize, bool) {
        let (draft, caret) = (&self.draft, self.draft.selection().caret);
        let paragraph = draft.paragraph(caret);
        let at = match to {
            To::Before => draft.before(caret),
            To::After => draft.after(caret),
            To::WordBefore => draft.word_before(caret),
            To::WordAfter => draft.word_after(caret),
            To::ParagraphUp if paragraph.start == caret && caret > 0 => draft.paragraph(caret - 1).start,
            To::ParagraphUp => paragraph.start,
            To::ParagraphDown => (paragraph.end + 1).min(draft.text().len()),
            To::Start => 0,
            To::End => draft.text().len(),
            // Of the row as it is seen, not of the paragraph.
            To::RowStart | To::RowEnd | To::Up | To::Down | To::PageUp | To::PageDown => {
                let lines = self.lines(window, cx);
                let row = lines.row_of(caret, self.up);
                return self.nearest_in(&lines, row, if to == To::RowEnd { Pixels::MAX } else { px(0.0) });
            }
        };
        (at, false)
    }

    pub(super) fn erase(&mut self, erase: &Erase, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.draft.selection();
        let range = if selection.is_empty() {
            let to = match erase.0 {
                To::Before => self.draft.erased_before(selection.caret),
                to => self.place(to, window, cx).0,
            };
            to.min(selection.caret)..to.max(selection.caret)
        } else {
            selection.range()
        };
        if !range.is_empty() {
            self.put(range, "", Kind::Erasing, window, cx);
        }
    }

    pub(super) fn enter(&mut self, key: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        let Enter { shift, ctrl } = *key;
        if let Some(pill) = self.draft.picked().filter(|_| !shift && !ctrl) {
            self.press_pill(pill.range.start, window, cx);
        } else if self.several && !ctrl && (shift || self.enter_breaks) {
            self.put(self.selection(), "\n", Kind::Whole, window, cx);
        } else {
            cx.emit(FieldEvent::Enter { shift, ctrl });
        }
    }

    fn press_pill(&mut self, start: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bounds) = self.pill_bounds(start, window, cx)
            && let Some(pill) = self.pills().iter().find(|pill| pill.range.start == start)
        {
            cx.emit(FieldEvent::PillPressed { range: pill.range.clone(), bounds });
        }
    }

    /// The menu key: under the caret, or under what is selected.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let under = self.selection_bounds(window, cx).unwrap_or(self.view);
        self.menu = self.has_menu;
        cx.emit(FieldEvent::Menu { at: under.bottom_left() });
    }
}

/// Where things are.
impl Editor {
    fn ink(&self, window: &Window, cx: &App) -> Ink {
        let (p, face) = (Theme::of(cx).palette, self.face);
        Ink {
            font: face.font(cx),
            size: face.size(cx),
            row: window.pixel_snap(face.line_height(cx)),
            lift: face.lift(window, cx),
            text: p.text,
            pill: p.accent_text,
        }
    }

    /// The text as it is now, for the width it was drawn in last.
    pub(super) fn lines(&mut self, window: &Window, cx: &App) -> Rc<Lines> {
        self.lines_within(self.view.size.width, window, cx)
    }

    /// How many rows there are for a width that is not settled yet.
    pub(super) fn measure(&mut self, width: Pixels, window: &Window, cx: &App) -> Rc<Lines> {
        let scale = window.scale_factor();
        self.measured = px((f32::from(width) * scale + 0.01).floor() / scale);
        self.lines_within(self.measured, window, cx)
    }

    /// The text for a width, shaped again only if anything of it has changed.
    fn lines_within(&mut self, width: Pixels, window: &Window, cx: &App) -> Rc<Lines> {
        let wrap = (self.several && width > px(0.0)).then_some(width - CARET);
        let wanted = Shaped { revision: self.revision, wrap, ink: self.ink(window, cx), scale: window.scale_factor() };
        let before = self.lines.as_ref();
        if let Some((_, lines)) = before.filter(|(shaped, _)| *shaped == wanted) {
            return lines.clone();
        }
        // Of another text for the same room, some of it is the same.
        let same = |shaped: &Shaped| Shaped { revision: shaped.revision, ..wanted.clone() } == *shaped;
        let before = before.filter(|(shaped, _)| same(shaped)).map(|(_, lines)| &**lines);
        let lines = Rc::new(Lines::shape(self.draft.text(), self.draft.pills(), wanted.ink.clone(), wrap, before, window));
        self.lines = Some((wanted, lines.clone()));
        lines
    }

    /// The top left of the text in the window, wherever it is scrolled to.
    pub(super) fn origin(&self) -> Point<Pixels> {
        self.view.origin - self.scroll()
    }

    pub(super) fn scroll(&self) -> Point<Pixels> {
        point(self.across, self.reel.top())
    }

    /// As far as there is text, and whether it was any way at all.
    fn scroll_to(&mut self, to: Point<Pixels>) -> bool {
        let from = self.scroll();
        self.across = to.x.clamp(px(0.0), self.most_across);
        self.reel.go(to.y);
        self.scroll() != from
    }

    /// The caret, from the top left of the text. Past the edge, where spaces hang, it waits at it.
    pub(super) fn caret_box(&self, lines: &Lines) -> Bounds<Pixels> {
        let mut at = lines.point_of(self.draft.selection().caret, self.up);
        if self.several {
            at.x = at.x.min(self.view.size.width - CARET).max(px(0.0));
        }
        Bounds::new(at, size(CARET, lines.ink.row))
    }

    /// Takes note of where the text is drawn, and leaves the caret in sight.
    pub(super) fn settle_in(&mut self, mut view: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Rc<Lines> {
        // Where the edges fall makes it a device pixel wider at times, and the rows are counted already.
        if f32::from((view.size.width - self.measured).abs()) * window.scale_factor() < 1.5 {
            view.size.width = self.measured;
        }
        self.reveal |= view.size.width != self.view.size.width;
        self.view = view;
        let lines = self.lines(window, cx);
        let held = self.is_held(window);
        self.reel.fit(lines.height(), view.size.height, lines.ink.row);
        self.most_across = if self.several { px(0.0) } else { (lines.width + CARET - view.size.width).max(px(0.0)) };
        // A line nobody is writing in is read from its beginning.
        self.across = if held { self.across.min(self.most_across) } else { px(0.0) };
        self.run_on(window, cx);
        if std::mem::take(&mut self.reveal) && held {
            let caret = self.caret_box(&lines);
            let from = self.scroll();
            let x = from.x.min(caret.left() - FADE).max(caret.right() + FADE - view.size.width);
            let y = from.y.min(caret.top()).max(caret.bottom() - view.size.height);
            self.scroll_to(window.pixel_snap_point(point(x, y)));
            self.show_on_page(caret + self.origin(), window);
        }
        lines
    }

    fn show_on_page(&self, caret: Bounds<Pixels>, window: &Window) {
        let Some(page) = &self.page else { return };
        let (seen, caret) = (page.bounds(), caret.dilate(PAGE_MARGIN));
        let off = if caret.bottom() > seen.bottom() { seen.bottom() - caret.bottom() } else { (seen.top() - caret.top()).max(px(0.0)) };
        if off != px(0.0) {
            // It is drawn already where it was: the next frame has it where it goes.
            page.set_offset(page.offset() + point(px(0.0), off));
            window.request_animation_frame();
        }
    }
}

/// The pointer.
impl Editor {
    /// The place in the text under a point of the window.
    fn under(&mut self, p: Point<Pixels>, window: &Window, cx: &App) -> (usize, bool) {
        let (at, up) = self.lines(window, cx).nearest(p - self.origin());
        (self.draft.letter(at), up)
    }

    fn chip_under(&mut self, p: Point<Pixels>, window: &Window, cx: &App) -> Option<usize> {
        let seen = self.view.contains(&p);
        let chip = seen.then(|| self.lines(window, cx).chip_at(p - self.origin())).flatten()?;
        Some(self.pills().get(chip)?.range.start)
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (at, up) = self.under(event.position, window, cx);
        let pill = self.chip_under(event.position, window, cx);
        self.pointer = event.position;
        self.landing = None;
        self.focus(window, cx);
        window.prevent_default();
        let unit = match event.click_count {
            0 | 1 => Unit::Letter,
            2 => Unit::Word,
            _ => Unit::Paragraph,
        };
        self.hand = match pill {
            Some(pill) if unit == Unit::Letter && !event.modifiers.shift => Hand::Pressing { pill, from: event.position },
            _ if unit == Unit::Letter && event.modifiers.shift => {
                let anchor = self.draft.selection().anchor;
                Hand::Selecting { unit, first: anchor..anchor }
            }
            // The pointer in a chip is nearest to one of its sides, and there the word may be another.
            Some(pill) if unit == Unit::Word => Hand::Selecting { unit, first: self.draft.word(pill) },
            _ => Hand::Selecting { unit, first: self.unit_at(unit, at) },
        };
        match self.hand.clone() {
            Hand::Selecting { first, .. } if unit != Unit::Letter => self.select_to(Selection { anchor: first.start, caret: first.end }, false, window, cx),
            Hand::Selecting { first, .. } => self.select_to(Selection { anchor: first.start, caret: at }, up, window, cx),
            _ => self.select_to(Selection::at(at), up, window, cx),
        }
    }

    fn unit_at(&self, unit: Unit, at: usize) -> Range<usize> {
        match unit {
            Unit::Letter => at..at,
            Unit::Word => self.draft.word(at),
            Unit::Paragraph => self.draft.paragraph(at),
        }
    }

    /// The right button keeps what is selected if it is pressed on it, and else puts the caret there,
    /// or takes the pill.
    pub(super) fn press_right(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ((at, up), pill) = (self.under(event.position, window, cx), self.chip_under(event.position, window, cx));
        self.focus(window, cx);
        window.prevent_default();
        let selected = self.selection();
        let kept = !selected.is_empty() && self.lines(window, cx).boxes(&selected).iter().any(|area| (*area + self.origin()).contains(&event.position));
        match pill.and_then(|start| self.pills().iter().find(|pill| pill.range.start == start)) {
            _ if kept => {}
            Some(pill) => self.select(pill.range.clone(), window, cx),
            None => self.select_to(Selection::at(at), up, window, cx),
        }
    }

    pub(super) fn let_go_right(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        self.menu = self.has_menu;
        cx.emit(FieldEvent::Menu { at: event.position });
    }

    /// The pointer goes over the text without doing anything to it.
    pub(super) fn pass_over(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let chip = self.chip_under(event.position, window, cx).filter(|_| self.hand == Hand::Empty);
        if chip != self.over.content().copied().filter(|_| self.over.is_shown()) {
            match chip {
                Some(chip) => self.over.show(chip),
                None => self.over.hide(),
            }
            cx.notify();
        }
    }

    pub(super) fn is_carrying(&self) -> bool {
        matches!(self.hand, Hand::Carrying { .. })
    }

    pub(super) fn is_busy(&self) -> bool {
        self.hand != Hand::Empty
    }

    /// The pointer moves with the button held, inside the field or out of it.
    pub(super) fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Let go where the window could not hear it.
        if !event.dragging() {
            self.put_back(cx);
            return;
        }
        self.pointer = event.position;
        if let Hand::Pressing { pill, from } = self.hand
            && (event.position - from).magnitude() > f64::from(PULL)
            && let Some(chip) = self.pill_bounds(pill, window, cx)
        {
            self.over.hide();
            self.hand = Hand::Carrying { pill, grip: from - chip.origin, to: None };
        }
        self.reach(window, cx);
        cx.notify();
    }

    /// Takes the selection, or the pill, to where the pointer is, or to the edge nearest to it.
    fn reach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (view, p) = (self.view, self.pointer);
        let edge = point(p.x.clamp(view.left(), view.right()), if self.several { p.y.clamp(view.top(), view.bottom() - px(1.0)) } else { view.center().y });
        let (at, up) = self.under(edge, window, cx);
        match self.hand.clone() {
            Hand::Selecting { unit, first } => {
                let here = self.unit_at(unit, at);
                let selection = if at < first.start {
                    Selection { anchor: first.end, caret: here.start }
                } else {
                    Selection { anchor: first.start, caret: here.end.max(first.end) }
                };
                if (selection, up) != (self.draft.selection(), self.up) {
                    self.select_to(selection, up && unit == Unit::Letter, window, cx);
                    // The pointer decides what is seen.
                    self.reveal = false;
                }
            }
            Hand::Carrying { pill, grip, .. } => {
                let own = self.pills().iter().find(|own| own.range.start == pill).map(|own| own.range.clone());
                let to = own.filter(|own| !(own.start..=own.end).contains(&at)).map(|_| at);
                self.hand = Hand::Carrying { pill, grip, to };
            }
            _ => {}
        }
    }

    /// While the pointer is held past an edge the text runs under it, faster the further it is. Where
    /// the whole field is in sight, it is the page that runs.
    fn run_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.page.clone().filter(|_| self.reel.most() == px(0.0));
        let seen = page.as_ref().map_or(self.view, ScrollHandle::bounds);
        let past = |p: Pixels, from: Pixels, to: Pixels| if p < from { p - from } else { (p - to).max(px(0.0)) };
        let off = if !matches!(self.hand, Hand::Selecting { .. } | Hand::Carrying { .. }) {
            Point::default()
        } else if self.several {
            point(px(0.0), past(self.pointer.y, seen.top(), seen.bottom()))
        } else {
            point(past(self.pointer.x, self.view.left(), self.view.right()), px(0.0))
        };
        if off == Point::default() {
            self.ran = None;
            return;
        }
        let now = cx.background_executor().now();
        let time = elapsed(self.ran.replace(now), now);
        let run = off.map(|off| px(off.signum() * (f32::from(off.abs()) * RUN).min(RUN_MOST) * time));
        let moved = if let Some(page) = page {
            let (from, most) = (page.offset(), page.max_offset().y);
            page.set_offset(point(from.x, (from.y - run.y).clamp(-most, px(0.0))));
            page.offset() != from
        } else {
            self.scroll_to(self.scroll() + run)
        };
        if moved {
            self.reach(window, cx);
            window.request_animation_frame();
        }
    }

    pub(super) fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.hand, Hand::Empty) {
            Hand::Pressing { pill, .. } => self.press_pill(pill, window, cx),
            Hand::Carrying { pill, grip, to } => {
                let from = self.pointer - grip;
                let carried = self.pills().iter().find(|carried| carried.range.start == pill).map(|carried| carried.range.clone());
                let mut place = pill;
                if let (Some(to), Some(carried)) = (to, carried) {
                    let length = carried.len();
                    let changed = self.draft.carry(carried, to);
                    self.changed(changed, window, cx);
                    place = self.draft.selection().caret - length;
                }
                self.land(place, from);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Back to where it was, whatever was being carried.
    pub(super) fn put_back(&mut self, cx: &mut Context<Self>) {
        if let Hand::Carrying { pill, grip, .. } = std::mem::replace(&mut self.hand, Hand::Empty) {
            self.land(pill, self.pointer - grip);
        }
        cx.notify();
    }

    fn land(&mut self, pill: usize, from: Point<Pixels>) {
        let mut way = Spring::phase(0.0);
        way.to(1.0, SETTLE);
        self.landing = Some(Landing { pill, from, way });
    }

    /// Goes at once where the wheel says. The way there, and where it stops, are the bar's.
    pub(super) fn scroll_by(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.lines(window, cx).ink.row;
        if self.scroll_to(self.scroll() - event.delta.pixel_delta(row, self.view.size)) {
            // What is only a line has no bar to stop it from going on to the page.
            if !self.several {
                cx.stop_propagation();
            }
            cx.notify();
        }
    }

    // ---- What is drawn of it ----

    /// What the field shows of its selection: while it has the keyboard, or a menu of its own has.
    pub(super) fn shown_selection(&self, window: &Window) -> Range<usize> {
        if self.is_held(window) { self.selection() } else { 0..0 }
    }

    pub(super) fn shows_caret(&self, window: &Window) -> bool {
        let here = self.focus.is_focused(window) && window.is_window_active();
        here && self.caret_on && self.selection().is_empty() && !self.is_carrying()
    }

    /// Where the pill being carried would go.
    pub(super) fn drop_at(&self) -> Option<usize> {
        if let Hand::Carrying { to, .. } = self.hand { to } else { None }
    }

    /// Whether a line goes on past its left edge, and past its right one.
    pub(super) fn goes_on(&self) -> (bool, bool) {
        // What is left by rounding to device pixels is not text.
        (self.across >= px(1.0), self.most_across - self.across >= px(1.0))
    }

    /// The pill that is out of its place, and whether it is in the hand still.
    pub(super) fn away(&self) -> Option<(usize, bool)> {
        match (&self.hand, &self.landing) {
            (Hand::Carrying { pill, .. }, _) => Some((*pill, true)),
            (_, Some(landing)) => Some((landing.pill, false)),
            _ => None,
        }
    }

    /// The pill that is out of its place: the words on it, where its chip is in this frame, from the
    /// top left of the field's room, and how far it is lifted.
    pub(super) fn flying(&mut self, window: &mut Window, cx: &mut App) -> Option<(SharedString, Bounds<Pixels>, f32)> {
        let (start, _) = self.away()?;
        let index = self.pills().iter().position(|pill| pill.range.start == start);
        let (lines, origin, corner) = (self.lines(window, cx), self.origin(), self.view.origin);
        let home = index.and_then(|index| lines.words_on(index));
        let Some((words, home)) = home else {
            (self.hand, self.landing) = (Hand::Empty, None);
            return None;
        };
        let at = |at: Point<Pixels>| Bounds::new(at - corner, home.size);
        if let Hand::Carrying { grip, .. } = self.hand {
            return Some((words, at(self.pointer - grip), 1.0));
        }
        let landing = self.landing.as_mut()?;
        let way = landing.way.frame(window, cx);
        if landing.way.at_rest() {
            self.landing = None;
            return None;
        }
        let (from, home) = (landing.from, home.origin + origin);
        Some((words, at(from + (home - from) * way), 1.0 - way.clamp(0.0, 1.0)))
    }

    /// How the box wants it, and the page it is on.
    pub(super) fn wear(&mut self, face: Face, page: Option<ScrollHandle>) {
        (self.face, self.page) = (face, page);
    }

    /// Whether it is this line that Narrator is told of by now.
    pub(super) fn leads(&mut self, line: &Lit) -> bool {
        self.lead = match std::mem::replace(&mut self.lead, Lead::Line) {
            Lead::Fresh => Lead::Field(self.revision, line.clone()),
            Lead::Field(revision, first) if revision == self.revision && first == *line => Lead::Field(revision, first),
            _ => Lead::Line,
        };
        self.lead == Lead::Line
    }

    /// The pointer comes over the box, or leaves it.
    pub(super) fn point_at(&mut self, over: bool, cx: &mut Context<Self>) {
        self.hover.to(f32::from(over), if over { ARRIVE } else { LEAVE });
        if !over {
            self.over.hide();
        }
        cx.notify();
    }

    /// Whether what is typed goes here, or will once the menu of the field is closed.
    pub(super) fn is_held(&self, window: &Window) -> bool {
        self.focus.is_focused(window) || self.menu
    }

    /// How much of the box's hover and of its focus there is in this frame.
    pub(super) fn melt(&mut self, window: &Window, cx: &App) -> (f32, f32) {
        let lit = self.is_held(window) && (window.is_window_active() || self.menu);
        self.lit.to(f32::from(lit), if lit { ARRIVE } else { LEAVE });
        (self.hover.frame(window, cx).clamp(0.0, 1.0), self.lit.frame(window, cx).clamp(0.0, 1.0))
    }
}

/// An IME with nothing in hand says so with an empty text: what is selected is not its own.
fn says_nothing(text: &str, range: &Option<Range<usize>>, marked: &Option<Range<usize>>) -> bool {
    text.is_empty() && range.is_none() && marked.is_none()
}

impl EntityInputHandler for Editor {
    fn text_for_range(&mut self, range: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let range = Draft::bytes_of(self.text(), &range);
        actual.replace(self.draft.units_of(&range));
        Some(self.text()[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let selection = self.draft.selection();
        Some(UTF16Selection { range: self.draft.units_of(&selection.range()), reversed: selection.caret < selection.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.draft.marked().map(|marked| self.draft.units_of(marked))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.draft.unmark();
        self.revision += 1;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let marked = self.draft.marked().cloned();
        if says_nothing(text, &range, &marked) {
            return;
        }
        let kind = match &marked {
            Some(_) => Kind::Composing,
            None if text.graphemes(true).count() == 1 => Kind::Typing,
            None => Kind::Whole,
        };
        let range = range.map(|range| Draft::bytes_of(self.text(), &range)).or(marked).unwrap_or(self.selection());
        // A space of its own survives where the breaks of a pasted text do not.
        let text = match kind {
            _ if text == " " => text.to_owned(),
            Kind::Whole => match self.admit(&range, text, cx) {
                Some(text) => text,
                None => return,
            },
            _ => self.clean(text),
        };
        self.put(range, &text, kind, window, cx);
        self.typed = Some(text);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marked = self.draft.marked().cloned();
        if says_nothing(text, &range, &marked) {
            return;
        }
        let range = range.map(|range| Draft::bytes_of(self.text(), &range)).or(marked).unwrap_or(self.selection());
        let changed = self.draft.compose(range, text, selected.map(|selected| Draft::bytes_of(text, &selected)));
        self.changed(changed, window, cx);
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let range = Draft::bytes_of(self.text(), &range);
        let lines = self.lines(window, cx);
        let first = lines.boxes(&range).into_iter().next();
        let area = first.unwrap_or_else(|| Bounds::new(lines.point_of(range.start, false), size(CARET, lines.ink.row)));
        Some(area + self.origin())
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Option<usize> {
        let (at, _) = self.under(p, window, cx);
        Some(self.draft.units_of(&(at..at)).start)
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.select(Draft::bytes_of(self.text(), &range), window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text().encode_utf16().count())
    }
}
