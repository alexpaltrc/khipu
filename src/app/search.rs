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

use std::collections::BTreeSet;

use super::draft::split_trigger;
use super::words::{begins, folded};
use crate::yaml::model::SimpleMatch;

/// An upper bound on how many matches are held at once. High enough that no real search ever meets
/// it, low enough that one keystroke can never turn into thousands of rows.
const MAX_RESULTS: usize = 200;

/// One expansion as the launcher shows it.
pub struct Hit {
    /// The expansion itself. Only the tests of the search have none.
    pub entry: Option<SimpleMatch>,
    pub trigger: String,
    /// The name the user gave it, if any: drawn ahead of the text and searched like the trigger.
    pub name: Option<String>,
    pub preview: String,
    /// A date: `preview` is what it writes right now, drawn as a pill led by a clock.
    pub live: bool,
    /// The folder it is in, if any.
    pub folder: Option<String>,
}

/// Where the expansions matching the query are among `entries`, or among those of a `folder`, best first.
///
/// Matches on the trigger, on the name *and* on the replacement text, because half the time you
/// remember what the expansion says or what it is for rather than what you type. A trigger match
/// sorts first: if you typed something that looks like a trigger, that is almost certainly what you
/// meant. A name comes next, because you chose it to find this by.
pub fn hits(entries: &[Hit], folder: Option<&str>, query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    let among = entries.iter().enumerate().filter(|(_, hit)| folder.is_none() || hit.folder.as_deref() == folder);
    if needle.is_empty() {
        return among.map(|(at, _)| at).take(MAX_RESULTS).collect();
    }
    let mut by_trigger = Vec::new();
    let mut by_name = Vec::new();
    let mut by_text = Vec::new();

    for (at, hit) in among {
        if hit.trigger.to_lowercase().contains(&needle) {
            by_trigger.push(at);
            if by_trigger.len() == MAX_RESULTS {
                return by_trigger;
            }
        } else if by_trigger.len() + by_name.len() >= MAX_RESULTS {
            continue;
        } else if hit.name.as_ref().is_some_and(|name| name.to_lowercase().contains(&needle)) {
            by_name.push(at);
        } else if by_trigger.len() + by_name.len() + by_text.len() < MAX_RESULTS
            && hit.preview.to_lowercase().contains(&needle)
        {
            by_text.push(at);
        }
    }

    by_trigger.extend(by_name.into_iter().chain(by_text).take(MAX_RESULTS - by_trigger.len()));
    by_trigger
}

/// The folder that what is typed names: the one called just that, or else the first in order. Not one
/// that has everything in it, which would leave the same.
pub fn folder_named(entries: &[Hit], query: &str) -> Option<String> {
    let typed = folded(query.trim());
    let names: BTreeSet<&str> = entries.iter().filter_map(|hit| hit.folder.as_deref()).collect();
    let named = names.into_iter().filter(|name| begins(name, query)).min_by_key(|name| (folded(name) != typed, folded(name)))?;
    entries.iter().any(|hit| hit.folder.as_deref() != Some(named)).then(|| named.to_owned())
}

/// The prefix that all the triggers of a folder have, if it is one.
pub fn shared_prefix(entries: &[Hit], folder: &str) -> Option<String> {
    let mut prefixes = entries.iter().filter(|hit| hit.folder.as_deref() == Some(folder)).map(|hit| split_trigger(&hit.trigger).0);
    let first = prefixes.next()?;
    prefixes.all(|prefix| prefix == first).then_some(first)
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
/// Use the same contextual lowercasing as the filter (including Greek final sigma).
/// Only map offsets back for letters that change length when lowercased.
pub fn find_ignoring_case(text: &str, needle: &str) -> Vec<std::ops::Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let lower = text.to_lowercase();
    if text.is_ascii() || text.chars().all(|c| c.to_lowercase().map(char::len_utf8).sum::<usize>() == c.len_utf8()) {
        return lower.match_indices(needle).map(|(at, found)| at..at + found.len()).collect();
    }
    let mut from: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        for l in c.to_lowercase() {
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
        Hit { entry: None, trigger: trigger.into(), name: name.map(Into::into), preview: preview.into(), live: false, folder: None }
    }

    fn inside(folder: &str, trigger: &str) -> Hit {
        Hit { folder: Some(folder.into()), ..hit(trigger, None, "") }
    }

    #[test]
    fn a_folder_is_found_by_its_name_and_searched_by_itself() {
        let mut entries = vec![inside("Clientes nuevos", "/a"), inside("Clientes", ";b"), inside("Clientes nuevos", "/c"), inside("Casa", ";d")];
        let named = |query| folder_named(&entries, query);
        assert_eq!(named("cl").as_deref(), Some("Clientes"));
        assert_eq!(named("NUEV").as_deref(), Some("Clientes nuevos"));
        assert_eq!(named("clientes ").as_deref(), Some("Clientes"));
        assert_eq!(named("c"), None);
        assert_eq!(hits(&entries, Some("Clientes nuevos"), ""), [0, 2]);
        assert_eq!(hits(&entries, Some("Clientes nuevos"), "c"), [2]);
        assert_eq!(shared_prefix(&entries, "Clientes nuevos").as_deref(), Some("/"));
        entries.push(inside("Clientes nuevos", ";e"));
        assert_eq!(shared_prefix(&entries, "Clientes nuevos"), None);
        assert_eq!(folder_named(&[inside("Casa", ";d")], "casa"), None, "it would leave the same");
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
        let found = |query| hits(&entries, None, query).iter().map(|&at| entries[at].trigger.as_str()).collect::<Vec<_>>();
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
    fn a_late_trigger_and_name_displace_text_matches() {
        let mut rows: Vec<_> = (0..MAX_RESULTS + 1).map(|_| hit(":a", None, "match")).collect();
        rows.push(hit(":b", Some("Match"), ""));
        rows.push(hit(":match", None, ""));
        let found = hits(&rows, None, "match");
        assert_eq!(found.len(), MAX_RESULTS);
        assert_eq!(&found[..3], &[MAX_RESULTS + 2, MAX_RESULTS + 1, 0]);
        assert_eq!(hits(&rows, None, " "), (0..MAX_RESULTS).collect::<Vec<_>>());
    }

    #[test]
    fn finds_every_match_ignoring_case() {
        assert_eq!(find_ignoring_case("ΟΣ ΟΣ", "ος"), vec![0..4, 5..9]);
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
