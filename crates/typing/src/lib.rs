//! Match confirmed text at the caret. The host owns focus, document edits and rendering.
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
        index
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

#[derive(Default)]
pub struct Run {
    tail: String,
}

pub struct Hit {
    pub rule: usize,
    /// Original spelling, checked against the current document before replacement.
    pub original: String,
    pub separator_bytes: usize,
}

impl Run {
    pub fn reset(&mut self) {
        self.tail.clear();
    }

    /// How many characters the run remembers, to know how far back to read.
    pub fn len(&self) -> usize {
        self.tail.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.tail.is_empty()
    }

    /// Picks up the thread from the text just before the caret, read as the last
    /// `len() + typed` characters, when the editor gave nothing to compare against (it rebuilt
    /// the field, or could not be read while the keys arrived). Returns the last `typed`
    /// characters: what those keys wrote. The run goes on only if the text in front of them is
    /// exactly what it remembers; otherwise it starts over from them alone, so nothing typed
    /// elsewhere can complete a shortcut here.
    pub fn resume<'a>(&mut self, before: &'a str, typed: usize) -> &'a str {
        let split = match typed {
            0 => before.len(),
            n => before.char_indices().rev().nth(n - 1).map_or(0, |(at, _)| at),
        };
        let (earlier, added) = before.split_at(split);
        if earlier != self.tail {
            self.reset();
        }
        added
    }

    pub fn push(&mut self, c: char, index: &Triggers) -> Option<Hit> {
        self.tail.push(c);
        if let Some((at, _)) = self.tail.char_indices().rev().nth(index.max_units + 1) {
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
        self.reset();
        Some(Hit {
            rule,
            original,
            separator_bytes,
        })
    }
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

    /// The field was rebuilt between keys: the text before the caret still carries the run, so
    /// the shortcut completes; text that does not carry it starts over from the new keys only.
    #[test]
    fn a_rebuilt_field_resumes_only_from_what_was_typed() {
        let index = Triggers::new([(0, ";date")]);
        let mut run = Run::default();
        for c in ";da".chars() {
            assert!(run.push(c, &index).is_none());
        }
        assert_eq!(run.len(), 3);
        let added = run.resume(";date", 2).to_owned();
        let hit = added.chars().find_map(|c| run.push(c, &index)).expect("completes");
        assert_eq!(hit.original, ";date");

        // Another field, or text that is not the run: only the new keys count.
        for c in ";da".chars() {
            run.push(c, &index);
        }
        assert_eq!(run.resume("xyzte", 2), "te");
        assert!(run.is_empty());
        assert!("te".chars().all(|c| run.push(c, &index).is_none()));

        // Keys typed while the field could not be read: all of them are read back.
        let mut run = Run::default();
        let added = run.resume(";date", 5).to_owned();
        assert_eq!(added.chars().find_map(|c| run.push(c, &index)).map(|h| h.original), Some(";date".into()));

        // Fewer characters than asked (start of the text): what there is, and a fresh start.
        let mut run = Run::default();
        run.push('x', &index);
        assert_eq!(run.resume("ab", 2), "ab");
        assert!(run.is_empty());
        assert_eq!(run.resume("ab", 0), "");
    }
}
