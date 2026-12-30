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

//! The list as the screens draw it, derived once from the expansions and their folders and kept until
//! one of them changes; and the same expansions as the launcher searches them.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::AppState;
use crate::app::search::{self, Hit};
use crate::folders::{self, FolderInfo};
use crate::i18n::Lang;
use crate::yaml::model::MatchEntry;

/// Far more characters than any row can display, so the width-aware trim the label does afterwards
/// still has plenty to work with.
const PREVIEW_MAX_CHARS: usize = 200;

/// Shortens `s` to `max_chars` characters, adding an ellipsis if anything was cut. Counts
/// characters rather than bytes, so it can never split one in half.
pub fn truncate(s: &str, max_chars: usize) -> String {
    let Some((end, _)) = s.char_indices().nth(max_chars) else { return s.to_owned() };
    let mut out = String::with_capacity(end + '…'.len_utf8());
    out.push_str(&s[..end]);
    out.push('…');
    out
}

/// What an expansion does besides writing its text. One that asks and has a date is of both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Dates,
    Questions,
    Plain,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Dates, Self::Questions, Self::Plain];

    /// Whether an expansion is of this kind, from what there is in it.
    pub fn is(self, dated: bool, form: bool) -> bool {
        match self {
            Self::Dates => dated,
            Self::Questions => form,
            Self::Plain => !dated && !form,
        }
    }
}

/// One expansion as the list draws it.
#[derive(Default)]
pub struct ListRow {
    pub trigger: String,
    /// What the user calls it, if they named it: drawn ahead of the text, and searched like it.
    pub name: Option<String>,
    /// The replacement, already shortened. Hard-capped here rather than at the widget:
    /// `Label::truncate` does the final width-aware trim, but it has to lay the text out to know
    /// where to cut, so handing it a multi-kilobyte replacement would make the row pay for glyphs
    /// nobody can see.
    pub preview: String,
    /// Switched off: kept, drawn dimmer, and absent from typing and from the launcher.
    pub off: bool,
    /// Starred: a filled star on its row, and ahead of the rest in the list and the launcher.
    pub favorite: bool,
    /// A form: it asks for its blanks before it writes, so its card wears a quiet mark that says so.
    pub form: bool,
    /// A date: `preview` is what it writes right now, drawn as a pill led by a clock.
    pub live: bool,
    /// There is a date in it, whether or not it is all there is.
    pub dated: bool,
}


/// Everything the list screen needs, derived once from the expansions and the folder assignments.
///
/// Rebuilt only when something it depends on actually changes (see [`AppState::list`]). Deriving it
/// per frame instead meant re-reading every expansion, re-rendering every preview and re-sorting
/// every folder sixty times a second just to draw a list that had not moved — invisible at a dozen
/// expansions, and several milliseconds of pure waste at a few thousand.
#[derive(Default)]
pub struct ListCache {
    /// Folder navigation is rebuilt with the list, never re-sorted on every repaint.
    pub folder_names: Vec<String>,
    pub folders: BTreeMap<String, FolderInfo>,
    pub rows: Vec<ListRow>,
    /// Every index into `rows`, in order: what the list shows with no folder picked. Kept so that
    /// case can be lent out like the other two instead of being counted out afresh every frame.
    pub all: Vec<usize>,
    /// Folder name → indices into `rows`, in the A→Z order folders are shown in.
    pub grouped: Vec<(String, Vec<usize>)>,
    /// Indices into `rows` for the expansions that belong to no folder.
    pub ungrouped: Vec<usize>,
    /// Expansions in the file, including the ones this list never shows — so the screen can tell
    /// "you have none yet" apart from "your search matched none".
    pub total_entries: usize,
    /// Whether any row is a date, whose text goes stale as the minutes pass; see [`clock_minute`].
    pub live: bool,
}

impl ListCache {
    /// Which rows are shown, in the order the file has them: with a folder picked its own, and with
    /// an empty name the ones in none. Lent from the cache's own grouping, so a frame costs neither
    /// a scan of the expansions nor a copy of the indices; `favorites` and `kind` narrow whatever the
    /// folder shows, and only then is a list of its own built.
    pub fn shown(&self, folder: Option<&str>, kind: Option<Kind>, favorites: bool) -> Cow<'_, [usize]> {
        let shown: &[usize] = match folder {
            None => &self.all,
            Some("") => &self.ungrouped,
            Some(folder) => {
                self.grouped.iter().find(|(name, _)| name == folder).map_or(&[], |(_, rows)| rows)
            }
        };
        if favorites || kind.is_some() {
            let stays = |row: &ListRow| (!favorites || row.favorite) && kind.is_none_or(|kind| kind.is(row.dated, row.form));
            shown.iter().copied().filter(|&i| stays(&self.rows[i])).collect()
        } else {
            shown.into()
        }
    }

    /// The triggers a Shift-click range is allowed to run over: `shown`, in the order it is drawn.
    ///
    /// Built at the moment of the click rather than kept beside the list: a range is only ever needed
    /// on the frame a row is actually clicked, which is at most one row in the whole list.
    pub fn triggers(&self, shown: &[usize]) -> Vec<String> {
        shown.iter().map(|&i| self.rows[i].trigger.clone()).collect()
    }
}

/// What the cached list was built from. Anything that can change the list changes this, so a stale
/// cache cannot survive.
#[derive(PartialEq)]
pub(super) struct ListCacheKey {
    revision: u64,
    search: String,
    lang: Lang,
    /// Belt and braces alongside `revision`: even if some future edit path forgot to bump the
    /// revision, adding or removing an expansion or a folder assignment still invalidates the cache.
    entry_count: usize,
    folder_assignment_count: usize,
    /// The minute it was built in, so a date row never shows a time already gone: see
    /// [`clock_minute`].
    minute: u64,
}

/// The minutes since 1970. The list is rebuilt when it turns, which keeps its date rows true: every
/// time zone sits a whole number of minutes from UTC, so a local minute turns when this one does.
/// One rebuild a minute, and only while the list is on screen, which asks for it
/// when it shows a date, see [`seconds_to_next_minute`].
fn clock_minute() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 60)
}

/// How long until [`clock_minute`] turns.
pub fn seconds_to_next_minute() -> Duration {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Duration::from_secs(60) - Duration::from_millis((now.as_millis() % 60_000) as u64)
}

impl AppState {
    /// Every expansion this app manages, as trigger, name and one-line preview, for the search window.
    /// The ones switched off are left out: the launcher fires expansions, and these do not fire.
    ///
    /// Starred ones come first. The launcher ranks by what the query matched and keeps this order
    /// inside each rank, so a star lifts an expansion among its equals without beating a trigger typed
    /// out in full.
    pub fn list_all(&self) -> Vec<Hit> {
        let t = self.t();
        let mut hits: Vec<_> = self
            .match_file
            .entries
            .iter()
            .filter_map(|entry| match entry {
                MatchEntry::Simple(m) if !self.match_file.is_off(&m.trigger) && entry.is_safely_editable() => {
                    Some(Hit {
                        trigger: m.trigger.clone(),
                        entry: Some(m.clone()),
                        name: entry.name().map(str::to_owned),
                        // A form reads as the message it writes, its questions drawn as pills
                        // the way the editor and the list draw them.
                        preview: entry.preview(t),
                        live: entry.is_live(),
                        dated: entry.is_dated(),
                        form: m.as_form().is_some(),
                        favorite: self.settings.is_favorite(&m.trigger),
                        folder: self.settings.folder_of(&m.trigger).map(str::to_owned),
                    })
                }
                _ => None,
            })
            .collect();
        // Stable, so each half keeps the file's order.
        hits.sort_by_key(|hit| !hit.favorite);
        hits
    }

    /// The triggers of what is switched off, which [`AppState::list_all`] leaves out.
    pub fn off_triggers(&self) -> Vec<String> {
        self.match_file.entries.iter().map(MatchEntry::trigger_str).filter(|trigger| self.match_file.is_off(trigger)).map(str::to_owned).collect()
    }

    /// The list as it should be drawn, rebuilding it only if something it depends on has changed.
    /// Nothing but the copy it keeps is touched, so asking for it is no change of the model: a screen
    /// asks through [`crate::screens::Khipu::list`].
    ///
    /// Handed out behind an [`Rc`] so a caller can hold on to it while still mutating the rest of
    /// the state — selecting a row, opening the editor, deleting something — without the borrow
    /// checker forcing the whole list to be re-derived just to satisfy it.
    pub fn list(&mut self) -> Rc<ListCache> {
        self.list_at(clock_minute())
    }

    fn list_at(&mut self, minute: u64) -> Rc<ListCache> {
        let mut key = ListCacheKey {
            revision: self.list_revision,
            search: self.search.clone(),
            lang: self.settings.lang,
            entry_count: self.match_file.entries.len(),
            folder_assignment_count: self.settings.folder_by_trigger.len(),
            // Only a list showing a date has a reason to be rebuilt as the minutes turn.
            minute: if self.list_cache.as_ref().is_some_and(|c| c.live) { minute } else { 0 },
        };
        if self.list_cache_key.as_ref() == Some(&key)
            && let Some(list) = &self.list_cache
        {
            return Rc::clone(list);
        }
        // A search can reveal or hide the first date. Stamp the list we are
        // building, otherwise the very next read rebuilds it again.
        let list = Rc::new(self.build_list());
        key.minute = if list.live { minute } else { 0 };
        self.list_cache = Some(Rc::clone(&list));
        self.list_cache_key = Some(key);
        list
    }

    /// Whether there is any of these in the whole library, whatever is being looked for.
    pub fn has_any(&self, folder: Option<&str>, kind: Option<Kind>, favorites: bool) -> bool {
        self.match_file.entries.iter().filter(|entry| entry.is_safely_editable()).any(|entry| {
            let form = matches!(entry, MatchEntry::Simple(m) if m.as_form().is_some());

            folder.is_none_or(|folder| self.settings.folder_of(entry.trigger_str()).unwrap_or_default() == folder)
                && kind.is_none_or(|kind| kind.is(entry.is_dated(), form))
                && (!favorites || self.settings.is_favorite(entry.trigger_str()))
        })
    }

    fn build_list(&self) -> ListCache {
        let t = self.t();
        let wanted = search::wanted(&self.search);

        // Only text, date and form expansions are ever surfaced — anything else (shell commands, regex
        // matches, per-app conditionals, ...) stays untouched in the YAML file but out of this
        // list, by design, so coworkers only ever see the kinds they are meant to use.
        let mut rows: Vec<ListRow> = Vec::new();
        for entry in self.match_file.entries.iter().filter(|e| e.is_safely_editable()) {
            let preview = entry.preview(t);
            if !wanted.is_empty() && search::depth(&wanted, [entry.trigger_str(), entry.name().unwrap_or_default(), &preview]).is_none() {
                continue;
            }
            rows.push(ListRow {
                trigger: entry.trigger_label(),
                name: entry.name().map(str::to_owned),
                preview: truncate(&preview, PREVIEW_MAX_CHARS),
                off: self.match_file.is_off(entry.trigger_str()),
                favorite: self.settings.is_favorite(entry.trigger_str()),
                form: matches!(entry, MatchEntry::Simple(m) if m.as_form().is_some()),
                live: entry.is_live(),
                dated: entry.is_dated(),
            });
        }

        // Starred ones go to the top and what is switched off to the bottom: of the whole list, and
        // so of every folder too, since the buckets below are filled in this order. Off outranks the
        // star: an expansion that does not fire is not one to keep at hand. The sort is stable, so
        // each band keeps the file's order.
        rows.sort_by_key(|row| (row.off, !row.favorite));

        // Grouped in one pass (O(n)) rather than re-scanning the rows once per folder name
        // (O(folders × n)). `BTreeMap` also gives the A→Z folder ordering for free.
        let mut grouped: BTreeMap<String, Vec<usize>> =
            BTreeMap::new();
        let mut ungrouped: Vec<usize> = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            match self.settings.folder_of(&row.trigger) {
                // The folder name is only copied the first time it's seen, not once per row.
                Some(folder) => match grouped.get_mut(folder) {
                    Some(bucket) => bucket.push(index),
                    None => {
                        grouped.insert(folder.to_string(), vec![index]);
                    }
                },
                None => ungrouped.push(index),
            }
        }

        // The order the list is drawn in is one of `all`, `ungrouped` or a folder's bucket, picked
        // by the screen's filter: [`ListCache::shown`]. The one place that needs it as triggers
        // builds it at the moment it is asked for: [`ListCache::triggers`].
        let rows_live = rows.iter().any(|row| row.live);
        ListCache {
            folder_names: self.settings.all_folder_names(),
            folders: folders::summarize(&self.match_file.entries, &self.settings),
            all: (0..rows.len()).collect(),
            rows,
            grouped: grouped.into_iter().collect(),
            ungrouped,
            total_entries: self.match_file.entries.len(),
            live: rows_live,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_visible_date_invalidates_the_list_at_the_next_minute() {
        let mut state = super::super::sample("list-clock", &[]);
        state.match_file = crate::yaml::model::MatchFile::from_str(r#"matches:
- {trigger: ";firma", replace: "Saludos"}
- {trigger: ";hoy", replace: "{{d}}", vars: [{name: d, type: date, params: {format: "%Y-%m-%d"}}]}
"#).unwrap();
        for (query, live) in [("", true), (";firma", false), (";hoy", true)] {
            state.search_for(query);
            let list = state.list_at(10);
            assert_eq!(list.live, live);
            assert!(Rc::ptr_eq(&list, &state.list_at(10)));
            assert_eq!(!Rc::ptr_eq(&list, &state.list_at(11)), live);
        }
    }

    #[test]
    fn the_list_is_searched_by_words_without_accents_or_order() {
        let mut state = super::super::sample("list-words", &[]);
        state.match_file = crate::yaml::model::MatchFile::from_str(r#"matches:
- {trigger: ";lunes", replace: "Nos vemos a las diez", label: "Reunión del lunes"}
- {trigger: ";prop", replace: "Quedo atento", label: "Seguimiento de propuesta"}
"#).unwrap();
        for (query, found) in [("reunion", vec![";lunes"]), ("propuesta seguimiento", vec![";prop"]), ("reunion propuesta", vec![])] {
            state.search_for(query);
            let list = state.list();
            assert_eq!(list.rows.iter().map(|row| row.trigger.as_str()).collect::<Vec<_>>(), found, "{query}");
        }
    }

    #[test]
    fn the_preview_stops_at_a_character_boundary() {
        assert_eq!(truncate("Á😀Z", 2), "Á😀…");
        assert_eq!(truncate("Á😀", 2), "Á😀");
        assert_eq!(truncate("a", 0), "…");
        assert_eq!(truncate("", 0), "");
    }

    #[test]
    fn the_list_shows_what_the_folder_the_star_and_the_kind_leave() {
        let row = |trigger: &str, favorite, dated, form| ListRow { trigger: trigger.into(), favorite, dated, form, ..Default::default() };
        let list = ListCache {
            rows: vec![row(":a", true, true, true), row(":b", false, false, false), row(":c", true, false, true)],
            all: vec![0, 1, 2],
            grouped: vec![("Casa".into(), vec![1, 2])],
            ungrouped: vec![0],
            ..Default::default()
        };
        let shown = |folder, favorites| list.triggers(&list.shown(folder, None, favorites));
        assert_eq!(shown(None, false), [":a", ":b", ":c"]);
        assert_eq!(shown(None, true), [":a", ":c"]);
        assert_eq!(shown(Some(""), false), [":a"]);
        assert_eq!(shown(Some("Casa"), true), [":c"]);
        assert!(shown(Some("Borrada"), false).is_empty());
        let of = |kind, folder| list.triggers(&list.shown(folder, Some(kind), false));
        assert_eq!(of(Kind::Dates, None), [":a"]);
        assert_eq!(of(Kind::Questions, None), [":a", ":c"], "one with a date and questions is of both");
        assert_eq!(of(Kind::Questions, Some("Casa")), [":c"]);
        assert_eq!(of(Kind::Plain, None), [":b"]);
    }
}
