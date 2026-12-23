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

//! Recognizing a trigger from the characters someone types, and finding it again in a document.
//! The host owns the keyboard, focus, document edits and rendering.
//! Reset the run whenever the caret moves or its editing context changes.

use std::collections::BTreeMap;
use unicode_normalization::UnicodeNormalization;

#[derive(Default)]
struct Node {
    next: BTreeMap<char, usize>,
    rule: Option<usize>,
    ambiguous: bool,
    longer: bool,
}

pub struct Triggers {
    nodes: Vec<Node>,
    /// Every trigger, normalized and sorted: whether typing is on its way to one.
    names: Vec<String>,
    max_units: usize,
}

/// Compare spellings exactly as the matcher does without rewriting stored text.
pub fn trigger_key(trigger: &str) -> String {
    trigger.nfd().collect()
}

/// Avoid allocating a key per list row while editing a trigger.
pub fn same_trigger(a: &str, b: &str) -> bool {
    a == b || (!(a.is_ascii() && b.is_ascii()) && a.nfd().eq(b.nfd()))
}

impl Triggers {
    pub fn new<'a>(entries: impl IntoIterator<Item = (usize, &'a str)>) -> Self {
        let mut index = Self {
            nodes: vec![Node::default()],
            names: Vec::new(),
            max_units: 0,
        };
        let mut names: Vec<_> = entries
            .into_iter()
            .filter(|(_, s)| !s.is_empty())
            .map(|(id, s)| (trigger_key(s), id))
            .collect();
        names.sort_unstable();
        for (i, (name, id)) in names.iter().enumerate() {
            let mut position = 0;
            index.max_units = index.max_units.max(name.chars().count());
            for c in name.chars().rev() {
                let next = index.nodes.len();
                position = *index.nodes[position].next.entry(c).or_insert(next);
                if position == next {
                    index.nodes.push(Node::default());
                }
            }
            let node = &mut index.nodes[position];
            if node.rule.replace(*id).is_some() {
                node.ambiguous = true;
            }
            node.longer |= names
                .get(i + 1)
                .is_some_and(|(next, _)| next != name && next.starts_with(name));
        }
        index.names = names.into_iter().map(|(name, _)| name).collect();
        index
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Characters of the longest trigger.
    pub fn longest(&self) -> usize {
        self.max_units
    }

    fn ending(&self, text: &str, separated: bool) -> Option<(usize, usize)> {
        let normalized: String = text.nfd().collect();
        let mut node = &self.nodes[0];
        let mut longest = None;
        for (depth, c) in normalized.chars().rev().enumerate() {
            let Some(next) = node.next.get(&c) else { break };
            node = &self.nodes[*next];
            if let Some(id) = node.rule {
                longest =
                    (!node.ambiguous && (!node.longer || separated)).then_some((id, depth + 1));
            }
        }
        let (id, mut units) = longest?;
        for (at, c) in text.char_indices().rev() {
            units = units.checked_sub(std::iter::once(c).nfd().count())?;
            if units == 0 {
                // Combining marks can reorder across a candidate boundary.
                return normalized
                    .ends_with(&text[at..].nfd().collect::<String>())
                    .then_some((id, text.len() - at));
            }
        }
        None
    }
}

/// Characters remembered beyond the longest trigger: how long a typo Backspace can undo.
const TYPOS: usize = 8;

#[derive(Default)]
pub struct Run {
    tail: String,
    /// The tail as it was before the last typo was erased: a slow document may still show it.
    undone: String,
    erasing: bool,
}

pub struct Hit {
    pub rule: usize,
    /// Original spelling, checked against the current document before replacement.
    pub original: String,
    /// What was typed right before it, as far back as is remembered.
    pub lead: String,
    /// What it said before the last typo in it was erased, if there was one.
    pub undone: String,
    pub separator_bytes: usize,
}

impl Run {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_empty(&self) -> bool {
        self.tail.is_empty()
    }

    /// Backspace: the last character is gone, and a typo can be put right without starting over.
    pub fn backspace(&mut self) {
        if !std::mem::replace(&mut self.erasing, true) {
            self.undone.clone_from(&self.tail);
        }
        self.tail.pop();
    }

    /// Whether what was typed last is the beginning of a trigger, so the next keys could end it.
    pub fn awaiting(&self, index: &Triggers) -> bool {
        self.tail.char_indices().any(|(at, _)| {
            let start = trigger_key(&self.tail[at..]);
            let next = index.names.partition_point(|name| *name < start);
            index.names.get(next).is_some_and(|name| name.starts_with(&start))
        })
    }

    pub fn push(&mut self, c: char, index: &Triggers) -> Option<Hit> {
        self.erasing = false;
        self.tail.push(c);
        if let Some((at, _)) = self.tail.char_indices().rev().nth(index.max_units + TYPOS) {
            let end = at + self.tail[at..].chars().next()?.len_utf8();
            self.tail.drain(..end);
        }
        let exact = index
            .ending(&self.tail, false)
            .map(|(id, size)| (id, size, 0));
        let (rule, bytes, separator_bytes) = exact.or_else(|| {
            if !c.is_whitespace() {
                return None;
            }
            index
                .ending(self.tail.strip_suffix(c)?, true)
                .map(|(id, size)| (id, size, c.len_utf8()))
        })?;
        let stop = self.tail.len() - separator_bytes;
        let original = self.tail[stop - bytes..stop].to_owned();
        let lead = self.tail[..stop - bytes].to_owned();
        let undone = std::mem::take(&mut self.undone);
        self.reset();
        Some(Hit {
            rule,
            original,
            lead,
            undone,
            separator_bytes,
        })
    }
}

/// What an accent key followed by `c` writes. `accent` is the character the key stands for alone,
/// as the keyboard layout reports it. Where the two do not combine, Windows writes both.
pub fn compose(accent: char, c: char) -> String {
    if c == ' ' {
        return accent.into();
    }
    let mark = match accent {
        '`' => '\u{300}',
        '´' | '\'' => '\u{301}',
        '^' => '\u{302}',
        '~' => '\u{303}',
        '¯' => '\u{304}',
        '˘' => '\u{306}',
        '˙' => '\u{307}',
        '¨' | '"' => '\u{308}',
        '°' | '˚' => '\u{30A}',
        '˝' => '\u{30B}',
        'ˇ' => '\u{30C}',
        '¸' => '\u{327}',
        '˛' => '\u{328}',
        _ => return [accent, c].iter().collect(),
    };
    let mut one = [c, mark].into_iter().nfc();
    match (one.next(), one.next()) {
        (Some(both), None) => both.into(),
        _ => [accent, c].iter().collect(),
    }
}

/// Spelling differences an editor introduces by itself: curly quotes, hard spaces, the invisible
/// characters some editors keep around the caret, and how an accent is stored.
fn plain(text: &str) -> String {
    text.nfd()
        .filter(|c| !matches!(c, '\u{200B}' | '\u{2060}' | '\u{FEFF}'))
        .map(|c| match c {
            '\u{A0}' | '\u{202F}' => ' ',
            '‘' | '’' => '\'',
            '“' | '”' => '"',
            c => c,
        })
        .collect()
}

/// The end of `before` that spells `typed`, as the document has it. `None` if the text in front
/// of the caret is anything else.
pub fn typed_in<'a>(before: &'a str, typed: &str) -> Option<&'a str> {
    let wanted = plain(typed);
    if wanted.is_empty() {
        return None;
    }
    before
        .char_indices()
        .rev()
        .map(|(at, _)| &before[at..])
        .take_while(|end| plain(end).len() <= wanted.len())
        .find(|end| plain(end) == wanted)
}

/// Whether `before`, the text in front of the caret, is what the document said while `lead` and
/// then `typed` were still being written: it ends at some letter of them, and not further. An
/// editor that is only slow says this; one that turned the letters into others does not.
pub fn catching_up(before: &str, lead: &str, typed: &str) -> bool {
    /// Fewer letters than this say nothing about where they are from.
    const CUT: usize = 3;
    let before = plain(before);
    let all = plain(lead) + &plain(typed);
    (1..all.chars().count()).rev().any(|n| {
        let so_far: String = all.chars().take(n).collect();
        // `before` may be cut short, or the document have more in front than is remembered.
        before.ends_with(&so_far) || before.chars().count() >= CUT && so_far.ends_with(&before)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(input: &str, names: &[&str]) -> Vec<(usize, usize, usize)> {
        let index = Triggers::new(names.iter().copied().enumerate());
        let mut run = Run::default();
        input
            .chars()
            .filter_map(|c| run.push(c, &index))
            .map(|h| (h.rule, h.original.len(), h.separator_bytes))
            .collect()
    }

    #[test]
    fn overlapping_names_wait_and_keep_the_space() {
        assert_eq!(hits(";a ;ab", &[";a", ";ab"]), [(0, 2, 1), (1, 3, 0)]);
        assert!(hits(";ax", &[";a", ";ab"]).is_empty());
        assert_eq!(hits(";ab", &["ab", ";ab"]), [(1, 3, 0)]);
    }

    #[test]
    fn duplicate_checks_agree_with_the_index_without_folding_case() {
        for (a, b, expected) in [
            (";café", ";cafe\u{301}", true),
            (";café", ";cafe", false),
            (";café", ";CAFÉ", false),
            (";test", ";testformat", false),
        ] {
            assert_eq!(same_trigger(a, b), expected);
            assert_eq!(trigger_key(a) == trigger_key(b), expected);
        }
    }

    #[test]
    fn accents_use_the_original_range_and_case() {
        assert_eq!(hits(";cafe\u{301}", &[";café"]), [(0, 7, 0)]);
        assert!(hits(";CAFE ;cafe ", &[";café"]).is_empty());
        assert!(hits(";café", &[";café", ";cafe\u{301}"]).is_empty());
    }

    #[test]
    fn changing_context_discards_the_prefix() {
        let index = Triggers::new([(0, ";ok")]);
        let mut run = Run::default();
        run.push(';', &index);
        run.reset();
        assert!(run.push('o', &index).is_none());
        assert!(run.push('k', &index).is_none());
    }

    /// A typo inside a trigger is put right with Backspace, the way people do it.
    #[test]
    fn backspace_takes_back_one_character_and_the_trigger_still_completes() {
        let index = Triggers::new([(0, ";café")]);
        let mut run = Run::default();
        for c in ";cax".chars() {
            assert!(run.push(c, &index).is_none());
        }
        run.backspace();
        assert!(run.push('f', &index).is_none());
        let hit = run.push('é', &index).unwrap();
        assert_eq!((hit.original.as_str(), hit.undone.as_str()), (";café", ";cax"));
        // Without a typo there is nothing a slow document could still show.
        assert_eq!(";café".chars().filter_map(|c| run.push(c, &index)).last().unwrap().undone, "");
        // Nothing left to take back: what was there before was not typed here.
        run.backspace();
        assert!(run.is_empty());
    }

    #[test]
    fn only_the_beginning_of_a_trigger_is_awaited() {
        let index = Triggers::new([(0, ";date"), (1, "ñu")]);
        for (typed, expected) in [("", false), ("x", false), ("x;", true), (";da", true), (";dx", false), ("ñ", true)] {
            let mut run = Run::default();
            for c in typed.chars() {
                run.push(c, &index);
            }
            assert_eq!(run.awaiting(&index), expected, "{typed}");
        }
    }

    #[test]
    fn accent_keys_write_what_windows_writes() {
        for (accent, c, expected) in [
            ('´', 'a', "á"), ('´', 'E', "É"), ('~', 'n', "ñ"), ('¨', 'u', "ü"), ('`', ' ', "`"),
            ('´', 'x', "´x"), ('^', '^', "^^"), ('?', 'a', "?a"),
        ] {
            assert_eq!(compose(accent, c), expected);
        }
    }

    #[test]
    fn a_slow_editor_is_told_from_one_that_wrote_something_else() {
        for (before, lead, typed, expected) in [
            ("hola ", "hola ", ";qa", true), ("o ñ 🦜", "Listo ñ 🦜", ";qa", true), ("la", "hola", ";qa", false), ("Nota: h", "hola ", ";qa", true), (";q", "", ";qa", true),
            ("", "hola ", ";qa", false), ("；だ", "", ";qa", false), ("otro", "", ";qa", false), (";qa", "", ";qa", false),
        ] {
            assert_eq!(catching_up(before, lead, typed), expected, "{before}");
        }
    }

    #[test]
    fn a_document_may_spell_the_trigger_its_own_way() {
        assert_eq!(typed_in("Hola ;date", ";date"), Some(";date"));
        assert_eq!(typed_in("x;cafe\u{301}", ";café"), Some(";cafe\u{301}"));
        assert_eq!(typed_in("a “b”", "\"b\""), Some("“b”"));
        assert_eq!(typed_in(";a\u{A0}", ";a "), Some(";a\u{A0}"));
        assert_eq!(typed_in(";DATE", ";date"), None);
        assert_eq!(typed_in(";dat", ";date"), None);
        assert_eq!(typed_in("", ";date"), None);
        assert_eq!(typed_in("x", ""), None);
    }
}
