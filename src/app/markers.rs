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

//! Markers as the text box shows them. A question is written `[[name]]` and the date `{{fecha}}`,
//! because that is what the file holds, but each is drawn as a pill with only its name in it and an
//! edit treats it as one character: it goes whole or not at all, nothing typed lands inside it, and
//! the caret steps over it. Everything that keeps that true is here, on plain text and positions.
//!
//! **Not here:** what a click on a pill opens, which is the editor's own, or drawing them.

use crate::yaml::form;

/// What a pill stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    /// A blank, by name.
    Blank(String),
    Date,
}

/// A marker in the text as the box shows it: one piece, as wide as its name.
#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    /// Where it sits, in chars.
    pub chars: std::ops::Range<usize>,
    pub what: Marker,
}

/// Every marker in the text, in order.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn pills(text: &str, date: &str) -> Vec<Pill> {
    let mut at = 0;
    let mut found = Vec::new();
    for piece in form::pieces(text, Some(date)) {
        let (part, what) = match piece {
            form::Piece::Text(part) => {
                at += part.chars().count();
                continue;
            }
            form::Piece::Blank(name, part) => (part, Marker::Blank(name.to_string())),
            form::Piece::Date(part) => (part, Marker::Date),
        };
        let n = part.chars().count();
        found.push(Pill { chars: at..at + n, what });
        at += n;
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
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn pill_spans(text: &str) -> Vec<std::ops::Range<usize>> {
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

/// The text an edit left, put right where it cut into a marker: a pill goes whole or not at all,
/// and nothing typed lands inside one. `None` when every marker came through whole.
///
/// The edit is found by comparing the two texts. Where repeated letters let it sit in more than
/// one place — a `[` typed just before `[[name]]` — the caret says which: after an edit it sits
/// right after what was typed, and where a deletion began.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn whole_markers(before: &str, after: &str, caret: Option<usize>, pills: &[Pill]) -> Option<(String, usize)> {
    let old: Vec<char> = before.chars().collect();
    let new: Vec<char> = after.chars().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let room = old.len().min(new.len()) - prefix;
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    let (mut start, mut end) = (prefix, old.len() - suffix);
    let mut typed = prefix..new.len() - suffix;
    if let Some(caret) = caret {
        let added = new.len().saturating_sub(old.len());
        let removed = old.len().saturating_sub(new.len());
        if let Some(at) = caret.checked_sub(added) {
            let fits = at + removed <= old.len() && caret <= new.len();
            if fits && old[..at] == new[..at] && old[at + removed..] == new[caret..] {
                (start, end, typed) = (at, at + removed, at..caret);
            }
        }
    }
    let mut moved = false;
    for pill in pills {
        let r = &pill.chars;
        if start == end {
            if r.start < start && start < r.end {
                (start, end) = (r.end, r.end);
                moved = true;
            }
        } else if start < r.end && r.start < end && !(start <= r.start && r.end <= end) {
            (start, end) = (start.min(r.start), end.max(r.end));
            moved = true;
        }
    }
    moved.then(|| {
        let text = old[..start].iter().chain(&new[typed.clone()]).chain(&old[end..]).collect();
        (text, start + typed.len())
    })
}

/// Where a caret or selection that landed inside a pill goes instead: to the pill's edges.
///
/// A selection grows outward, so it takes the whole pill. A caret moved by the keyboard carries
/// on through it, in the direction it was going (`from` is where it was); one put there by the
/// pointer goes to the nearer edge.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn snapped(primary: usize, secondary: usize, from: usize, pointer: bool, pills: &[Pill]) -> (usize, usize) {
    let inside = |at: usize| pills.iter().find(|p| p.chars.start < at && at < p.chars.end).map(|p| p.chars.clone());
    let nearer = |at: usize, r: &std::ops::Range<usize>| if at - r.start < r.end - at { r.start } else { r.end };
    let caret = |at: usize| match inside(at) {
        None => at,
        Some(r) if pointer => nearer(at, &r),
        Some(r) if from <= r.start => r.end,
        Some(r) if from >= r.end => r.start,
        Some(r) => nearer(at, &r),
    };
    if primary == secondary {
        let at = caret(primary);
        return (at, at);
    }
    let away = |at: usize, up: bool| inside(at).map_or(at, |r| if up { r.end } else { r.start });
    let primary = if pointer { away(primary, primary > secondary) } else { caret(primary) };
    (primary, away(secondary, secondary > primary))
}

/// The byte where char `at` begins, or the end of the text.
#[expect(dead_code, reason = "for the editor screen")]
pub fn byte_at(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(b, _)| b)
}

/// The text with the pill over `held` taken out and put in at char `at` of the text as it was, and
/// where the caret goes: right after the pill.
#[cfg_attr(not(test), expect(dead_code, reason = "for the editor screen"))]
pub fn moved(text: &str, held: std::ops::Range<usize>, at: usize) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let pill = &chars[held.clone()];
    let mut rest: Vec<char> = chars[..held.start].iter().chain(&chars[held.end..]).copied().collect();
    let at = if at > held.end { at - pill.len() } else { at };
    rest.splice(at..at, pill.iter().copied());
    (rest.into_iter().collect(), at + pill.len())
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
    }

    fn edited(before: &str, after: &str, caret: usize) -> Option<(String, usize)> {
        whole_markers(before, after, Some(caret), &pills(before, "fecha"))
    }

    #[test]
    fn a_marker_goes_whole_or_not_at_all() {
        // Backspace right after a pill takes the pill.
        assert_eq!(edited("Hola [[cliente]]", "Hola [[cliente]", 15), Some(("Hola ".to_string(), 5)));
        // Delete right before one does too.
        assert_eq!(edited("[[a]] y", "[a]] y", 0), Some((" y".to_string(), 0)));
        // A selection that ends inside a pill takes the whole pill with it.
        assert_eq!(edited("ab [[nombre]] cd", "ab bre]] cd", 3), Some(("ab  cd".to_string(), 3)));
        // Ordinary typing beside a pill is left alone, even of the bracket it starts with.
        assert_eq!(edited("[[x]]", "[[[x]]", 1), None);
        assert_eq!(edited("[[x]]", "[[x]]]", 6), None);
        assert_eq!(edited("Hola [[x]]", "Hola, [[x]]", 5), None);
        // So is the date.
        assert_eq!(edited("{{fecha}}!", "{{fecha}!", 8), Some(("!".to_string(), 0)));
    }

    #[test]
    fn nothing_typed_lands_inside_a_pill() {
        assert_eq!(edited("[[ab]]", "[[aZb]]", 4), Some(("[[ab]]Z".to_string(), 7)));
        // A paste that brings a whole marker of its own is a second pill, not a broken one.
        assert_eq!(edited("Hola ", "Hola [[x]]", 10), None);
    }

    #[test]
    fn the_caret_steps_over_a_pill() {
        let text = "ab [[nombre]] cd";
        let p = pills(text, "");
        assert_eq!(p[0].chars, 3..13);
        // Moving right into it carries on to its end; moving left, to its start.
        assert_eq!(snapped(4, 4, 3, false, &p), (13, 13));
        assert_eq!(snapped(12, 12, 13, false, &p), (3, 3));
        // A click goes to the nearer edge.
        assert_eq!(snapped(5, 5, 0, true, &p), (3, 3));
        assert_eq!(snapped(11, 11, 0, true, &p), (13, 13));
        // A selection grows to take the whole pill, whichever way it was dragged.
        assert_eq!(snapped(6, 1, 1, true, &p), (13, 1));
        assert_eq!(snapped(6, 15, 15, true, &p), (3, 15));
        // Shift+arrow back out of a pill it had taken lets it go.
        assert_eq!(snapped(12, 1, 13, false, &p), (3, 1));
        // Outside every pill, nothing moves.
        assert_eq!(snapped(1, 15, 1, true, &p), (1, 15));
    }

    /// A pill dragged somewhere else: taken out, put in where it was dropped, the caret after it.
    #[test]
    fn a_pill_moves_where_it_is_dropped() {
        // Forward: the drop point counts in the text as it was.
        assert_eq!(moved("[[a]] uno dos", 0..5, 9), (" uno[[a]] dos".to_string(), 9));
        // Backward.
        assert_eq!(moved("uno [[a]]", 4..9, 0), ("[[a]]uno ".to_string(), 5));
    }
}
