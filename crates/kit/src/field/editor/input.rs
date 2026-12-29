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

//! The field as Windows' text input sees it: what the IME, dictation and the emoji panel read and
//! write through GPUI. Its places count in UTF-16.

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, size};
use unicode_segmentation::UnicodeSegmentation;

use super::{CARET, Editor};
use super::super::draft::{Draft, Kind};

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
