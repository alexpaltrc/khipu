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

//! Searching the library by hand: what the launcher shows for a query and in what order, the trigger
//! it offers when nothing is found, and where in a text a search found its words.
//!
//! **Not here:** gathering what can be searched ([`super::AppState::list_all`]), the list screen's own
//! filter ([`super::AppState::list`]), and drawing either.

use super::draft::split_trigger;
use crate::yaml::model::SimpleMatch;

/// An upper bound on how many matches are held at once. High enough that no real search ever meets
/// it, low enough that one keystroke can never turn into thousands of rows.
const MAX_RESULTS: usize = 200;

/// One expansion as the launcher shows it.
pub struct Hit {
    /// The expansion itself; None only for the row that offers to create one.
    pub entry: Option<SimpleMatch>,
    pub trigger: String,
    /// The name the user gave it, if any: drawn ahead of the text and searched like the trigger.
    pub name: Option<String>,
    pub preview: String,
    /// A date: `preview` is what it writes right now, drawn as a pill led by a clock.
    #[expect(dead_code, reason = "for the launcher screen")]
    pub live: bool,
}

/// The expansions matching the query, best first.
///
/// Matches on the trigger, on the name *and* on the replacement text, because half the time you
/// remember what the expansion says or what it is for rather than what you type. A trigger match
/// sorts first: if you typed something that looks like a trigger, that is almost certainly what you
/// meant. A name comes next, because you chose it to find this by.
pub fn hits<'a>(entries: &'a [Hit], query: &str) -> Vec<&'a Hit> {
    let needle = query.trim().to_lowercase();
    let mut by_trigger = Vec::new();
    let mut by_name = Vec::new();
    let mut by_text = Vec::new();

    for hit in entries {
        if needle.is_empty() || hit.trigger.to_lowercase().contains(&needle) {
            by_trigger.push(hit);
        } else if hit.name.as_ref().is_some_and(|name| name.to_lowercase().contains(&needle)) {
            by_name.push(hit);
        } else if hit.preview.to_lowercase().contains(&needle) {
            by_text.push(hit);
        }
    }

    by_trigger.extend(by_name);
    by_trigger.extend(by_text);
    by_trigger.truncate(MAX_RESULTS);
    by_trigger
}

/// The trigger a search that found nothing could become: what was typed, with `prefix` ahead of it
/// when it has none of its own. `None` when it could not be one: empty, or with a space in it,
/// which is someone looking for words, not typing a trigger.
pub fn new_trigger(query: &str, prefix: &str) -> Option<String> {
    let typed = query.trim();
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return None;
    }
    let (own, _) = split_trigger(typed);
    Some(if own.is_empty() { format!("{prefix}{typed}") } else { typed.to_owned() })
}

/// Where `needle`, already lowercased, turns up in `text` when case is ignored: byte ranges of
/// `text`, in order and never overlapping. The same test the lists filter by, so a row that a search
/// kept shows where it was found.
///
/// Lowercasing can change a letter's length in bytes, so the search runs on a lowercased copy that
/// remembers, for each of its bytes, which of the original's characters it came from.
#[cfg_attr(not(test), expect(dead_code, reason = "for the launcher screen"))]
pub fn find_ignoring_case(text: &str, needle: &str) -> Vec<std::ops::Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut lower = String::with_capacity(text.len());
    let mut from: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        for l in c.to_lowercase() {
            lower.push(l);
            from.extend(std::iter::repeat_n((at, at + c.len_utf8()), l.len_utf8()));
        }
    }
    lower
        .match_indices(needle)
        .map(|(at, found)| from[at].0..from[at + found.len() - 1].1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(trigger: &str, name: Option<&str>, preview: &str) -> Hit {
        Hit { entry: None, trigger: trigger.into(), name: name.map(Into::into), preview: preview.into(), live: false }
    }

    /// What was typed as a trigger comes first, then a name, then the text, and the order given
    /// holds inside each: that is where the starred ones lead.
    #[test]
    fn a_trigger_comes_before_a_name_and_a_name_before_the_text() {
        let entries = [
            hit(":a", None, "la FIRMA de siempre"),
            hit(":b", Some("Firma"), ""),
            hit(":firma2", None, ""),
            hit(":Firma", None, "firma"),
            hit(":c", None, "otra cosa"),
        ];
        let found = |query| hits(&entries, query).iter().map(|h| h.trigger.as_str()).collect::<Vec<_>>();
        assert_eq!(found(" firma "), [":firma2", ":Firma", ":b", ":a"]);
        assert_eq!(found("").len(), entries.len(), "nothing typed shows everything");
        assert!(found("nada").is_empty());
    }

    /// What was typed becomes the trigger, with the prefix only when it brought none; words with
    /// a space between them are a search, not a trigger.
    #[test]
    fn a_search_that_found_nothing_offers_its_trigger() {
        assert_eq!(new_trigger(" firma ", ":").as_deref(), Some(":firma"));
        assert_eq!(new_trigger(";firma", ":").as_deref(), Some(";firma"));
        assert_eq!(new_trigger("buenos días", ":"), None);
        assert_eq!(new_trigger("  ", ":"), None);
    }

    #[test]
    fn finds_every_match_ignoring_case() {
        assert_eq!(find_ignoring_case("Firma: firma", "firma"), vec![0..5, 7..12]);
        assert_eq!(find_ignoring_case("abc", ""), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(find_ignoring_case("abc", "x"), Vec::<std::ops::Range<usize>>::new());
    }

    #[test]
    fn ranges_land_on_the_original_text_when_lowercasing_changes_lengths() {
        // «İ» is two bytes and lowercases to three: the range must still cut the original cleanly.
        let text = "İstanbul Ñandú";
        let found = find_ignoring_case(text, "ñandú");
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].clone()], "Ñandú");
        let found = find_ignoring_case(text, "stan");
        assert_eq!(&text[found[0].clone()], "stan");
    }
}
