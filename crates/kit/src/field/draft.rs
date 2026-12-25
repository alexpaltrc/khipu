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

//! What is in a field and every way of changing it: the text, what is selected, the pills and what
//! undo goes back to. Plain data: it knows no window, no font and no key.
//!
//! The text is always whole and plain, markers included. A pill is a stretch of it that is read as
//! one letter: the caret is never inside one, and nothing touches half of one. Which stretches are
//! pills is read from the text again after every change, so typing, pasting and undoing a marker
//! need nothing special.
//!
//! What undo keeps is what changed, not copies of the text.

use std::ops::Range;
use std::rc::Rc;

use gpui::SharedString;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// A stretch of the text shown as a chip, and the words on it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pill {
    pub range: Range<usize>,
    pub face: SharedString,
}

pub(super) type ReadPills = Rc<dyn Fn(&str) -> Vec<Pill>>;

/// Undo goes no further back than this many steps.
const STEPS: usize = 500;

/// What is selected, from where it began to where the caret is.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Selection {
    pub anchor: usize,
    pub caret: usize,
}

impl Selection {
    pub fn at(caret: usize) -> Self {
        Self { anchor: caret, caret }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.caret
    }
}

/// What kind of change it was: changes of one kind, one after another, are undone together.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Kind {
    /// Letter by letter. Undone a word at a time.
    Typing,
    Erasing,
    /// What an IME is still making up its mind about.
    Composing,
    /// The owner, writing while the user writes somewhere else: a question renamed letter by letter.
    Following,
    /// Always a step of its own.
    Whole,
}

struct Edit {
    at: usize,
    old: String,
    new: String,
}

impl Edit {
    /// Takes in the change that came next, where the two are really one.
    fn absorb(&mut self, next: &Self) -> bool {
        if next.old.is_empty() && next.at == self.at + self.new.len() {
            self.new.push_str(&next.new);
        } else if next.at == self.at && next.old == self.new {
            self.new.clone_from(&next.new);
        } else {
            return false;
        }
        true
    }
}

struct Step {
    kind: Kind,
    edits: Vec<Edit>,
    before: Selection,
    after: Selection,
}

/// What a stretch of text is, to someone moving by words.
#[derive(Clone, Copy, PartialEq)]
enum Token {
    Word,
    Signs,
    Space,
    Break,
    Pill,
}

#[derive(Default)]
pub(super) struct Draft {
    text: String,
    selection: Selection,
    marked: Option<Range<usize>>,
    read: Option<ReadPills>,
    pills: Vec<Pill>,
    /// Where the pill whose bubble is open starts.
    open: Option<usize>,
    /// Where the pills that the last change brought start.
    arrived: Vec<usize>,
    past: Vec<Step>,
    future: Vec<Step>,
    /// The last step is not over: another change of its kind joins it.
    going: bool,
}

impl Draft {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn marked(&self) -> Option<&Range<usize>> {
        self.marked.as_ref()
    }

    pub fn pills(&self) -> &[Pill] {
        &self.pills
    }

    pub fn open(&self) -> Option<usize> {
        self.open
    }

    pub fn arrived(&self) -> &[usize] {
        &self.arrived
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// The text as it is read out: a pill is the words on it.
    pub fn spoken(&self) -> String {
        let (mut out, mut at) = (String::with_capacity(self.text.len()), 0);
        for pill in &self.pills {
            out.push_str(&self.text[at..pill.range.start]);
            out.push_str(&pill.face);
            at = pill.range.end;
        }
        out.push_str(&self.text[at..]);
        out
    }

    pub fn read_with(&mut self, read: ReadPills) {
        self.read = Some(read);
        self.settle();
    }

    /// Starts again with this text and nothing to undo.
    pub fn reset(&mut self, text: String) {
        *self = Self { selection: Selection::at(text.len()), text, read: self.read.take(), ..Self::default() };
        self.settle();
    }

    /// One that the text no longer has is cut to what it has, between letters.
    pub fn select(&mut self, Selection { anchor, caret }: Selection) {
        let [anchor, caret] = [anchor, caret].map(|at| self.letter(at));
        // Never half a pill: the caret goes on to the far side of the one it was heading into.
        let forward = caret >= self.selection.caret;
        let to = self.pill_round(caret).map_or(caret, |pill| if forward { pill.end } else { pill.start });
        let from = self.pill_round(anchor).map_or(anchor, |pill| if to > pill.start { pill.start } else { pill.end });
        self.selection = Selection { anchor: if anchor == caret { to } else { from }, caret: to };
        self.going = false;
    }

    pub fn set_open(&mut self, start: Option<usize>) {
        self.open = start.filter(|start| self.pills.iter().any(|pill| pill.range.start == *start));
    }

    /// Lets what was being composed be, as it is.
    pub fn unmark(&mut self) {
        if self.marked.take().is_some() {
            self.going = false;
            self.settle();
        }
    }

    // ---- Changes ----

    /// Puts `with` in the place of `range`, and of any pill it touches, with the caret after it. Like
    /// every change, it says whether there was any.
    pub fn replace(&mut self, range: Range<usize>, with: &str, kind: Kind) -> bool {
        let range = self.whole(range);
        if range.is_empty() && with.is_empty() {
            return false;
        }
        let before = self.selection;
        self.marked = None;
        let edit = self.splice(range.clone(), with);
        self.selection = Selection::at(range.start + with.len());
        self.record(kind, vec![edit], before);
        true
    }

    /// The same while an IME composes: `with` is marked, and `selected` is where in it the caret is.
    pub fn compose(&mut self, range: Range<usize>, with: &str, selected: Option<Range<usize>>) -> bool {
        let range = self.whole(range);
        if range.is_empty() && with.is_empty() {
            return false;
        }
        let before = self.selection;
        self.going &= self.marked.is_some();
        let edit = self.splice(range.clone(), with);
        self.marked = (!with.is_empty()).then(|| range.start..range.start + with.len());
        let within = selected.unwrap_or(with.len()..with.len());
        self.selection = Selection { anchor: range.start + within.start, caret: range.start + within.end };
        self.record(Kind::Composing, vec![edit], before);
        self.going = self.marked.is_some();
        true
    }

    /// Several changes at once, first to last and apart, with the caret staying beside the words it was
    /// beside.
    pub fn rewrite(&mut self, changes: &[(Range<usize>, String)], kind: Kind) -> bool {
        if changes.is_empty() {
            return false;
        }
        let before = self.selection;
        self.marked = None;
        let edits = changes.iter().rev().map(|(range, with)| self.splice(self.whole(range.clone()), with)).collect();
        self.record(kind, edits, before);
        true
    }

    /// Takes a pill somewhere else, with the caret after it.
    pub fn carry(&mut self, pill: Range<usize>, to: usize) -> bool {
        if (pill.start..=pill.end).contains(&to) {
            return false;
        }
        let (before, marker) = (self.selection, self.text[pill.clone()].to_owned());
        let open = self.open == Some(pill.start);
        let to = if to > pill.end { to - pill.len() } else { to };
        let edits = vec![self.splice(pill, ""), self.splice(to..to, &marker)];
        self.selection = Selection::at(to + marker.len());
        self.record(Kind::Whole, edits, before);
        self.arrived.clear();
        if open {
            self.set_open(Some(to));
        }
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.past.pop() else { return false };
        self.marked = None;
        for edit in step.edits.iter().rev() {
            self.splice(edit.at..edit.at + edit.new.len(), &edit.old);
        }
        self.selection = step.before;
        self.arrive(step.edits.first().map(|edit| edit.at..edit.at + edit.old.len()));
        self.future.push(step);
        self.going = false;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.future.pop() else { return false };
        self.marked = None;
        for edit in &step.edits {
            self.splice(edit.at..edit.at + edit.old.len(), &edit.new);
        }
        self.selection = step.after;
        self.arrive(step.edits.last().map(|edit| edit.at..edit.at + edit.new.len()));
        self.past.push(step);
        self.going = false;
        true
    }

    fn splice(&mut self, range: Range<usize>, with: &str) -> Edit {
        let old = self.text[range.clone()].to_owned();
        self.text.replace_range(range.clone(), with);
        let end = range.start + with.len();
        let carry = |at: usize| {
            if at <= range.start {
                at
            } else if at >= range.end {
                at - range.len() + with.len()
            } else {
                end
            }
        };
        self.selection = Selection { anchor: carry(self.selection.anchor), caret: carry(self.selection.caret) };
        self.open = self.open.map(carry);
        Edit { at: range.start, old, new: with.to_owned() }
    }

    fn record(&mut self, kind: Kind, edits: Vec<Edit>, before: Selection) {
        let last = edits.last().map(|edit| edit.at..edit.at + edit.new.len());
        let new_word = kind == Kind::Typing
            && last.as_ref().is_some_and(|new| self.text[..new.start].ends_with(char::is_whitespace) && !self.text[new.clone()].starts_with(char::is_whitespace));
        self.future.clear();
        match self.past.last_mut() {
            Some(step) if self.going && kind != Kind::Whole && step.kind == kind && step.after == before && !new_word => {
                for edit in edits {
                    if step.edits.last_mut().is_none_or(|last| !last.absorb(&edit)) {
                        step.edits.push(edit);
                    }
                }
                step.after = self.selection;
                // Composed and thought better of.
                if step.edits.iter().all(|edit| edit.old == edit.new) {
                    self.past.pop();
                }
            }
            _ => {
                self.past.push(Step { kind, edits, before, after: self.selection });
                if self.past.len() > STEPS {
                    self.past.remove(0);
                }
            }
        }
        self.going = true;
        self.arrive(last);
    }

    /// Reads the pills again, and notes the ones that came with the text in `new`.
    fn arrive(&mut self, new: Option<Range<usize>>) {
        let had = self.pills.len();
        self.settle();
        self.arrived = match new {
            Some(new) if self.pills.len() > had => {
                self.pills.iter().map(|pill| &pill.range).filter(|pill| pill.start < new.end && new.start < pill.end).map(|pill| pill.start).collect()
            }
            _ => Vec::new(),
        };
    }

    /// Reads the pills from the text, and leaves nothing inside one. What an IME is composing is
    /// never one, or the letters would vanish from under it.
    fn settle(&mut self) {
        self.pills = self.read.as_ref().map(|read| read(&self.text)).unwrap_or_default();
        let (text, marked, mut end) = (&self.text, &self.marked, 0);
        self.pills.retain(|Pill { range, .. }| {
            let sound = range.start >= end && range.start < range.end && text.get(range.clone()).is_some_and(|marker| !marker.contains('\n'));
            let composed = marked.as_ref().is_some_and(|marked| marked.start < range.end && range.start < marked.end);
            if sound {
                end = range.end;
            }
            sound && !composed
        });
        self.arrived.clear();
        self.set_open(self.open);
        let out = |at: usize| self.pill_round(at).map_or(at, |pill| pill.end);
        self.selection = Selection { anchor: out(self.selection.anchor), caret: out(self.selection.caret) };
    }

    // ---- Places ----

    /// The pill that `at` is inside of, not beside.
    pub fn pill_round(&self, at: usize) -> Option<Range<usize>> {
        self.pills.iter().map(|pill| &pill.range).find(|pill| pill.start < at && at < pill.end).cloned()
    }

    /// The pill that is selected, and nothing else with it.
    pub fn picked(&self) -> Option<&Pill> {
        self.pills.iter().find(|pill| pill.range == self.selection.range())
    }

    /// The range with every pill it has a part of. One that the text no longer has is cut to what it has.
    fn whole(&self, range: Range<usize>) -> Range<usize> {
        let start = self.text.floor_char_boundary(range.start);
        let range = start..self.text.floor_char_boundary(range.end).max(start);
        if range.is_empty() {
            // Beside a pill, never in it.
            return self.pill_round(range.start).map_or(range, |pill| pill.end..pill.end);
        }
        self.pills.iter().map(|pill| &pill.range).filter(|pill| pill.start < range.end && range.start < pill.end).fold(range.clone(), |all, pill| {
            all.start.min(pill.start)..all.end.max(pill.end)
        })
    }

    /// Where the pill before `at` ends, for letters to be counted from: what follows one is never a
    /// part of it, not even an accent.
    fn after_pill(&self, at: usize) -> usize {
        self.pills.iter().map(|pill| pill.range.end).take_while(|end| *end <= at).last().unwrap_or(0)
    }

    /// `at`, or the start of the letter it is inside of.
    pub fn letter(&self, at: usize) -> usize {
        let at = self.text.floor_char_boundary(at);
        let from = self.after_pill(at);
        let text = &self.text[from..];
        let mut cursor = GraphemeCursor::new(at - from, text.len(), true);
        match cursor.is_boundary(text, 0) {
            Ok(false) => from + cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0),
            _ => at,
        }
    }

    pub fn before(&self, at: usize) -> usize {
        let from = self.after_pill(at.saturating_sub(1));
        let to = self.text[from..at].graphemes(true).next_back().map_or(0, |letter| at - letter.len());
        self.pill_round(to).map_or(to, |pill| pill.start)
    }

    pub fn after(&self, at: usize) -> usize {
        let to = self.text[at..].graphemes(true).next().map_or(at, |letter| at + letter.len());
        self.pill_round(to).map_or(to, |pill| pill.end)
    }

    /// Where Backspace gets to. In Hindi a letter is taken apart in the order it was typed, its vowel
    /// sign first, as Windows does.
    pub fn erased_before(&self, at: usize) -> usize {
        let indic = |sign: char| ('\u{0900}'..='\u{0DFF}').contains(&sign);
        match self.text[..at].chars().next_back() {
            Some(sign) if indic(sign) && self.pill_round(at - sign.len_utf8()).is_none() => at - sign.len_utf8(),
            _ => self.before(at),
        }
    }

    pub fn paragraph(&self, at: usize) -> Range<usize> {
        let start = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        start..self.text[at..].find('\n').map_or(self.text.len(), |i| at + i)
    }

    /// Ctrl + Left: the start of the word behind. The end of a line is a stop of its own.
    pub fn word_before(&self, at: usize) -> usize {
        let tokens = self.tokens();
        let Some(mut i) = tokens.partition_point(|(range, _)| range.start < at).checked_sub(1) else { return 0 };
        if tokens[i].1 == Token::Space && i > 0 && tokens[i - 1].1 != Token::Break {
            i -= 1;
        }
        tokens[i].0.start
    }

    /// Ctrl + Right: the start of the next word, over the space between.
    pub fn word_after(&self, at: usize) -> usize {
        let tokens = self.tokens();
        let i = tokens.partition_point(|(range, _)| range.end <= at);
        let is = |i: usize, token: Token| tokens.get(i).is_some_and(|(_, other)| *other == token);
        let spaced = !is(i, Token::Space) && !is(i, Token::Break) && is(i + 1, Token::Space);
        tokens.get(if spaced { i + 2 } else { i + 1 }).map_or(self.text.len(), |(range, _)| range.start)
    }

    /// What a double click takes: a word, a pill, a run of signs or of spaces.
    pub fn word(&self, at: usize) -> Range<usize> {
        let tokens = self.tokens();
        let i = tokens.partition_point(|(range, _)| range.end <= at);
        let taken = |i: usize| tokens.get(i).filter(|(_, token)| *token != Token::Break).map(|(range, _)| range.clone());
        taken(i).or_else(|| taken(i.checked_sub(1)?)).unwrap_or(at..at)
    }

    fn tokens(&self) -> Vec<(Range<usize>, Token)> {
        let mut out: Vec<(Range<usize>, Token)> = Vec::new();
        let mut push = |range: Range<usize>, token: Token| match out.last_mut() {
            Some((last, before)) if *before == token && matches!(token, Token::Space | Token::Signs) => last.end = range.end,
            _ => out.push((range, token)),
        };
        let mut at = 0;
        let pills = self.pills.iter().map(|pill| pill.range.clone());
        for pill in pills.chain(std::iter::once(self.text.len()..self.text.len())) {
            for (i, piece) in self.text[at..pill.start].split_word_bound_indices() {
                let token = match piece {
                    "\n" => Token::Break,
                    _ if piece.trim().is_empty() => Token::Space,
                    _ if piece.contains(char::is_alphanumeric) => Token::Word,
                    _ => Token::Signs,
                };
                push(at + i..at + i + piece.len(), token);
            }
            at = pill.end;
            if !pill.is_empty() {
                push(pill, Token::Pill);
            }
        }
        out
    }

    // ---- UTF-16, which is how Windows counts ----

    /// The bytes that a range of UTF-16 units of `text` covers.
    pub fn bytes_of(text: &str, units: &Range<usize>) -> Range<usize> {
        let find = |units: usize| {
            let mut seen = 0;
            let mut chars = text.char_indices().skip_while(|(_, sign)| {
                let before = seen < units;
                seen += sign.len_utf16();
                before
            });
            chars.next().map_or(text.len(), |(i, _)| i)
        };
        find(units.start)..find(units.end)
    }

    pub fn units_of(&self, range: &Range<usize>) -> Range<usize> {
        let count = |at: usize| self.text[..at].encode_utf16().count();
        count(range.start)..count(range.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `[[name]]`, as the app has them.
    fn markers(text: &str) -> Vec<Pill> {
        let mut pills = Vec::new();
        let mut at = 0;
        while let Some(start) = text[at..].find("[[").map(|i| at + i) {
            let Some(end) = text[start..].find("]]").map(|i| start + i + 2) else { break };
            pills.push(Pill { range: start..end, face: text[start + 2..end - 2].to_owned().into() });
            at = end;
        }
        pills
    }

    fn draft(text: &str) -> Draft {
        let mut draft = Draft::default();
        draft.read_with(Rc::new(markers));
        draft.reset(text.to_owned());
        draft
    }

    fn put(draft: &mut Draft, text: &str, kind: Kind) {
        draft.replace(draft.selection().range(), text, kind);
    }

    fn type_in(draft: &mut Draft, text: &str) {
        for letter in text.graphemes(true) {
            put(draft, letter, if letter == "\n" { Kind::Whole } else { Kind::Typing });
        }
    }

    /// Every stop on the way from one end to the other.
    fn stops(draft: &Draft, from: usize, step: fn(&Draft, usize) -> usize) -> Vec<usize> {
        let mut at = from;
        std::iter::from_fn(|| {
            let next = step(draft, at);
            (next != at).then(|| {
                at = next;
                next
            })
        })
        .collect()
    }

    #[test]
    fn words_are_walked_as_windows_does() {
        let d = draft("Hola, qué  tal...\n  bien [[nombre propio]]s");
        assert_eq!(stops(&d, 0, Draft::word_after), [4, 6, 12, 15, 18, 19, 21, 26, 43, 44]);
        assert_eq!(stops(&d, 44, Draft::word_before), [43, 26, 21, 19, 18, 15, 12, 6, 4, 0]);
        assert_eq!([d.word(1), d.word(11), d.word(16), d.word(18), d.word(30), d.word(44)], [0..4, 10..12, 15..18, 15..18, 26..43, 43..44]);
        assert_eq!([draft("don't 3.14").word(2), draft("don't 3.14").word(8), draft("").word(0)], [0..5, 6..10, 0..0]);
    }

    /// An emoji of several signs and an accent of its own are one letter. Hindi goes back sign by
    /// sign, and never half a pill.
    #[test]
    fn a_letter_is_what_is_seen_as_one() {
        let d = draft("a👨‍👩‍👧e\u{301}[[x]]");
        assert_eq!(stops(&d, 0, Draft::after), [1, 19, 22, 27]);
        assert_eq!(stops(&d, 27, Draft::erased_before), [22, 19, 1, 0]);
        assert_eq!([d.letter(5), d.letter(19), d.letter(21)], [1, 19, 19]);
        let hindi = draft("कि");
        assert_eq!((hindi.erased_before(6), hindi.before(6), hindi.after(0)), (3, 0, 6));
    }

    /// A sign that goes with the letter before it has none to go with after a pill.
    #[test]
    fn letters_are_counted_from_the_pill_before() {
        for sign in ["\u{301}", "\u{200d}👩", "🏽"] {
            let d = draft(&format!("[[x]]{sign} fin"));
            let mut ahead = stops(&d, 0, Draft::after);
            let end = ahead.pop().unwrap_or(0);
            let mut back = stops(&d, end, Draft::before);
            assert_eq!(back.pop(), Some(0));
            back.reverse();
            assert_eq!((ahead, d.letter(5)), (back, 5));
        }
    }

    #[test]
    fn undo_goes_back_as_people_expect() {
        let mut d = draft("");
        type_in(&mut d, "hola qué tal");
        put(&mut d, "\n", Kind::Whole);
        type_in(&mut d, "bien");
        for _ in 0..2 {
            let to = d.erased_before(d.selection().caret);
            d.replace(to..d.selection().caret, "", Kind::Erasing);
        }
        type_in(&mut d, "s");
        let mut seen = vec![d.text().to_owned()];
        while d.undo() {
            seen.push(d.text().to_owned());
        }
        assert_eq!(seen, ["hola qué tal\nbis", "hola qué tal\nbi", "hola qué tal\nbien", "hola qué tal\n", "hola qué tal", "hola qué ", "hola ", ""]);
        while d.redo() {
            assert_eq!(Some(d.text()), { seen.pop(); seen.last().map(String::as_str) });
        }
        assert_eq!((d.text(), d.selection()), ("hola qué tal\nbis", Selection::at(17)));
        // Moving away ends a step, even coming back to the same place.
        type_in(&mut d, "a");
        d.select(d.selection());
        type_in(&mut d, "b");
        assert!(d.undo() && d.text().ends_with("bisa") && d.undo() && d.text().ends_with("bis"));
        type_in(&mut d, "x");
        assert!(!d.can_redo());
    }

    #[test]
    fn typing_over_a_selection_is_one_step_with_what_follows() {
        let mut d = draft("uno dos");
        d.select(Selection { anchor: 4, caret: 7 });
        type_in(&mut d, "tres");
        assert_eq!(d.text(), "uno tres");
        assert!(d.undo());
        assert_eq!((d.text(), d.selection().range(), d.can_undo()), ("uno dos", 4..7, false));
    }

    #[test]
    fn what_an_ime_composes_is_one_step() {
        let mut d = draft("a[[x]]");
        for part in ["n", "ni", "にh", "にほ"] {
            let range = d.marked().cloned().unwrap_or(d.selection().range());
            d.compose(range, part, None);
        }
        assert_eq!((d.text(), d.marked()), ("a[[x]]にほ", Some(&(6..12))));
        d.replace(6..12, "日本", Kind::Composing);
        assert_eq!((d.text(), d.marked(), d.selection().caret), ("a[[x]]日本", None, 12));
        assert!(d.undo() && d.text() == "a[[x]]" && !d.can_undo());
        // Composed and given up: nothing happened.
        d.compose(6..6, "z", None);
        d.compose(6..7, "", None);
        assert!(!d.can_undo() && d.text() == "a[[x]]");
    }

    #[test]
    fn a_marker_goes_whole_or_not_at_all() {
        let text = "Hola [[nombre]], adiós";
        let mut d = draft(text);
        d.replace(8..18, "", Kind::Erasing);
        assert_eq!(d.text(), "Hola diós");
        assert!(d.undo() && d.pills().len() == 1);
        d.replace(8..8, "x", Kind::Whole);
        assert_eq!(d.text(), "Hola [[nombre]]x, adiós");
        // A range from before the text was another.
        d.replace(90..95, "!", Kind::Whole);
        assert_eq!(d.text(), "Hola [[nombre]]x, adiós!");
    }

    #[test]
    fn the_caret_steps_over_a_pill() {
        let mut d = draft("a [[b]] c");
        assert_eq!((d.after(2), d.before(7)), (7, 2));
        d.select(Selection::at(0));
        d.select(Selection::at(4));
        assert_eq!(d.selection(), Selection::at(7));
        d.select(Selection::at(5));
        assert_eq!(d.selection(), Selection::at(2));
        d.select(Selection { anchor: 9, caret: 4 });
        assert_eq!(d.selection().range(), 7..9);
        d.select(Selection { anchor: 9, caret: 3 });
        assert_eq!(d.selection().range(), 2..9);
    }

    #[test]
    fn a_pill_comes_with_the_text_that_brings_it() {
        let mut d = draft("Hola ");
        put(&mut d, "a [[b]] y [[c]]", Kind::Whole);
        assert_eq!((d.pills().len(), d.arrived()), (2, &[7, 15][..]));
        assert!(d.undo() && d.pills().is_empty() && d.redo());
        assert_eq!(d.arrived(), [7, 15]);
        // Typed by hand, it is one from its last sign on.
        let mut d = draft("");
        type_in(&mut d, "[[b]");
        assert!(d.pills().is_empty());
        type_in(&mut d, "]");
        assert_eq!((d.pills().len(), d.arrived(), d.spoken()), (1, &[0][..], "b".to_owned()));
        // Typed inside its brackets, the caret comes out of it.
        let mut d = draft("[[]");
        d.replace(2..2, "b", Kind::Whole);
        d.replace(4..4, "]", Kind::Whole);
        assert_eq!(d.selection(), Selection::at(5));
    }

    #[test]
    fn a_pill_moves_where_it_is_dropped() {
        let mut d = draft("a [[b]] c");
        d.set_open(Some(2));
        d.carry(2..7, 9);
        assert_eq!((d.text(), d.selection(), d.open(), d.arrived().len()), ("a  c[[b]]", Selection::at(9), Some(4), 0));
        d.carry(4..9, 0);
        assert_eq!((d.text(), d.open()), ("[[b]]a  c", Some(0)));
        d.carry(0..5, 5);
        assert_eq!(d.text(), "[[b]]a  c");
        assert!(d.undo() && d.undo() && !d.can_undo() && d.text() == "a [[b]] c");
    }

    /// A question renamed letter by letter changes everywhere at once, keeps its bubble and the
    /// caret, and goes back in one step.
    #[test]
    fn a_rename_follows_the_letters() {
        let mut d = draft("[[a]] y [[a]] fin");
        d.set_open(Some(8));
        for name in ["ab", "abc"] {
            let changes: Vec<_> = d.pills().iter().map(|pill| (pill.range.clone(), format!("[[{name}]]"))).collect();
            d.rewrite(&changes, Kind::Following);
        }
        assert_eq!((d.text(), d.selection().caret, d.open(), d.arrived().len()), ("[[abc]] y [[abc]] fin", 21, Some(10), 0));
        assert!(d.undo() && d.text() == "[[a]] y [[a]] fin" && !d.can_undo());
        assert!(d.redo() && d.text() == "[[abc]] y [[abc]] fin");
    }

    /// Whatever the owner says is a pill, only what can be one is.
    #[test]
    fn only_a_sound_pill_is_one() {
        let mut d = Draft::default();
        let pill = |range: Range<usize>| Pill { range, face: "x".into() };
        d.read_with(Rc::new(move |_| vec![pill(0..2), pill(1..3), pill(3..3), pill(4..6), pill(6..9), pill(90..99)]));
        d.reset("abcdéf\ngh".to_owned());
        assert_eq!(d.pills().iter().map(|pill| pill.range.clone()).collect::<Vec<_>>(), [0..2, 4..6]);
    }

    #[test]
    fn utf_16_and_back() {
        let d = draft("a😀é!");
        assert_eq!(d.units_of(&(1..7)), 1..4);
        assert_eq!(Draft::bytes_of(d.text(), &(1..4)), 1..7);
        assert_eq!(Draft::bytes_of(d.text(), &(4..99)), 7..8);
    }
}
