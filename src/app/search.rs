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

//! Searching the library by hand: whether an expansion has the words typed, what the launcher shows for
//! them and in what order, the trigger it offers when nothing is found, and where in a text they are.
//!
//! **Not here:** gathering what can be searched ([`super::AppState::list_all`]), what else narrows the
//! list screen ([`super::AppState::list`]), and drawing either.

use std::collections::BTreeSet;
use std::ops::Range;

use super::Kind;
use super::draft::split_trigger;
use super::guess::suggest_word;
use super::words::{begins, fold, folded, in_lang, kind_name};
use crate::i18n::Lang;
use crate::yaml::model::SimpleMatch;

/// An upper bound on how many matches are held at once. High enough that no real search ever meets
/// it, low enough that one keystroke can never turn into thousands of rows.
const MAX_RESULTS: usize = 200;

/// Something that a search can be narrowed to.
#[derive(Clone, PartialEq, Debug)]
pub enum Narrow {
    /// With an empty name, what is in none.
    Folder(String),
    Kind(Kind),
    Favorites,
}

impl Narrow {
    pub fn name(&self, lang: Lang) -> &str {
        match self {
            Self::Folder(name) if name.is_empty() => lang.strings().no_folder,
            Self::Folder(name) => name,
            Self::Kind(kind) => kind_name(lang, *kind),
            Self::Favorites => in_lang(lang, "Favoritas", "Favorites", "Mga paborito", "पसंदीदा"),
        }
    }
}

/// What a search is narrowed to: one of each at most, on top of the others.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Narrowed {
    pub folder: Option<String>,
    pub kind: Option<Kind>,
    pub favorites: bool,
}

impl Narrowed {
    /// In the order they stand in the field.
    pub fn each(&self) -> [Option<Narrow>; 3] {
        [self.folder.clone().map(Narrow::Folder), self.kind.map(Narrow::Kind), self.favorites.then_some(Narrow::Favorites)]
    }

    pub fn take(&mut self, narrow: Narrow) {
        match narrow {
            Narrow::Folder(name) => self.folder = Some(name),
            Narrow::Kind(kind) => self.kind = Some(kind),
            Narrow::Favorites => self.favorites = true,
        }
    }

    pub fn let_go(&mut self, narrow: &Narrow) {
        match narrow {
            Narrow::Folder(_) => self.folder = None,
            Narrow::Kind(_) => self.kind = None,
            Narrow::Favorites => self.favorites = false,
        }
    }

    fn keeps(&self, hit: &Hit) -> bool {
        self.folder.as_deref().is_none_or(|folder| hit.folder.as_deref().unwrap_or_default() == folder)
            && self.kind.is_none_or(|kind| kind.is(hit.dated, hit.form))
            && (!self.favorites || hit.favorite)
    }
}

/// One expansion as the launcher shows it.
#[derive(Default)]
pub struct Hit {
    /// The expansion itself. Only the tests of the search have none.
    pub entry: Option<SimpleMatch>,
    pub trigger: String,
    /// The name the user gave it, if any: drawn ahead of the text and searched like the trigger.
    pub name: Option<String>,
    pub preview: String,
    /// A date: `preview` is what it writes right now, drawn as a pill led by a clock.
    pub live: bool,
    /// There is a date in it, whether or not it is all there is.
    pub dated: bool,
    /// It asks before it writes.
    pub form: bool,
    pub favorite: bool,
    /// The folder it is in, if any.
    pub folder: Option<String>,
}

/// The words of a query, as they are looked for: every one has to be there, whole or as part of another,
/// in any order and with accents or without.
pub fn wanted(query: &str) -> Vec<String> {
    folded(query).split_whitespace().map(str::to_owned).collect()
}

/// How many of `parts`, from the first, it takes to have all the `wanted` words. `None` if they do not
/// have them.
pub fn depth<'a>(wanted: &[String], parts: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let mut missing: Vec<&str> = wanted.iter().map(String::as_str).collect();
    parts.into_iter().position(|part| {
        let part = folded(part);
        missing.retain(|word| !part.contains(word));
        missing.is_empty()
    })
}

/// Where the expansions matching the query are among those of `entries` that it is narrowed to, best first.
///
/// Matches on the trigger, on the name *and* on the replacement text, because half the time you
/// remember what the expansion says or what it is for rather than what you type. A trigger match
/// sorts first: if you typed something that looks like a trigger, that is almost certainly what you
/// meant. A name comes next, because you chose it to find this by. Words shared out among them count as
/// the last one it took.
pub fn hits(entries: &[Hit], narrowed: &Narrowed, query: &str) -> Vec<usize> {
    let words = wanted(query);
    let among = entries.iter().enumerate().filter(|(_, hit)| narrowed.keeps(hit));
    if words.is_empty() {
        return among.map(|(at, _)| at).take(MAX_RESULTS).collect();
    }
    let mut by_trigger = Vec::new();
    let mut by_name = Vec::new();
    let mut by_text = Vec::new();

    for (at, hit) in among {
        // Not further than where there is still room for what is found.
        let named = by_trigger.len() + by_name.len();
        let parts = if named >= MAX_RESULTS { 1 } else if named + by_text.len() >= MAX_RESULTS { 2 } else { 3 };
        let all = [hit.trigger.as_str(), hit.name.as_deref().unwrap_or_default(), &hit.preview];
        match depth(&words, all.into_iter().take(parts)) {
            Some(0) => by_trigger.push(at),
            Some(1) => by_name.push(at),
            Some(_) => by_text.push(at),
            None => {}
        }
        if by_trigger.len() == MAX_RESULTS {
            return by_trigger;
        }
    }

    by_trigger.extend(by_name.into_iter().chain(by_text).take(MAX_RESULTS - by_trigger.len()));
    by_trigger
}

/// What the letters typed name and a search could be narrowed to: what is called just that, or else the
/// first of the folders, the kinds and the favorites. Not one that would leave none, or the same.
pub fn named(entries: &[Hit], narrowed: &Narrowed, query: &str, lang: Lang) -> Option<Narrow> {
    let typed = folded(query.trim());
    let mut folders: Vec<&str> = entries.iter().filter_map(|hit| hit.folder.as_deref()).collect::<BTreeSet<_>>().into_iter().collect();
    folders.sort_by_cached_key(|name| folded(name));
    let folders = folders.into_iter().chain([""]).map(|name| Narrow::Folder(name.to_owned()));
    let changes = |narrow: &Narrow| {
        let mut then = narrowed.clone();
        then.take(narrow.clone());
        entries.iter().any(|hit| then.keeps(hit)) && entries.iter().any(|hit| then.keeps(hit) != narrowed.keeps(hit))
    };
    folders
        .chain(Kind::ALL.map(Narrow::Kind))
        .chain([Narrow::Favorites])
        .filter(|narrow| begins(narrow.name(lang), query) && changes(narrow))
        .min_by_key(|narrow| folded(narrow.name(lang)) != typed)
}

/// The prefix that all the triggers of a folder have, if it is one.
pub fn shared_prefix(entries: &[Hit], folder: &str) -> Option<String> {
    let mut prefixes = entries.iter().filter(|hit| hit.folder.as_deref() == Some(folder)).map(|hit| split_trigger(&hit.trigger).0);
    let first = prefixes.next()?;
    prefixes.all(|prefix| prefix == first).then_some(first)
}

/// The expansion a search that found nothing could become.
#[derive(Clone, Debug, PartialEq)]
pub struct New {
    pub trigger: String,
    /// What was typed, when it was words and not a trigger.
    pub name: Option<String>,
}

#[cfg(test)]
impl From<&str> for New {
    fn from(trigger: &str) -> Self {
        Self { trigger: trigger.to_owned(), name: None }
    }
}

/// What was typed made into an expansion: one word is its trigger, and several are its name, with a
/// trigger out of them that is not among `taken`. `None` when neither can be.
pub fn new_expansion(query: &str, prefix: &str, taken: &[String]) -> Option<New> {
    if let Some(trigger) = new_trigger(query, prefix) {
        return (!taken.contains(&trigger)).then_some(New { trigger, name: None });
    }
    let typed = query.trim();
    let words: Vec<&str> = typed.strip_prefix(prefix).unwrap_or(typed).split_whitespace().collect();
    let name = words.join(" ");
    let word = suggest_word(&name, prefix, taken);
    let mut letters = name.chars();
    let first = letters.next().filter(|_| !word.is_empty())?;
    Some(New { trigger: format!("{prefix}{word}"), name: Some(first.to_uppercase().chain(letters).collect()) })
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

/// Where the words of `query` turn up in `text`: byte ranges of `text`, in order and never overlapping.
/// The same test the lists filter by, so a row that a search kept shows where it was found.
pub fn find_words(text: &str, query: &str) -> Vec<Range<usize>> {
    let words = wanted(query);
    if words.is_empty() {
        return Vec::new();
    }
    let plain = folded(text);
    let mut found: Vec<Range<usize>> = words.iter().flat_map(|word| plain.match_indices(word.as_str()).map(|(at, word)| at..at + word.len())).collect();
    if found.is_empty() {
        return found;
    }
    found.sort_by_key(|at| (at.start, at.end));
    if !text.is_ascii() {
        // The letter of `text` that each byte of `plain` comes from, with the accents written after it.
        let mut from: Vec<Range<usize>> = Vec::with_capacity(plain.len());
        for (at, c) in text.char_indices() {
            let letter = at..at + c.len_utf8();
            let wide = fold(c).map(char::len_utf8).sum();
            if wide == 0 {
                let last = from.last().map_or(0, |last| last.start);
                from.iter_mut().rev().take_while(|before| before.start == last).for_each(|before| before.end = letter.end);
            }
            from.extend(std::iter::repeat_n(letter, wide));
        }
        for at in &mut found {
            *at = from[at.start].start..from[at.end - 1].end;
        }
    }
    found.dedup_by(|next, before| {
        let over = next.start < before.end;
        if over {
            before.end = before.end.max(next.end);
        }
        over
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(trigger: &str, name: Option<&str>, preview: &str) -> Hit {
        Hit { entry: None, trigger: trigger.into(), name: name.map(Into::into), preview: preview.into(), ..Hit::default() }
    }

    fn inside(folder: &str, trigger: &str) -> Hit {
        Hit { folder: Some(folder.into()), ..hit(trigger, None, "") }
    }

    #[test]
    fn a_folder_is_found_by_its_name_and_searched_by_itself() {
        let mut entries = vec![inside("Clientes nuevos", "/a"), inside("Clientes", ";b"), inside("Clientes nuevos", "/c"), inside("Casa", ";d")];
        let folder = |name: &str| Narrow::Folder(name.into());
        let everything = Narrowed::default();
        let find = |query| named(&entries, &everything, query, Lang::Es);
        assert_eq!(find("cl"), Some(folder("Clientes")));
        assert_eq!(find("NUEV"), Some(folder("Clientes nuevos")));
        assert_eq!(find("clientes "), Some(folder("Clientes")));
        assert_eq!(find("c"), None);
        let new = Narrowed { folder: Some("Clientes nuevos".into()), ..everything.clone() };
        assert_eq!(hits(&entries, &new, ""), [0, 2]);
        assert_eq!(hits(&entries, &new, "c"), [2]);
        assert_eq!(named(&entries, &new, "clientes", Lang::Es), Some(folder("Clientes")), "another folder comes in its place");
        assert_eq!(named(&entries, &new, "nuevos", Lang::Es), None);
        assert_eq!(shared_prefix(&entries, "Clientes nuevos").as_deref(), Some("/"));
        entries.push(inside("Clientes nuevos", ";e"));
        assert_eq!(shared_prefix(&entries, "Clientes nuevos"), None);
        assert_eq!(named(&[inside("Casa", ";d")], &everything, "casa", Lang::Es), None, "it would leave the same");
    }

    #[test]
    fn kinds_and_favorites_are_found_by_their_name_and_add_up() {
        let entries = [
            Hit { dated: true, favorite: true, ..hit(";a", None, "") },
            Hit { form: true, ..inside("Preguntas", ";b") },
            Hit { form: true, favorite: true, ..hit(";c", None, "") },
            hit(";d", None, ""),
        ];
        let mut now = Narrowed::default();
        let find = |now: &Narrowed, query| named(&entries, now, query, Lang::Es);
        assert_eq!(find(&now, "fecha"), Some(Narrow::Kind(Kind::Dates)));
        assert_eq!(find(&now, "hora"), Some(Narrow::Kind(Kind::Dates)));
        assert_eq!(find(&now, "solo"), Some(Narrow::Kind(Kind::Plain)));
        assert_eq!(find(&now, "sin c"), Some(Narrow::Folder(String::new())));
        assert_eq!(find(&now, "preg"), Some(Narrow::Folder("Preguntas".into())), "folders go first");
        assert_eq!(find(&now, "con preguntas"), Some(Narrow::Kind(Kind::Questions)));
        assert_eq!(named(&entries, &now, "favo", Lang::En), Some(Narrow::Favorites));
        now.take(find(&now, "fav").unwrap());
        assert_eq!(hits(&entries, &now, ""), [0, 2]);
        assert_eq!(find(&now, "fav"), None);
        assert_eq!(find(&now, "solo"), None, "it would leave none");
        now.take(find(&now, "con preg").unwrap());
        assert_eq!(hits(&entries, &now, ""), [2]);
        assert_eq!(now.each(), [None, Some(Narrow::Kind(Kind::Questions)), Some(Narrow::Favorites)]);
        now.let_go(&Narrow::Favorites);
        assert_eq!(hits(&entries, &now, ""), [1, 2]);
        now.take(Narrow::Folder(String::new()));
        assert_eq!(hits(&entries, &now, ""), [2]);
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
        let found = |query| hits(&entries, &Narrowed::default(), query).iter().map(|&at| entries[at].trigger.as_str()).collect::<Vec<_>>();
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
        let found = hits(&rows, &Narrowed::default(), "match");
        assert_eq!(found.len(), MAX_RESULTS);
        assert_eq!(&found[..3], &[MAX_RESULTS + 2, MAX_RESULTS + 1, 0]);
        assert_eq!(hits(&rows, &Narrowed::default(), " "), (0..MAX_RESULTS).collect::<Vec<_>>());
    }

    #[test]
    fn words_that_found_nothing_become_a_name_with_its_trigger() {
        let taken = [";aviso".to_owned(), ";firma".to_owned()];
        let made = |query| new_expansion(query, ";", &taken).map(|new| (new.trigger, new.name.unwrap_or_default()));
        let is = |trigger: &str, name: &str| Some((trigger.to_owned(), name.to_owned()));
        assert_eq!(made("recordatorio"), is(";recordatorio", ""));
        assert_eq!(made("firma"), None, "there is one already");
        assert_eq!(made("  cobro  de abril "), is(";cobro", "Cobro de abril"));
        assert_eq!(made("aviso de entrega"), is(";aviso2", "Aviso de entrega"));
        assert_eq!(made(";último pago"), is(";ultimo", "Último pago"));
        assert_eq!(made("de la"), None, "nothing to type it with");
        assert_eq!(made(";"), is(";;", ""), "a symbol is a word too");
        assert_eq!(made("   "), None);
    }

    #[test]
    fn finds_every_match_ignoring_case() {
        assert_eq!(find_words("ΟΣ ΟΣ", "ος"), vec![0..4, 5..9]);
        assert_eq!(find_words("Firma: firma", "firma"), vec![0..5, 7..12]);
        assert_eq!(find_words("abc", ""), Vec::<Range<usize>>::new());
        assert_eq!(find_words("abc", "x"), Vec::<Range<usize>>::new());
    }

    #[test]
    fn what_is_typed_without_accents_or_in_another_order_is_found() {
        let entries = [
            hit(";lunes", Some("Reunión del lunes"), "Nos vemos a las diez."),
            hit(";prop", Some("Seguimiento de propuesta"), "Quedo atento a su respuesta."),
            hit(";sol", None, "La re\u{75}nio\u{301}n es mañana"),
            hit(";hi", None, "नमस्ते, कल मिलते हैं"),
        ];
        let found = |query| hits(&entries, &Narrowed::default(), query);
        assert_eq!(found("reunion"), [0, 2], "also when the accent is written on its own");
        assert_eq!(found("REUNIÓN"), [0, 2]);
        assert_eq!(found("propuesta seguimiento"), [1]);
        assert_eq!(found("respuesta propuesta"), [1], "one in the name and one in the text");
        assert_eq!(found("prop atento"), [1], "one in the trigger and one in the text");
        assert!(found("propuesta lunes").is_empty(), "every word has to be there");
        assert_eq!(found("कल"), [3]);
        assert!(found("मलत").is_empty(), "the signs of Hindi are letters");
    }

    #[test]
    fn words_shared_out_come_after_those_that_are_together() {
        let entries = [hit(";a", Some("Cobro"), "de abril"), hit(";b", Some("Abril, cobro"), ""), hit(";cobro-abril", None, "")];
        assert_eq!(hits(&entries, &Narrowed::default(), "cobro abril"), [2, 1, 0]);
    }

    #[test]
    fn every_word_found_is_marked_in_the_letters_there_are() {
        let marked = |text: &str, query| find_words(text, query).into_iter().map(|at| text[at].to_owned()).collect::<Vec<_>>();
        assert_eq!(marked("Reunión del lunes", "lunes reunion"), ["Reunión", "lunes"]);
        assert_eq!(marked("reunio\u{301}n", "reunio"), ["reunio\u{301}"]);
        assert_eq!(marked("Mañana", "man anan"), ["Mañan"], "one over the other is one");
        assert_eq!(marked("Seguimiento", "propuesta seguim"), ["Seguim"]);
    }

    #[test]
    fn ranges_land_on_the_original_text_when_lowercasing_changes_lengths() {
        // «İ» is two bytes and lowercases to three: the range must still cut the original cleanly.
        let text = "İstanbul Ñandú";
        let found = find_words(text, "ñandú");
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].clone()], "Ñandú");
        let found = find_words(text, "stan");
        assert_eq!(&text[found[0].clone()], "stan");
    }
}
