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

//! Putting the expansion where the trigger was found, in the way that place allows, and only while it
//! is still that place.
//!
//! **Not here:** finding the trigger ([`super`]).

use super::super::keyboard::{self, Room};
use super::{AGAIN, Clue, END, Focused, LATE, NEARBY, Place, START, Way, around, find, gone, same, text_of};
use crate::native_insert::Target;
use crate::paste::{Order, Pasted, paste};
use khipu_typing::typed_in;
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::UI::Accessibility::*;

/// How long a page may take to say that the selection changed.
const FROZEN: Duration = Duration::from_millis(150);

/// How long the program has to report the trigger as selected.
const SELECT: Duration = Duration::from_millis(400);

thread_local! {
    /// The last program that did not read a paste, and how many times in a row.
    static DEAF: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    /// The last program that selected something other than it was asked to.
    static CLUMSY: Cell<u32> = const { Cell::new(0) };
}

impl Pasted {
    fn heard(self, pid: u32) -> Self {
        DEAF.with(|deaf| match (self, deaf.get()) {
            (Self::Unread, (last, times)) if last == pid => deaf.set((pid, times + 1)),
            (Self::Unread, _) => deaf.set((pid, 1)),
            _ => deaf.set((0, 0)),
        });
        self
    }
}

/// Short, and with nothing that opens a list of suggestions, closes a bracket or starts a format in
/// some program. Dates and times count.
fn easy_to_type(text: &str) -> bool {
    const SHORT: usize = 40;
    let chars: Vec<char> = text.chars().collect();
    let digit = |at: Option<&char>| at.is_some_and(char::is_ascii_digit);
    chars.len() <= SHORT && chars.first().is_some_and(|c| !c.is_whitespace()) && chars.iter().enumerate().all(|(at, c)| match c {
        ' ' | ',' => true,
        '/' | ':' | '-' | '.' => at > 0 && digit(chars.get(at - 1)) && digit(chars.get(at + 1)),
        c => c.is_alphanumeric() || *c >= '\u{1F300}',
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Selection {
    Waiting,
    Confirmed,
    Abort,
}

// Only the old caret is a legitimate intermediate state in an asynchronous editor.
fn selection_state(exact_range: bool, old_caret: bool, text_matches: impl FnOnce() -> bool) -> Selection {
    if exact_range && text_matches() {
        Selection::Confirmed
    } else if !exact_range && old_caret {
        Selection::Waiting
    } else {
        Selection::Abort
    }
}

/// How an expansion ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::typing_watch) enum Written {
    Selected,
    Erased,
    /// Nothing was touched: the field was no longer the same one.
    Moved,
    No,
}

impl Place {
    /// The keyboard is still where the trigger was found.
    pub fn current(&self, uia: &IUIAutomation) -> bool {
        (0..3).any(|_| {
            Target::capture() == Some(self.target) && match (&self.element, Focused::now(uia, self.target)) {
                (_, Focused::Secret) => false,
                (Some(then), Focused::Element(now, _)) => same(uia, then, &now),
                (None, _) => true,
                // Too busy to answer: ask again.
                (Some(_), Focused::Unknown) => {
                    std::thread::sleep(AGAIN);
                    false
                }
            }
        })
    }

    /// Some pages build their field again with every letter, and it is a new one each time. Only
    /// where the trigger can be read, for it may also be another field.
    pub fn rebuilt(&self, uia: &IUIAutomation, valid: &dyn Fn() -> bool) -> Option<Place> {
        let clue = Clue { typed: &self.typed, ..Clue::default() };
        // The trigger can still be selected there, by the keys meant for the old one. `frozen` lets it
        // go, and then it reads as any other.
        (0..3).find_map(|_| {
            let place = find(uia, clue, &|target| target == self.target, valid)?;
            (!matches!(place.way, Way::Keys(_)) || place.frozen(uia, valid)).then_some(place)
        })
    }

    /// Chromium can go on saying that the trigger is selected, by the keys meant for a field that was
    /// replaced, long after the caret went back. One more selection and back shows whether it is true,
    /// and leaves the caret at the end of the trigger in either case: from there it can be erased.
    fn frozen(&self, uia: &IUIAutomation, valid: &dyn Fn() -> bool) -> bool {
        let selected = || self.around(self.typed.chars().count()).is_some_and(|(selected, _)| selected == self.typed);
        let settles = || (0..FROZEN.as_millis() / AGAIN.as_millis()).any(|_| {
            std::thread::sleep(AGAIN);
            !selected()
        });
        if !selected() || !valid() || !keyboard::send_room(Room::Select(1)) {
            return false;
        }
        let moved = settles();
        keyboard::send_right() && !moved && !settles() && valid() && self.current(uia)
    }

    fn gone(&self) -> bool {
        self.element.as_ref().is_some_and(gone)
    }

    /// Looks for the trigger once more, now that whoever answered has come back to this field.
    // The other side of the answer is the same place handed back; boxing it would serve nobody.
    #[allow(clippy::result_large_err)]
    pub fn again(self, uia: &IUIAutomation, valid: &dyn Fn() -> bool) -> Result<Place, Place> {
        let here = self.current(uia);
        // A page that was loading may have built its field again meanwhile. Another field that only
        // took the keyboard is not that: the first one is still there.
        if !here && !self.gone() {
            return Err(self);
        }
        // Not to be read: the window and the field are all there is to know.
        if here && matches!(self.way, Way::Keys(_)) {
            return Ok(self);
        }
        let Some(now) = find(uia, Clue { typed: &self.typed, ..Clue::default() }, &|_| true, valid) else { return Err(self) };
        if !here {
            let read = now.target == self.target && !matches!(now.way, Way::Keys(_));
            if !read && now.target == self.target && now.frozen(uia, valid) {
                return Ok(now);
            }
            return if read { Ok(now) } else { Err(self) };
        }
        let field = match (&self.element, &now.element) {
            (Some(then), Some(now)) => same(uia, then, now),
            (then, now) => then.is_none() == now.is_none(),
        };
        // The same words further on are another trigger, typed while the questions waited.
        let caret = match (&self.way, &now.way) {
            (Way::Select { caret: then, .. }, Way::Select { caret: now, .. }) =>
                unsafe { then.Compare(now) }.is_ok_and(|same| same.as_bool()),
            (Way::Classic(then, _), Way::Classic(now, _)) => then == now,
            (Way::Arrows(_), Way::Arrows(_)) => true,
            _ => false,
        };
        if field && caret { Ok(now) } else { Err(self) }
    }

    /// Puts `value` where the trigger is. `done` runs as soon as the program has taken it, before
    /// the clipboard is given back.
    pub fn write(&self, uia: &IUIAutomation, value: &str, valid: &dyn Fn() -> bool, done: &dyn Fn()) -> Written {
        if value.is_empty() || value.contains('\0') {
            return Written::No;
        }
        if !self.current(uia) {
            return Written::Moved;
        }
        let valid = || valid() && self.current(uia);
        let value = &self.target.fit(value);
        match &self.way {
            Way::Classic(position, text) => {
                if position.replace(self.target, text, value, valid) { Written::Selected } else { Written::No }
            }
            Way::Keys(times) => self.type_over(uia, Room::Erase(*times), value, &valid, done),
            Way::Arrows(times) => {
                let erase = Room::Erase(self.typed.chars().count());
                match self.select_with_keys(*times, &valid) {
                    Some(true) => {
                        let written = self.type_over(uia, Room::Erase(0), value, &valid, done);
                        if matches!(written, Written::Moved) && Target::capture() == Some(self.target) {
                            // It must not stay selected for the next key.
                            keyboard::send_right();
                            std::thread::sleep(AGAIN);
                        }
                        if written == Written::Erased { Written::Selected } else { written }
                    }
                    Some(false) => self.type_over(uia, erase, value, &valid, done),
                    None => Written::Moved,
                }
            }
            Way::Select { range, caret, text } => match self.select(range, caret, text, &valid) {
                Some(true) => {
                    let ready = || valid() && self.selection_now(range, caret, text) == Some(Selection::Confirmed);
                    if self.typing && easy_to_type(value) {
                        return if ready() && keyboard::send_text(Room::Erase(0), value, &valid) { Written::Selected } else { Written::No };
                    }
                    if self.target.replace_selection(value, &ready, done) {
                        return Written::Selected;
                    }
                    if ready() {
                        // A refused paste must not leave the trigger selected for the next key.
                        let _ = unsafe { caret.Select() };
                    }
                    Written::No
                }
                // It does not select on request, but the trigger is there.
                Some(false) => self.type_over(uia, Room::Erase(text.chars().count()), value, &valid, done),
                None => Written::No,
            },
        }
    }

    /// `Some(true)`: the program reports exactly the trigger as selected. `Some(false)`: it never
    /// selected anything, and the caret is where it was. `None`: something else happened.
    fn select(&self, range: &IUIAutomationTextRange, caret: &IUIAutomationTextRange, text: &str, valid: &dyn Fn() -> bool) -> Option<bool> {
        if !valid() {
            return None;
        }
        if unsafe { range.Select() }.is_err() {
            return Some(false);
        }
        let started = Instant::now();
        while started.elapsed() < SELECT {
            if !valid() {
                return None;
            }
            match self.selection_now(range, caret, text)? {
                Selection::Confirmed => return Some(true),
                Selection::Abort => return None,
                Selection::Waiting => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        // It may still be about to select: put the caret back after it, in that order.
        unsafe { caret.Select() }.ok()?;
        (valid() && self.selection_now(range, caret, text)? == Selection::Waiting).then_some(false)
    }

    /// What the field has selected, and up to `chars` characters before the end of that.
    fn around(&self, chars: usize) -> Option<(String, String)> {
        around(self.element.as_ref()?, chars)
    }

    /// Selects the trigger with the keyboard and sees that it is. `Some(false)`: it is there and has
    /// to be erased. `None`: something else happened.
    ///
    /// Editors that keep their own idea of the selection, such as the one in Teams, put it back
    /// between two keys and end up with one character out of three.
    fn select_with_keys(&self, times: usize, valid: &dyn Fn() -> bool) -> Option<bool> {
        let chars = self.typed.chars().count();
        let there = |text: &str| typed_in(text, &self.typed).is_some();
        let seen = self.around(chars).is_some_and(|(selected, text)| selected.is_empty() && there(&text));
        if !seen || CLUMSY.with(Cell::get) == self.target.pid() {
            return Some(false);
        }
        if !valid() || !keyboard::send_room(Room::Select(times)) {
            return None;
        }
        let whole = |text: &str| typed_in(text, &self.typed).is_some_and(|here| here.len() == text.len());
        let mut selected = String::new();
        let started = Instant::now();
        while started.elapsed() < SELECT {
            if let Some((now, _)) = self.around(chars) {
                if whole(&now) {
                    return Some(true);
                }
                selected = now;
            }
            if !valid() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if !selected.is_empty() {
            CLUMSY.with(|clumsy| clumsy.set(self.target.pid()));
        }
        // Back to the end of the trigger, in that order even if it was only slow.
        if Target::capture() != Some(self.target) || !keyboard::send_right() {
            return None;
        }
        let started = Instant::now();
        while valid() && started.elapsed() < LATE {
            if self.around(chars).is_some_and(|(selected, text)| selected.is_empty() && there(&text)) {
                return Some(false);
            }
            std::thread::sleep(AGAIN);
        }
        None
    }

    fn selection_now(&self, range: &IUIAutomationTextRange, caret: &IUIAutomationTextRange, text: &str) -> Option<Selection> {
        unsafe {
            // Some editors renew their text after a selection: ask the same element again.
            let pattern: IUIAutomationTextPattern = self.element.as_ref()?.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let selection = pattern.GetSelection().ok()?;
            match selection.Length().ok()? {
                0 => return Some(Selection::Waiting),
                1 => {}
                _ => return None,
            }
            let selected = selection.GetElement(0).ok()?;
            let equal = |other: &IUIAutomationTextRange| -> Option<bool> {
                Some(selected.CompareEndpoints(START, other, START).ok()? == 0
                    && selected.CompareEndpoints(END, other, END).ok()? == 0)
            };
            let exact = equal(range)?;
            let waiting = !exact && equal(caret)?;
            Some(selection_state(exact, waiting, || text_of(&selected, 512).is_some_and(|s| s == text)))
        }
    }

    /// Makes room, then pastes. A program that ignores the paste gets the text as keys.
    fn type_over(&self, uia: &IUIAutomation, room: Room, value: &str, valid: &dyn Fn() -> bool, done: &dyn Fn()) -> Written {
        // Enter sends the message in a chat: several lines are only typed where a paste would
        // press Enter just the same.
        let single = !value.contains('\n');
        let Some(chord) = self.target.chord() else {
            return type_text(room, value, valid);
        };
        // No clipboard, nothing to wait for: the keys arrive in order however busy the program is.
        // Word turns a typed emoji into «12»: outside a page they are pasted.
        if self.typing && easy_to_type(value) && (self.target.web() || value.chars().all(|c| c <= '\u{FFFF}')) {
            return type_text(room, value, valid);
        }
        let left = Room::Erase(0);
        // Twice it let a paste go by: not a program that pastes, and waiting again is for nothing.
        if single && DEAF.with(Cell::get) == (self.target.pid(), 2) {
            return type_text(room, value, valid);
        }
        // The end of the text. Looked for only if the document says the trigger right now: one still
        // behind the keys could come to show the same words from before.
        let end = value.trim_end_matches('\n').rsplit('\n').next().unwrap_or_default();
        let from = end.char_indices().rev().nth(7).map_or(0, |(at, _)| at);
        let end = &end[from..];
        // Only over a selection: what is before a trigger already erased can be the same text from the
        // time before.
        let selected = matches!(self.way, Way::Arrows(_)) && room == left;
        let telling = selected && !end.trim().is_empty() && typed_in(end, &self.typed).is_none();
        // Where the page was behind, only a text that was nowhere near counts.
        let new = self.behind.as_ref().is_some_and(|shown| !end.trim().is_empty() && !shown.contains(end));
        let landed = || {
            if !telling && !new { return None; }
            // A page that builds its field again when the text goes in has it in the new one.
            let shows = |element: &IUIAutomationElement| Some(if new {
                around(element, NEARBY)?.1.replace('\u{a0}', " ").contains(end)
            } else {
                typed_in(&around(element, end.chars().count())?.1, end).is_some()
            });
            let here = self.element.as_ref().and_then(shows);
            if here == Some(true) { return here; }
            match Focused::now(uia, self.target) {
                Focused::Element(now, true) => shows(&now).or(here),
                _ => here,
            }
        };
        match paste(Order { text: value, target: self.target, room, chord, valid, done, landed: &landed, typing_on: new }).heard(self.target.pid()) {
            Pasted::Read => Written::Erased,
            Pasted::Refused if !valid() => Written::Moved,
            Pasted::Refused if single => type_text(room, value, valid),
            Pasted::Refused => Written::No,
            // What was selected still is; what was erased is gone.
            Pasted::Unread if single && keyboard::send_text(left, value, valid) => Written::Erased,
            Pasted::Unread if single => Written::No,
            // The trigger is gone and nothing came: at least the trigger comes back.
            Pasted::Unread => {
                let _ = valid() && keyboard::send_text(left, &self.typed, valid);
                Written::No
            }
        }
    }
}

/// Makes room and types. Stopped before the first key, nothing was touched.
fn type_text(room: Room, value: &str, valid: &dyn Fn() -> bool) -> Written {
    let touched = Cell::new(false);
    let sent = keyboard::send_text(room, value, &|| {
        let go = valid();
        touched.set(touched.get() || go);
        go
    });
    match (sent, touched.get()) {
        (true, _) => Written::Erased,
        (false, true) => Written::No,
        (false, false) => Written::Moved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_short_texts_are_typed() {
        for text in ["Listo ñ 🦜", "22/12/2026", "10:30", "Hola, Ana", "2026-12-22 "] {
            assert!(easy_to_type(text), "{text}");
        }
        for text in ["", " a", "a\nb", "f(x)", "@ana", ":D", "- uno", "/giphy", "a.b", "1.", "**a**", &"a".repeat(41)] {
            assert!(!easy_to_type(text), "{text}");
        }
    }

    #[test]
    fn only_the_original_range_counts_even_if_another_selection_has_identical_text() {
        assert_eq!(selection_state(false, false, || unreachable!()), Selection::Abort);
        assert_eq!(selection_state(false, true, || unreachable!()), Selection::Waiting);
        assert_eq!(selection_state(true, false, || false), Selection::Abort);
        assert_eq!(selection_state(true, false, || true), Selection::Confirmed);
    }
}
