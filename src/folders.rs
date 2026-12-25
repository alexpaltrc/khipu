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

//! Folder metadata and prefix changes, derived from the real triggers rather than a second setting.
//! Plans never change a file. AppState validates and saves them; the UI only previews them.
//! Matches the editor cannot safely represent are preserved and still reserve their triggers.

use crate::{settings::Settings, yaml::model::MatchEntry};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The key two triggers share when the typing watch would treat them as one.
pub fn reservation(trigger: &str) -> String {
    khipu_typing::trigger_key(trigger)
}

#[derive(Default, Clone)]
pub struct FolderInfo {
    pub count: usize,
    pub prefixes: BTreeSet<String>,
}

pub fn prefix(trigger: &str) -> &str {
    let end = trigger.char_indices().find(|(_, c)| c.is_alphanumeric())
        .map_or(trigger.len(), |(i, _)| i);
    &trigger[..end]
}

/// Whether a trigger has a word a prefix could sit in front of. `":hola"` has one; `":--"`, `":_"`
/// and `":—"` do not.
///
/// A trigger made only of symbols has no separable prefix: nothing in it says where one would end.
/// Every prefix operation therefore skips it rather than guessing — replacing "its prefix" would
/// either leave nothing at all or staple a second prefix onto the whole trigger. Same rule as
/// [`crate::app::draft::split_trigger`], which is what lets such a trigger be created.
pub fn has_word(trigger: &str) -> bool {
    trigger.chars().any(char::is_alphanumeric)
}

/// What a new prefix in Ajustes makes of one trigger, or `None` to leave it as it is.
///
/// The prefix a trigger carries is the one it was made with, which Khipu knows only when the
/// change happened in this run (`before`). Otherwise it is the run of symbols in front, which
/// covers `:`, `;`, `//` and the like, but not a prefix with letters in it: libraries carried over
/// from other tools use `xfirma`-style triggers, and nothing in `xfirma` says where `x` ends. So:
///
/// - the known prefix, when the trigger starts with it, is replaced exactly, the rest untouched
///   (`:-hola` keeps its dash);
/// - a trigger that already starts with the new prefix is left alone, so a prefix with letters
///   does not stack up on every press (`xfirma`, `xxfirma`, ...);
/// - otherwise the symbols in front are replaced, as always, and a bare word gets the prefix put
///   in front of it;
/// - a trigger with no word in it, or with no word left after its prefix, is never touched.
pub fn retarget(trigger: &str, before: Option<&str>, new: &str) -> Option<String> {
    if !has_word(trigger) || new.is_empty() {
        return None;
    }
    if let Some(old) = before.filter(|old| !old.is_empty() && *old != new)
        && let Some(rest) = trigger.strip_prefix(old)
    {
        return has_word(rest).then(|| format!("{new}{rest}")).filter(|t| t != trigger);
    }
    if new.chars().any(char::is_alphanumeric) && trigger.starts_with(new) {
        return None;
    }
    let renamed = format!("{new}{}", &trigger[prefix(trigger).len()..]);
    (renamed != trigger).then_some(renamed)
}

pub fn summarize(entries: &[MatchEntry], settings: &Settings) -> BTreeMap<String, FolderInfo> {
    let mut folders = BTreeMap::<String, FolderInfo>::new();
    for entry in entries.iter().filter(|e| e.is_safely_editable()) {
        if let Some(name) = settings.folder_of(entry.trigger_str()) {
            let info = folders.entry(name.to_owned()).or_default();
            info.count += 1;
            // Counted like any other expansion, but a symbol-only trigger contributes no prefix:
            // listing `:--` as a prefix would offer to change something the change then skips.
            if has_word(entry.trigger_str()) {
                info.prefixes.insert(prefix(entry.trigger_str()).to_owned());
            }
        }
    }
    folders
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rename {
    pub index: usize,
    pub old: String,
    pub new: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PrefixError {
    Invalid,
    Collision(String),
}

/// Checks the entire resulting namespace, including plural triggers on advanced matches.
/// Unrelated duplicate triggers in hand-edited YAML do not block a change elsewhere.
pub fn plan(entries: &[MatchEntry], settings: &Settings, folder: &str, new_prefix: &str)
    -> Result<Vec<Rename>, PrefixError>
{
    if new_prefix.is_empty() || new_prefix.chars().count() > 8
        || new_prefix.chars().any(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_control()) {
        return Err(PrefixError::Invalid);
    }
    let mut renames = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if !entry.is_safely_editable() || settings.folder_of(entry.trigger_str()) != Some(folder) {
            continue;
        }
        let old = entry.trigger_str();
        // Left exactly as it is, and deliberately not an error: one `:--` in a folder used to
        // refuse the whole folder's prefix change, in a message that said the trigger was empty.
        if !has_word(old) { continue; }
        let word = &old[prefix(old).len()..];
        let new = format!("{new_prefix}{word}");
        if new != old { renames.push(Rename { index, old: old.to_owned(), new }); }
    }
    let changed: HashSet<usize> = renames.iter().map(|r| r.index).collect();
    let mut reserved = HashSet::<String>::new();
    for (index, entry) in entries.iter().enumerate() {
        if changed.contains(&index) { continue; }
        if !entry.trigger_str().is_empty() { reserved.insert(reservation(entry.trigger_str())); }
        if let MatchEntry::Advanced(value) = entry
            && let Some(triggers) = value.get("triggers").and_then(|v| v.as_sequence())
        {
            reserved.extend(triggers.iter().filter_map(|v| v.as_str()).map(reservation));
        }
    }
    for rename in &renames {
        if !reserved.insert(reservation(&rename.new)) { return Err(PrefixError::Collision(rename.new.clone())); }
    }
    Ok(renames)
}

/// Rebuilds assignments from a snapshot: chained renames must not overwrite another assignment.
pub fn apply_assignments(settings: &mut Settings, renames: &[Rename]) {
    let map: HashMap<&str, &str> = renames.iter().map(|r| (r.old.as_str(), r.new.as_str())).collect();
    settings.folder_by_trigger = settings.folder_by_trigger.iter().map(|(trigger, folder)| {
        (map.get(trigger.as_str()).copied().unwrap_or(trigger).to_owned(), folder.clone())
    }).collect();
    settings.favorites = settings.favorites.iter()
        .map(|trigger| map.get(trigger.as_str()).copied().unwrap_or(trigger).to_owned())
        .collect();
}

/// The folder a new trigger looks like it belongs in: the one whose expansions start with the most
/// of its word, at least [`GUESS_MIN`] letters of it, ignoring the prefix and capitals. `None` when
/// nothing is that close, or when two folders are equally close: a guess that could be either is
/// not one.
pub fn guess(trigger: &str, settings: &Settings) -> Option<String> {
    let word = |t: &str| t[prefix(t).len()..].to_lowercase();
    let new = word(trigger);
    let mut best: Option<(usize, &str)> = None;
    let mut tied = false;
    for (other, folder) in &settings.folder_by_trigger {
        let shared = new.chars().zip(word(other).chars()).take_while(|(a, b)| a == b).count();
        if shared < GUESS_MIN {
            continue;
        }
        match best {
            Some((n, f)) if shared < n || (shared == n && f == folder.as_str()) => {}
            Some((n, _)) if shared == n => tied = true,
            _ => {
                best = Some((shared, folder.as_str()));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(_, f)| f.to_owned())
}

/// The folder somebody means by `typed`: the one of `names` it is, in any case, or a new one.
pub fn named(names: &[String], typed: &str) -> String {
    names.iter().find(|f| f.to_lowercase() == typed.to_lowercase()).map_or_else(|| typed.to_owned(), Clone::clone)
}

/// Somewhere expansions can be moved to.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Folder(String),
    /// «Sin carpeta».
    Loose,
    /// A folder that does not exist yet.
    New(String),
}

/// Where `triggers` can go, best first, and whether each place would take them: the folder they are
/// all in already is among them, so it can be shown, and takes nothing.
///
/// The folders used lately (`recent`, last first) come before the rest of `names` as they stand;
/// «Sin carpeta», which the screen calls `loose`, only when any of them is in a folder. `query`
/// narrows them, and one that names no folder is offered as a new one.
#[cfg_attr(not(test), expect(dead_code, reason = "for the library screen"))]
pub fn places(
    settings: &Settings,
    names: &[String],
    triggers: &[String],
    recent: &[String],
    query: &str,
    loose: &str,
) -> Vec<(Place, bool)> {
    let mut homes = triggers.iter().map(|t| settings.folder_of(t));
    let first = homes.next().flatten();
    let shared = first.filter(|_| homes.all(|home| home == first));
    let query = query.trim();
    let wanted = query.to_lowercase();
    let shown = |name: &str| wanted.is_empty() || name.to_lowercase().contains(&wanted);

    let lately = recent.iter().filter(|r| names.contains(r));
    let mut places: Vec<(Place, bool)> = lately
        .chain(names.iter().filter(|f| !recent.contains(f)))
        .filter(|f| shown(f))
        .map(|f| (Place::Folder(f.clone()), shared != Some(f.as_str())))
        .collect();
    if triggers.iter().any(|t| settings.folder_of(t).is_some()) && shown(loose) {
        places.push((Place::Loose, true));
    }
    if !wanted.is_empty() && !names.iter().any(|f| f.trim().to_lowercase() == wanted) {
        places.push((Place::New(query.to_owned()), true));
    }
    places
}

/// How many letters a new trigger must share with a filed one before its folder is guessed.
/// Three: `cli` says «cliente», `co` could be anything.
pub const GUESS_MIN: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::SimpleMatch;

    /// A new prefix of any kind, symbols or letters, known or not.
    #[test]
    fn retarget_handles_every_kind_of_prefix() {
        // The everyday case, and what is already done.
        assert_eq!(retarget(":hola", None, ";").as_deref(), Some(";hola"));
        assert_eq!(retarget(";hola", None, ";"), None);
        assert_eq!(retarget("//hola", None, "!"), Some("!hola".into()));
        // No word, nothing to do: `:--`, `!!`, `:-)`.
        for t in [":--", "!!", ":-)", ";"] {
            assert_eq!(retarget(t, None, ";"), None, "{t}");
            assert_eq!(retarget(t, Some(":"), "x"), None, "{t}");
        }
        // A prefix with letters does not stack up on a second press.
        assert_eq!(retarget(":firma", Some(":"), "x").as_deref(), Some("xfirma"));
        assert_eq!(retarget("xfirma", None, "x"), None);
        assert_eq!(retarget("zzfirma", None, "zz"), None);
        // Leaving a prefix with letters, known from this run: replaced exactly.
        assert_eq!(retarget("zzfirma", Some("zz"), ";").as_deref(), Some(";firma"));
        assert_eq!(retarget("xfirma", Some("x"), ":").as_deref(), Some(":firma"));
        // ... and a trigger that is nothing but that prefix keeps it.
        assert_eq!(retarget("zz", Some("zz"), ";"), None);
        // A known prefix comes off exactly, so what follows it stays.
        assert_eq!(retarget(":-hola", Some(":"), ";").as_deref(), Some(";-hola"));
        // A trigger the known prefix does not start falls back to its symbols.
        assert_eq!(retarget("//hola", Some(":"), ";").as_deref(), Some(";hola"));
        // Hindi and accents are words too.
        assert_eq!(retarget(":नमस्ते", None, ";").as_deref(), Some(";नमस्ते"));
        assert_eq!(retarget(":ñandú", Some(":"), "zz").as_deref(), Some("zzñandú"));
    }
    fn entry(trigger: &str) -> MatchEntry {
        MatchEntry::Simple(SimpleMatch { trigger: trigger.into(), replace: "Texto 🥳".into(), vars: vec![], label: None })
    }
    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.set_folder(":hola", Some("A".into()));
        settings.set_folder("::adiós", Some("A".into()));
        settings.set_folder(":fuera", Some("B".into()));
        settings
    }

    #[test]
    fn scope_unicode_and_mixed_prefixes() {
        let entries = vec![entry(":hola"), entry("::adiós"), entry(":fuera")];
        let mut settings = settings();
        let info = summarize(&entries, &settings);
        assert_eq!(info["A"].count, 2);
        assert_eq!(info["A"].prefixes.len(), 2);
        let changes = plan(&entries, &settings, "A", "//").unwrap();
        assert_eq!(changes.iter().map(|r| r.new.as_str()).collect::<Vec<_>>(), ["//hola", "//adiós"]);
        apply_assignments(&mut settings, &changes);
        assert_eq!(settings.folder_of("//adiós"), Some("A"));
        assert_eq!(settings.folder_of(":fuera"), Some("B"));
        assert_eq!(settings.folder_of("::adiós"), None);
    }

    #[test]
    fn collision_outside_folder_and_advanced_aliases() {
        for extra in [entry(";hola"), MatchEntry::Advanced(serde_norway::from_str("triggers: [';hola', ':alias']\nreplace: advanced\n").unwrap())] {
            assert_eq!(plan(&[entry(":hola"), extra], &settings(), "A", ";"), Err(PrefixError::Collision(";hola".into())));
        }
    }

    #[test]
    fn collapsing_prefixes_cannot_merge_two_expansions() {
        let mut s = settings();
        s.set_folder("::hola", Some("A".into()));
        assert!(matches!(plan(&[entry(":hola"), entry("::hola")], &s, "A", ";"), Err(PrefixError::Collision(_))));
    }

    /// `:--` has no word, so there is nothing to re-prefix. It used to refuse the whole folder's
    /// change with a message saying the trigger was empty; now it simply keeps what it has, and
    /// the expansions around it are renamed as asked.
    #[test]
    fn a_symbol_only_trigger_is_skipped_rather_than_refusing_the_whole_folder() {
        let entries = vec![entry(":hola"), entry(":--"), entry(":_")];
        let mut settings = settings();
        settings.set_folder(":--", Some("A".into()));
        settings.set_folder(":_", Some("A".into()));
        let changes = plan(&entries, &settings, "A", ";").unwrap();
        assert_eq!(changes.iter().map(|r| r.new.as_str()).collect::<Vec<_>>(), [";hola"]);
        // Counted in the folder, but contributing no prefix to offer changing.
        let info = summarize(&entries, &settings);
        assert_eq!(info["A"].count, 3);
        assert_eq!(info["A"].prefixes.iter().map(String::as_str).collect::<Vec<_>>(), [":"]);
    }

    #[test]
    fn rejects_invalid_prefix_and_preserves_advanced_entries() {
        for p in ["", "texto", ": ", "\n", "123", ":::::::::"] {
            assert_eq!(plan(&[entry(":hola")], &settings(), "A", p), Err(PrefixError::Invalid));
        }
        let advanced = MatchEntry::Advanced(serde_norway::from_str("trigger: ':hola'\nreplace: text\nword: true\n").unwrap());
        assert!(plan(&[advanced], &settings(), "A", ";").unwrap().is_empty());
        assert!(plan(&[entry(":hola")], &settings(), "A", ":").unwrap().is_empty());
    }

    /// A new trigger goes where the ones most like it are, whatever its prefix or capitals, and
    /// nowhere when it is not like anything or like two folders equally.
    #[test]
    fn a_new_trigger_is_guessed_into_the_folder_of_its_kind() {
        let mut s = Settings::default();
        s.set_folder(";cliente", Some("Clientes".into()));
        s.set_folder(";clivip", Some("Clientes".into()));
        s.set_folder(";correo", Some("Correos".into()));
        s.set_folder(";cobro", Some("Facturas".into()));
        s.set_folder(";clima", Some("Casa".into()));
        assert_eq!(guess(":Clientenuevo", &s).as_deref(), Some("Clientes"));
        assert_eq!(guess(";corr", &s).as_deref(), Some("Correos"));
        // `cli` is as close to «clima» as to «cliente»: no guess. `clie` settles it.
        assert_eq!(guess(";cli", &s), None);
        assert_eq!(guess(";clie", &s).as_deref(), Some("Clientes"));
        // Two letters are not enough, and nothing alike is nothing.
        assert_eq!(guess(";co", &s), None);
        assert_eq!(guess(";hola", &s), None);
    }

    #[test]
    fn a_folder_typed_in_another_case_is_the_one_there_is() {
        let names = ["Clientes".to_string()];
        assert_eq!(named(&names, "CLIENTES"), "Clientes");
        assert_eq!(named(&names, "Ventas"), "Ventas");
    }

    /// The last used first, the rest as listed; the one they are in is shown and takes nothing.
    #[test]
    fn places_to_move_to_come_with_the_last_used_first() {
        let mut s = Settings::default();
        s.set_folder(":a", Some("Casa".into()));
        let names = ["Casa", "Trabajo", "Viajes"].map(String::from);
        let folder = |name: &str| Place::Folder(name.into());
        let find = |triggers: &[&str], query: &str| {
            let triggers: Vec<String> = triggers.iter().map(|t| t.to_string()).collect();
            let recent = ["Viajes".to_string(), "Borrada".to_string()];
            places(&s, &names, &triggers, &recent, query, "Sin carpeta")
        };
        assert_eq!(
            find(&[":a"], ""),
            [(folder("Viajes"), true), (folder("Casa"), false), (folder("Trabajo"), true), (Place::Loose, true)]
        );
        // One in a folder and one in none share no home, and one in none has nowhere to come out of.
        assert_eq!(find(&[":a", ":b"], "cas"), [(folder("Casa"), true), (Place::New("cas".into()), true)]);
        assert_eq!(find(&[":b"], "sin"), [(Place::New("sin".into()), true)]);
        assert_eq!(find(&[":a"], " casa "), [(folder("Casa"), false)]);
    }
}
