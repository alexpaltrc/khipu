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

//! Markers as they are shown. A question is written `[[name]]` and the date `{{fecha}}`, because that is
//! what the file holds, but each is drawn as a pill with only its name in it. Here is where they are.
//!
//! **Not here:** drawing them, and that a pill goes whole or not at all as it is written round, which
//! are the kit's (`khipu_kit::Label::pills`, `khipu_kit::Editor`).

use std::ops::Range;

use crate::yaml::form;

/// What a pill stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    /// A blank, by name.
    Blank(String),
    Date,
}

/// Where every marker of the text that is being written is, in bytes, and what each stands for.
/// `date` is the name of its live date.
pub fn pills(text: &str, date: &str) -> Vec<(Range<usize>, Marker)> {
    let mut at = 0;
    let mut found = Vec::new();
    for piece in form::pieces(text, Some(date)) {
        let (part, what) = match piece {
            form::Piece::Text(part) => (part, None),
            form::Piece::Blank(name, part) => (part, Some(Marker::Blank(name.to_owned()))),
            form::Piece::Date(part) => (part, Some(Marker::Date)),
        };
        found.extend(what.map(|what| (at..at + part.len(), what)));
        at += part.len();
    }
    found
}

/// What leads a live date's pill in a list: the clock's own codepoint in Windows' icon font, laid
/// out unseen to keep its room. Nobody types a private-use character, so no text of theirs reads as
/// one.
pub const CLOCK: char = '\u{E121}';

/// Where a text shows a pill: each question's `[[name]]` and each `{{name}}`, as byte ranges of
/// the whole marker, in order and never overlapping. The editor draws these as pills, so every
/// other place that shows the text does too: a card that reads `[[día]]` where the editor showed
/// «día» is two apps, not one.
pub fn pill_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans: Vec<_> = form::markers(text).into_iter().map(|(range, _)| range).collect();
    let mut at = 0;
    while let Some(open) = text[at..].find("{{").map(|i| at + i) {
        let inner = open + 2;
        let Some(close) = text[inner..].find("}}").map(|i| inner + i) else {
            break;
        };
        let name = text[inner..close].trim();
        let short = name.chars().count() <= form::NAME_MAX || name.starts_with(CLOCK);
        if !name.is_empty() && !name.contains(['{', '\n', '\r']) && short {
            spans.push(open..close + 2);
            at = close + 2;
        } else {
            at = open + 1;
        }
    }
    spans.sort_by_key(|range| range.start);
    let mut end = 0;
    spans.retain(|range| {
        let keep = range.start >= end;
        if keep {
            end = range.end;
        }
        keep
    });
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_marker_is_a_pill_and_stray_brackets_are_text() {
        let text = "Hola [[cliente]], hoy {{ fecha }}. [[ no
cierra]] {{}} [[a]]";
        let found: Vec<&str> = pill_spans(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(found, ["[[cliente]]", "{{ fecha }}", "[[a]]"]);
        let what: Vec<_> = pills(text, "fecha").into_iter().map(|(at, what)| (&text[at], what)).collect();
        assert_eq!(what[1], ("{{ fecha }}", Marker::Date));
        assert_eq!(what[2], ("[[a]]", Marker::Blank("a".into())));
    }
}
