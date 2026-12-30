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

//! Carrying expansions between machines: writing them out to a file, and reading somebody else's
//! file back in.
//!
//! The portable folder already travels as a whole, so this is not a backup mechanism — it is for
//! the narrower, more common thing: a colleague says "send me your signatures" and you want to hand
//! over some expansions without handing over your entire configuration.
//!
//! ## Why a separate format instead of the library file
//!
//! Two reasons. Folders and stars never appear in `expansions.yml`, so a copy of it could not carry them
//! and the structure would arrive flattened. And this file announces itself with its own top-level
//! key, so it can never be mistaken for a library: one dropped into the library folder has no
//! `matches:` key and is ignored.
//!
//! It is still YAML, and still readable and hand-editable, which is the part that mattered.

use crate::yaml::model::{MatchEntry, SimpleMatch, VarEntry};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Bumped only if the shape changes in a way an older build could not read.
const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct Export {
    /// Doubles as the marker that this is one of our files at all: a YAML document without this key
    /// is rejected before anything is imported, so pointing the importer at an arbitrary file gives
    /// a clear "this isn't one of ours" rather than a confusing parse error.
    pub khipu_export: u32,
    #[serde(default)]
    pub expansions: Vec<ExportEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportEntry {
    pub trigger: String,
    pub replace: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<VarEntry>,
    /// Its name, under the library's own `label` key. Left out when it has none, so an older build
    /// reads the file as it always did, and simply leaves the name behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The folder it was filed under, if any. Recreated on import, so a shared set arrives
    /// organised the way its author left it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Switched off where it came from, and so switched off where it lands. Left out of the file
    /// when false, so an export of nothing but switched-on expansions reads as it always did,
    /// and an older build that does not know the key still reads every file this one writes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    /// Starred where it came from. Left out when false, like `off`, for the same reason.
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ImportIssue {
    Duplicate,
    Trigger,
    EdgeSpace,
    Command,
    Format,
}

pub type Issue = (usize, String, ImportIssue);

/// Review the installed library in place. Do not route it through export:
/// export intentionally omits entries the editor cannot represent.
pub fn library_issues(file: &crate::yaml::model::MatchFile) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut first = std::collections::HashMap::new();
    let mut duplicates = std::collections::BTreeSet::new();
    for (i, entry) in file.entries.iter().enumerate() {
        let trigger = entry.trigger_str();
        let reason = if matches!(entry, MatchEntry::Simple(_))
            && (trigger.trim().is_empty() || trigger.chars().any(char::is_control))
        {
            ImportIssue::Trigger
        } else if !crate::typing_watch::supported(entry) {
            match entry {
                MatchEntry::Simple(m) if m.as_form().is_none()
                    && m.vars.iter().any(|v| matches!(v.var_type.as_str(), "script" | "shell")) =>
                    ImportIssue::Command,
                _ => ImportIssue::Format,
            }
        } else {
            if !file.is_off(trigger)
                && let Some(previous) = first.insert(khipu_typing::trigger_key(trigger), i)
            {
                duplicates.insert(previous);
                duplicates.insert(i);
            }
            continue;
        };
        issues.push((i + 1, issue_label(trigger), reason));
    }
    for i in duplicates {
        issues.push((i + 1, issue_label(file.entries[i].trigger_str()), ImportIssue::Duplicate));
    }
    for (i, entry) in file.off_kept.iter().enumerate() {
        let trigger = entry.get("trigger").and_then(|v| v.as_str()).unwrap_or_default();
        let reason = if !trigger.is_empty() && file.entries.iter().any(|e| e.trigger_str() == trigger) {
            ImportIssue::Duplicate
        } else {
            ImportIssue::Format
        };
        issues.push((file.entries.len() + i + 1, issue_label(trigger), reason));
    }
    issues.sort_unstable_by_key(|item| item.0);
    issues
}

fn issue_label(trigger: &str) -> String {
    trigger.chars().filter(|c| !c.is_control()).take(48).collect()
}

/// Work only on the in-memory copy. Check compatibility before claiming triggers
/// or counting folders, so a rejected rule cannot shadow a working one.
pub fn prepare_native(existing: &[MatchEntry], export: &mut Export) -> Vec<(usize, String, ImportIssue)> {
    use khipu_typing::trigger_key;
    let mut taken: HashSet<String> = existing.iter().map(|e| trigger_key(e.trigger_str())).collect();
    let mut rejected = Vec::new();
    let mut index = 0;
    export.expansions.retain_mut(|entry| {
        index += 1;
        let trigger = entry.trigger.trim();
        let key = trigger_key(trigger);
        let candidate = SimpleMatch {
            trigger: trigger.into(),
            replace: entry.replace.clone(),
            vars: entry.vars.clone(),
            label: None,
        };
        // The v1 merge trims triggers. Do not silently change one that relies on a space.
        let reason = if trigger.is_empty() || entry.trigger.chars().any(char::is_control) {
            ImportIssue::Trigger
        } else if trigger != entry.trigger {
            ImportIssue::EdgeSpace
        } else if taken.contains(&key) {
            ImportIssue::Duplicate
        } else if let Some(spec) = crate::native_insert::form(&candidate) {
            entry.vars = vec![spec.questions()];
            taken.insert(key);
            return true;
        } else if candidate.literal_text().is_some() && !candidate.replace.contains('\0') {
            taken.insert(key);
            return true;
        } else if candidate.as_form().is_none()
            && entry.vars.iter().any(|v| matches!(v.var_type.as_str(), "shell" | "script"))
        {
            ImportIssue::Command
        } else {
            ImportIssue::Format
        };
        rejected.push((index, issue_label(trigger), reason));
        false
    });
    rejected
}

/// The largest file that is read, in bytes: room for thousands of expansions, each with pages of text.
pub const LARGEST_FILE: u64 = 32 * khipu_kit::LONGEST_TEXT as u64;

/// What went wrong, in terms the caller can turn into a sentence for the user.
pub enum TransferError {
    /// The file could not be read at all.
    Io(std::io::Error),
    /// Too large to be read, by [`LARGEST_FILE`].
    TooLarge,
    /// The file is not YAML, or not our shape.
    NotOurs,
    /// Valid, but there was nothing in it to import.
    Empty,
}

/// Builds the export document from the expansions the app actually manages.
///
/// Only the ones the list shows are included. Anything the interface deliberately hides — shell
/// commands, regex triggers, per-app rules — stays behind: exporting something the user cannot see
/// would mean handing a colleague expansions neither of them has read, and a shell command is not a
/// thing to pass around by accident.
pub fn build_export(
    entries: &[MatchEntry],
    folder_of: impl Fn(&str) -> Option<String>,
    is_off: impl Fn(&str) -> bool,
    is_favorite: impl Fn(&str) -> bool,
) -> Export {
    let expansions = entries
        .iter()
        .filter(|e| e.is_safely_editable())
        .filter_map(|e| match e {
            MatchEntry::Simple(m) => Some(ExportEntry {
                trigger: m.trigger.clone(),
                replace: m.replace.clone(),
                vars: m.vars.clone(),
                label: e.name().map(str::to_owned),
                folder: folder_of(&m.trigger),
                off: is_off(&m.trigger),
                favorite: is_favorite(&m.trigger),
            }),
            MatchEntry::Advanced(_) => None,
        })
        .collect();

    Export {
        khipu_export: FORMAT_VERSION,
        expansions,
    }
}

/// The folders an export document covers, each with the number of expansions filed under it.
///
/// Ordered the way the rest of the app already orders folders — named ones as
/// [`crate::settings::Settings::all_folder_names`] returns them, which is a `BTreeSet` — with the
/// expansions that were never filed anywhere last. A `None` name is not "there are no folders": it
/// is that group, and choosing to send it or leave it behind is as real a choice as any folder's.
pub fn groups(export: &Export) -> Vec<(Option<String>, usize)> {
    let mut named: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unfiled = 0usize;
    for e in &export.expansions {
        match e.folder.as_deref() {
            Some(name) => *named.entry(name).or_insert(0) += 1,
            None => unfiled += 1,
        }
    }

    let mut out: Vec<(Option<String>, usize)> = named
        .into_iter()
        .map(|(name, count)| (Some(name.to_string()), count))
        .collect();
    if unfiled > 0 {
        out.push((None, unfiled));
    }
    out
}

/// What an import would really bring, folder by folder, and how many it would leave out.
///
/// [`groups`] counts what is in the file, which for an export is the same thing as what travels.
/// For an import it is not: an expansion whose trigger is already in use is skipped by [`merge`],
/// and a picker that offered "Prompts · 3" and then added two was announcing an outcome that was
/// never going to happen. These counts are [`merge`]'s own rules applied ahead of time. A folder
/// with nothing left to add is not offered at all; its expansions are the second number, so the
/// report at the end can still say they were left out.
///
/// One case is counted by file order rather than by choice: a trigger that appears twice in the
/// file, in two folders, is counted in the first. Leaving that folder out would let the second copy
/// in after all — one more than the picker said, never one less.
pub fn import_groups(existing: &[MatchEntry], export: &Export) -> (Vec<(Option<String>, usize)>, usize) {
    let mut taken: HashSet<String> = existing.iter().map(|e| e.trigger_label()).collect();
    let mut named: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unfiled = 0usize;
    let mut in_file: BTreeMap<Option<&str>, usize> = BTreeMap::new();

    for e in &export.expansions {
        *in_file.entry(e.folder.as_deref()).or_insert(0) += 1;
        let trigger = e.trigger.trim().to_string();
        if trigger.is_empty() || taken.contains(&trigger) || !accepted(&trigger, e) {
            continue;
        }
        taken.insert(trigger);
        match e.folder.as_deref() {
            Some(name) => *named.entry(name).or_insert(0) += 1,
            None => unfiled += 1,
        }
    }

    // Whatever sits in a folder that is not going to be offered is already known to be left out.
    let left_out = in_file
        .iter()
        .filter(|(folder, _)| match folder {
            Some(name) => !named.contains_key(name),
            None => unfiled == 0,
        })
        .map(|(_, count)| count)
        .sum();

    let mut out: Vec<(Option<String>, usize)> = named
        .into_iter()
        .map(|(name, count)| (Some(name.to_string()), count))
        .collect();
    if unfiled > 0 {
        out.push((None, unfiled));
    }
    (out, left_out)
}

/// Whether [`merge`] would take this entry, trigger aside.
fn accepted(trigger: &str, entry: &ExportEntry) -> bool {
    MatchEntry::Simple(SimpleMatch {
        trigger: trigger.to_string(),
        replace: entry.replace.clone(),
        vars: entry.vars.clone(),
        label: None,
    })
    .is_safely_editable()
}

/// Drops every expansion whose folder is not in `keep`.
///
/// `keep` holds the same values [`groups`] hands out, `None` included, so an empty `keep` keeps
/// nothing and a `keep` without `None` in it leaves the unfiled expansions behind. That is the
/// point: "everything except the ones I never sorted" has to be expressible.
pub fn retain_folders(mut export: Export, keep: &[Option<String>]) -> Export {
    // A single folder is common. For a selection, index the borrowed names once
    // instead of scanning every selected folder for every expansion.
    if let [only] = keep {
        export.expansions.retain(|e| &e.folder == only);
    } else {
        let chosen: HashSet<_> = keep.iter().map(Option::as_deref).collect();
        export.expansions.retain(|e| chosen.contains(&e.folder.as_deref()));
    }
    export
}

pub fn write(path: &Path, export: &Export) -> std::io::Result<()> {
    let body = serde_norway::to_string(export).map_err(std::io::Error::other)?;
    let text = format!(
        // English on purpose: this file is made to be sent to someone else, whose copy of the app
        // may well be running in another language.
        "# Expansions exported from Khipu.\n\
         # Import them from Settings -> Export and import. They are added to whatever is\n\
         # already there; nothing you have is replaced.\n\n{body}"
    );
    crate::disk::replace(path, text.as_bytes()).map(|_| ())
}

pub fn read(path: &Path) -> Result<Export, TransferError> {
    if std::fs::metadata(path).map_err(TransferError::Io)?.len() > LARGEST_FILE {
        return Err(TransferError::TooLarge);
    }
    // Text that is not UTF-8 is not a file this app wrote, whatever its name says.
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData => TransferError::NotOurs,
        _ => TransferError::Io(e),
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Ok(mut export) = serde_norway::from_str::<Export>(text) else {
        return from_library(text);
    };
    if export.khipu_export != FORMAT_VERSION {
        return Err(TransferError::NotOurs);
    }
    if export.expansions.is_empty() {
        return Err(TransferError::Empty);
    }
    for var in export.expansions.iter_mut().flat_map(|entry| &mut entry.vars) {
        questions_as_data(var);
    }
    Ok(export)
}

/// Exports up to 0.0.14 wrote questions as a `script` that named a helper of Khipu's, with the
/// same text and blanks beside it. The helper is dropped and never run; what is left passes for
/// questions only if [`FormSpec::of`](crate::yaml::form::FormSpec::of) says so. Any other script
/// stays one, and is turned away as a command.
fn questions_as_data(var: &mut VarEntry) {
    let args = var.params.get("args").and_then(|args| args.as_sequence());
    let ours = args.is_some_and(|args| args.len() == 2 && args[0].as_str() == Some("%CONFIG%\\khipu-form.cmd"));
    if var.var_type == "script" && var.inject_vars != Some(true) && ours {
        var.var_type = crate::yaml::form::QUESTIONS.into();
        var.params.remove("args");
        var.params.remove("trim");
        var.inject_vars = None;
    }
}

/// A library file rather than an export, copied from another computer or written by hand. Its
/// expansions come in like any import, with no folder and switched on; the ones that cannot be
/// typed are left out and named by [`prepare_native`], like any other.
fn from_library(text: &str) -> Result<Export, TransferError> {
    let is_library = serde_norway::from_str::<serde_norway::Value>(text)
        .is_ok_and(|value| value.get("matches").is_some());
    if !is_library {
        return Err(TransferError::NotOurs);
    }
    let file = crate::yaml::model::MatchFile::from_str(text).map_err(|_| TransferError::NotOurs)?;
    let expansions: Vec<ExportEntry> = file
        .entries
        .iter()
        .filter_map(|entry| match entry {
            MatchEntry::Simple(m) => Some(ExportEntry {
                trigger: m.trigger.clone(),
                replace: m.replace.clone(),
                vars: m.vars.clone(),
                label: m.label.clone(),
                folder: None,
                off: false,
                favorite: false,
            }),
            MatchEntry::Advanced(_) => None,
        })
        .collect();
    if expansions.is_empty() {
        return Err(TransferError::Empty);
    }
    Ok(Export { khipu_export: FORMAT_VERSION, expansions })
}

/// The result of merging an import into what is already there.
pub struct Merged {
    pub added: Vec<MatchEntry>,
    /// Folder to file each added expansion under, paired by trigger.
    pub folders: Vec<(String, Option<String>)>,
    /// Triggers of the added expansions that arrive switched off.
    pub off: Vec<String>,
    /// Triggers of the added expansions that arrive starred.
    pub favorites: Vec<String>,
    /// Triggers that were left alone because that trigger was already in use.
    pub skipped: usize,
}

/// Merges an import into the existing expansions, **only ever adding**.
///
/// A trigger that is already in use is skipped rather than overwritten or renamed. Overwriting
/// would destroy something the user did not ask to lose; renaming would invent triggers nobody
/// chose and that nobody would remember to type. Skipping leaves the file in a state the user can
/// reason about, and the count of what was skipped is reported so they can go and rename by hand if
/// they actually wanted those.
///
/// Duplicates *within* the imported file are handled by the same rule, since each accepted trigger
/// joins the set as it goes.
///
/// Everything that arrives is held to the same standard as everything that leaves. The export side
/// refuses entries this app cannot display or edit; the import side had no such check, and it is
/// the side that reads files this app did not write. An entry that got in that way would go into
/// the library and fire as it was typed, while the list here never showed it — a trigger firing
/// from a row nobody can see or delete.
pub fn merge(existing: &[MatchEntry], export: Export) -> Merged {
    let mut taken: HashSet<String> = existing.iter().map(|e| e.trigger_label()).collect();

    let mut added = Vec::new();
    let mut folders = Vec::new();
    let mut off = Vec::new();
    let mut favorites = Vec::new();
    let mut skipped = 0usize;

    for entry in export.expansions {
        let trigger = entry.trigger.trim().to_string();
        if trigger.is_empty() || taken.contains(&trigger) {
            skipped += 1;
            continue;
        }
        let candidate = MatchEntry::Simple(SimpleMatch {
            trigger: trigger.clone(),
            replace: entry.replace,
            vars: entry.vars,
            label: entry.label,
        });
        if !candidate.is_safely_editable() {
            skipped += 1;
            continue;
        }
        // The trigger is claimed only once the entry is actually accepted. Claiming it earlier
        // would let a rejected entry shadow a good one further down the same file.
        taken.insert(trigger.clone());
        if entry.off {
            off.push(trigger.clone());
        }
        if entry.favorite {
            favorites.push(trigger.clone());
        }
        folders.push((trigger, entry.folder));
        added.push(candidate);
    }

    Merged {
        added,
        folders,
        off,
        favorites,
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_norway::{Mapping, Value};

    fn entry(trigger: &str, vars: Vec<VarEntry>) -> ExportEntry {
        ExportEntry {
            trigger: trigger.to_string(),
            replace: "texto".to_string(),
            vars,
            label: None,
            folder: None,
            off: false,
            favorite: false,
        }
    }

    /// A library file comes in through the importer like an export: what can be typed is offered,
    /// the rest is named, and a file that is neither is refused.
    #[test]
    fn a_library_file_imports_like_an_export() {
        let dir = std::env::temp_dir().join("khipu-transfer-library");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("work.yml");
        std::fs::write(&path, "matches:\n- trigger: ';firma'\n  replace: \"Ana\\nVentas\"\n  label: Firma\n\
            - trigger: ';ip'\n  replace: '{{out}}'\n  vars:\n  - {name: out, type: shell, params: {cmd: ipconfig}}\n").unwrap();
        let Ok(mut export) = read(&path) else { panic!("a library file should import") };
        assert_eq!(export.expansions.len(), 2);
        assert_eq!(export.expansions[0].label.as_deref(), Some("Firma"));
        assert_eq!(export.expansions[0].replace, "Ana\nVentas");
        let issues = prepare_native(&[], &mut export);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].2, ImportIssue::Command);
        assert_eq!(export.expansions.len(), 1);

        std::fs::write(&path, "matches: []\n").unwrap();
        assert!(matches!(read(&path), Err(TransferError::Empty)));
        std::fs::write(&path, "title: something else\n").unwrap();
        assert!(matches!(read(&path), Err(TransferError::NotOurs)));
    }

    /// Up to the limit a file comes in whole, and one byte over it is not even read.
    #[test]
    fn a_file_is_read_up_to_a_size() {
        let dir = std::env::temp_dir().join("khipu-transfer-size");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("large.yml");
        let mut text = String::from("matches:\n- {trigger: ';a', replace: a}\n");
        while (text.len() as u64) < LARGEST_FILE {
            let left = LARGEST_FILE as usize - text.len();
            text.push('#');
            text.push_str(&"x".repeat(left.min(1000).saturating_sub(2)));
            text.push('\n');
        }
        text.truncate(LARGEST_FILE as usize);
        std::fs::write(&path, &text).unwrap();
        assert!(read(&path).is_ok_and(|export| export.expansions.len() == 1));
        text.push('#');
        std::fs::write(&path, &text).unwrap();
        assert!(matches!(read(&path), Err(TransferError::TooLarge)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn existing_library_reports_both_ambiguous_entries_without_changing_either() {
        use crate::yaml::model::MatchFile;
        let mut file = MatchFile::from_str("matches:\n- {trigger: ';café', replace: a}\n- {trigger: ';cafe\u{301}', replace: b}\n- {trigger: ';cafe', replace: c}\n").unwrap();
        let before = file.to_string_with_banner().unwrap();
        assert_eq!(library_issues(&file), [
            (1, ";café".into(), ImportIssue::Duplicate),
            (2, ";cafe\u{301}".into(), ImportIssue::Duplicate),
        ]);
        assert_eq!(file.to_string_with_banner().unwrap(), before);
        file.off.insert(";café".to_owned());
        assert!(library_issues(&file).is_empty());
    }

    #[test]
    fn native_preview_preserves_spelling_and_reports_matcher_collisions() {
        let decomposed = ";cafe\u{301}";
        let mut file = Export {
            khipu_export: FORMAT_VERSION,
            expansions: vec![
                entry(decomposed, vec![]),
                entry(";café", vec![]),
                entry(";cafe", vec![]),
                entry(";CAFÉ", vec![]),
                entry(";demo ", vec![]),
            ],
        };
        assert_eq!(prepare_native(&[], &mut file), [
            (2, ";café".into(), ImportIssue::Duplicate),
            (5, ";demo".into(), ImportIssue::EdgeSpace),
        ]);
        let merged = merge(&[], file);
        assert_eq!(merged.added.len(), 3);
        assert_eq!(merged.added[0].trigger_str(), decomposed);
        let mut again = Export {
            khipu_export: FORMAT_VERSION,
            expansions: vec![entry(";café", vec![])],
        };
        let existing = MatchEntry::Simple(SimpleMatch {
            trigger: decomposed.into(), replace: "demo".into(), label: None, vars: vec![],
        });
        assert_eq!(prepare_native(&[existing], &mut again), [
            (1, ";café".into(), ImportIssue::Duplicate),
        ]);
    }

    #[test]
    fn preview_separates_unsupported_entries_from_collisions_without_changing_the_source() {
        let mut file = Export {
            khipu_export: FORMAT_VERSION,
            expansions: vec![
                entry(";same", vec![shell_var()]),
                entry(";same", vec![]),
                entry(" ", vec![]),
                ExportEntry { replace: "$|$".into(), ..entry(";cursor", vec![]) },
                entry(";same", vec![]),
            ],
        };
        let source = serde_norway::to_string(&file).unwrap();
        assert_eq!(prepare_native(&[], &mut file), [
            (1, ";same".into(), ImportIssue::Command),
            (3, String::new(), ImportIssue::Trigger),
            (4, ";cursor".into(), ImportIssue::Format),
            (5, ";same".into(), ImportIssue::Duplicate),
        ]);
        assert_eq!(import_groups(&[], &file).1, 0);
        assert_eq!(merge(&[], file).added.len(), 1);
        assert_eq!(serde_norway::from_str::<Export>(&source).unwrap().expansions.len(), 5);
    }

    /// A `shell` var is the canonical thing the form cannot model: the export side refuses it, so
    /// the import side must too.
    fn shell_var() -> VarEntry {
        let mut params = Mapping::new();
        params.insert(
            Value::String("cmd".to_string()),
            Value::String("echo hola".to_string()),
        );
        VarEntry {
            name: "salida".to_string(),
            var_type: "shell".to_string(),
            params,
            inject_vars: None,
        }
    }

    #[test]
    fn import_rejects_what_export_would_never_have_written() {
        let merged = merge(
            &[],
            Export {
                khipu_export: FORMAT_VERSION,
                expansions: vec![entry(":hola", vec![]), entry(":shell", vec![shell_var()])],
            },
        );

        let triggers: Vec<&str> = merged.added.iter().map(|e| e.trigger_str()).collect();
        assert_eq!(triggers, [":hola"]);
        assert_eq!(merged.skipped, 1);
    }

    /// The rejected entry must not reserve its trigger on the way out: a good entry further down
    /// the same file has as much right to it as if the bad one had never been there. Checked on
    /// the contents, not just the trigger — the two entries here are deliberately named the same,
    /// so a test that only compared triggers would pass whichever of them survived.
    #[test]
    fn a_rejected_entry_does_not_shadow_a_later_good_one() {
        let merged = merge(
            &[],
            Export {
                khipu_export: FORMAT_VERSION,
                expansions: vec![entry(":firma", vec![shell_var()]), entry(":firma", vec![])],
            },
        );

        assert_eq!(merged.added.len(), 1);
        assert_eq!(merged.added[0].trigger_str(), ":firma");
        assert!(
            merged.added[0].is_safely_editable(),
            "the one that got in must be the one the app can show"
        );
        assert_eq!(merged.skipped, 1);
    }

    /// The original rule, unchanged by the filter: a trigger already in the file is never
    /// overwritten.
    #[test]
    fn an_existing_trigger_is_still_left_alone() {
        let existing = vec![MatchEntry::Simple(SimpleMatch {
            trigger: ":firma".to_string(),
            replace: "la mía".to_string(),
            vars: vec![],
            label: None,
        })];
        let merged = merge(
            &existing,
            Export {
                khipu_export: FORMAT_VERSION,
                expansions: vec![entry(":firma", vec![])],
            },
        );
        assert!(merged.added.is_empty());
        assert_eq!(merged.skipped, 1);
    }

    fn filed(trigger: &str, folder: Option<&str>) -> ExportEntry {
        ExportEntry {
            folder: folder.map(str::to_string),
            ..entry(trigger, Vec::new())
        }
    }

    fn doc(expansions: Vec<ExportEntry>) -> Export {
        Export {
            khipu_export: FORMAT_VERSION,
            expansions,
        }
    }

    /// The picker offers what the import will add, not what the file holds: a trigger already in
    /// use is not counted, and a folder with nothing left to add is not offered but still counted
    /// as left out, so the report at the end can say so.
    #[test]
    fn an_import_offers_only_what_it_will_add() {
        let existing: Vec<MatchEntry> = [":a", ":c"]
            .iter()
            .map(|t| {
                MatchEntry::Simple(SimpleMatch {
                    trigger: t.to_string(),
                    replace: "ya está".to_string(),
                    vars: vec![],
                    label: None,
                })
            })
            .collect();
        let file = doc(vec![
            filed(":a", Some("Uno")),
            filed(":b", Some("Uno")),
            filed(":c", Some("Dos")),
            filed(":d", None),
        ]);
        let (groups, left_out) = import_groups(&existing, &file);
        assert_eq!(groups, vec![(Some("Uno".to_string()), 1), (None, 1)]);
        assert_eq!(left_out, 1);
    }

    /// Named folders in name order, the unfiled ones last however many there are, and the counts
    /// per folder rather than a bare list of names — the picker shows those counts.
    #[test]
    fn groups_are_counted_and_ordered_with_the_unfiled_last() {
        let export = doc(vec![
            filed("a", Some("Trabajo")),
            filed("b", None),
            filed("c", Some("Firmas")),
            filed("d", Some("Trabajo")),
            filed("e", None),
        ]);

        assert_eq!(
            groups(&export),
            vec![
                (Some("Firmas".to_string()), 1),
                (Some("Trabajo".to_string()), 2),
                (None, 2),
            ]
        );
    }

    /// No unfiled expansions means no unfiled row at all, rather than one reading zero.
    #[test]
    fn no_unfiled_group_when_everything_has_a_folder() {
        let export = doc(vec![filed("a", Some("Trabajo"))]);
        assert_eq!(groups(&export), vec![(Some("Trabajo".to_string()), 1)]);
    }

    #[test]
    fn a_large_folder_selection_keeps_file_order() {
        let folders: Vec<_> = (0..1000).map(|i| format!("Folder {i}")).collect();
        let chosen: Vec<_> = folders.iter().step_by(2).cloned().map(Some).collect();
        let export = doc((0..10_000).map(|i| filed(&format!(";t{i}"), Some(&folders[i % folders.len()]))).collect());
        let start = std::time::Instant::now();
        let kept = retain_folders(export, &chosen);
        eprintln!("10,000 entries in 1,000 folders: {:?}", start.elapsed());
        assert_eq!(kept.expansions.len(), 5000);
        assert!(kept.expansions.iter().enumerate().all(|(i, entry)| entry.trigger == format!(";t{}", i * 2)));
    }

    #[test]
    fn retain_folders_keeps_only_what_was_chosen() {
        let export = doc(vec![
            filed("a", Some("Trabajo")),
            filed("b", None),
            filed("c", Some("Firmas")),
        ]);

        let kept = retain_folders(export, &[Some("Firmas".to_string())]);
        let triggers: Vec<&str> = kept.expansions.iter().map(|e| e.trigger.as_str()).collect();
        assert_eq!(triggers, vec!["c"]);
    }

    /// The unfiled group is selectable on its own, and picking the named folders leaves it out —
    /// the case a naive "no folder means don't filter" implementation gets backwards.
    #[test]
    fn the_unfiled_group_is_a_choice_of_its_own() {
        let export = doc(vec![filed("a", Some("Trabajo")), filed("b", None)]);

        let only_unfiled = retain_folders(export, &[None]);
        let triggers: Vec<&str> = only_unfiled
            .expansions
            .iter()
            .map(|e| e.trigger.as_str())
            .collect();
        assert_eq!(triggers, vec!["b"]);

        let export = doc(vec![filed("a", Some("Trabajo")), filed("b", None)]);
        let only_named = retain_folders(export, &[Some("Trabajo".to_string())]);
        let triggers: Vec<&str> = only_named
            .expansions
            .iter()
            .map(|e| e.trigger.as_str())
            .collect();
        assert_eq!(triggers, vec!["a"]);
    }

    /// Switched off on one machine, switched off on the next; and a file with nothing off in it
    /// carries no `off:` key at all, so it reads exactly as files did before there was one.
    #[test]
    fn the_off_mark_travels_and_is_absent_when_false() {
        let mut off = entry(":dos", Vec::new());
        off.off = true;
        let text = serde_norway::to_string(&doc(vec![entry(":uno", Vec::new()), off])).unwrap();
        assert_eq!(text.matches("off:").count(), 1);

        let read: Export = serde_norway::from_str(&text).unwrap();
        let merged = merge(&[], read);
        assert_eq!(merged.added.len(), 2);
        assert_eq!(merged.off, vec![":dos".to_string()]);
    }

    /// A name goes out with its expansion and comes back on it; one without a name writes no key.
    #[test]
    fn the_name_travels_and_is_absent_when_there_is_none() {
        let mut named = entry(":dos", Vec::new());
        named.label = Some("Firma del correo".to_string());
        let text = serde_norway::to_string(&doc(vec![entry(":uno", Vec::new()), named])).unwrap();
        assert_eq!(text.matches("label:").count(), 1);

        let read: Export = serde_norway::from_str(&text).unwrap();
        let merged = merge(&[], read);
        let names: Vec<Option<&str>> = merged.added.iter().map(MatchEntry::name).collect();
        assert_eq!(names, vec![None, Some("Firma del correo")]);
    }

    /// A star goes out with its expansion and comes back on it; one without a star writes no key.
    #[test]
    fn the_star_travels_and_is_absent_when_there_is_none() {
        let mut starred = entry(":dos", Vec::new());
        starred.favorite = true;
        let text = serde_norway::to_string(&doc(vec![entry(":uno", Vec::new()), starred])).unwrap();
        assert_eq!(text.matches("favorite:").count(), 1);

        let read: Export = serde_norway::from_str(&text).unwrap();
        let merged = merge(&[], read);
        assert_eq!(merged.favorites, vec![":dos".to_string()]);
    }
}
