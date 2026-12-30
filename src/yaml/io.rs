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

//! Reading and writing `expansions.yml` — the user's own file, which they may also open by hand.
//!
//! And the file beside it that holds the expansions switched off, `expansions-off.yml` (see
//! [`crate::yaml::model::OFF_FILE`]). One library in memory, two files on disk; see
//! [`save`] for the order they are written in.
//!
//! A save is: validate, serialize, re-parse the result as a self-check, back the old library up —
//! one folder per save, holding both files — and replace each file whole (see [`crate::disk`]).
//!
//! **Nothing in this module may write to the console.** There is none: the `windows_subsystem`
//! attribute at the top of `main.rs` builds this binary without one, so an `eprintln!` here is not
//! a quiet log, it is a failure nobody will ever be told about. Everything that degrades on the
//! way to a save that still went through is carried back in `SaveWarnings` for the caller to put
//! on screen. That rule has been broken three separate times; if you are about to report something
//! from here, add a field.

use super::model::{MatchEntry, MatchFile};
use crate::i18n::{fill, Strings};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub enum ValidationIssue {
    EmptyTrigger,
    DuplicateTrigger(String),
}

impl ValidationIssue {
    pub fn friendly_message(&self, t: &'static Strings) -> String {
        match self {
            ValidationIssue::EmptyTrigger => t.err_validation_empty.to_string(),
            ValidationIssue::DuplicateTrigger(trigger) => {
                fill(t.err_validation_duplicate, &[("name", trigger)])
            }
        }
    }
}

pub fn validate(mf: &MatchFile) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for entry in &mf.entries {
        if let MatchEntry::Simple(m) = entry {
            if m.trigger.trim().is_empty() {
                issues.push(ValidationIssue::EmptyTrigger);
                continue;
            }
            if !seen.insert(m.trigger.as_str()) {
                issues.push(ValidationIssue::DuplicateTrigger(m.trigger.clone()));
            }
        }
    }
    issues
}

#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    /// It is there and can be read, and is not a library any more. See [`super::recover`].
    Damaged,
}

impl LoadError {
    /// `path` is the library that was being loaded.
    pub fn friendly_message(&self, t: &'static Strings, path: &Path) -> String {
        match self {
            LoadError::Io(e) => fill(t.err_read_file, &[("err", &crate::i18n::explain_io(t, e))]),
            LoadError::Damaged => fill(t.err_library_damaged, &[("folder", &path.parent().unwrap_or(path).display().to_string())]),
        }
    }
}

/// The file of switched-off expansions that goes with the `expansions.yml` at `path`.
pub fn off_path(path: &Path) -> PathBuf {
    path.with_file_name(super::model::OFF_FILE)
}

/// Reads the library: `expansions.yml` and, if there is one, the file of switched-off expansions beside
/// it.
///
/// Either file failing to read is a failure of the whole load, so the app refuses to save — a
/// `expansions-off.yml` that could not be read would otherwise be written over with nothing. A missing
/// `expansions.yml` is reported as missing only when there is no file of switched-off expansions either:
/// with one, the library is simply all switched off.
pub fn load(path: &Path) -> Result<MatchFile, LoadError> {
    load_files(path, Some(&off_path(path)), Empty::IsDamage)
}

/// What a file with nothing in it is. Khipu never writes one, so it is what a write that was cut off
/// left behind, and there may be a backup; with none, it holds nothing that could be lost.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Empty {
    IsDamage,
    IsNoExpansions,
}

pub(super) fn load_files(path: &Path, off: Option<&Path>, empty: Empty) -> Result<MatchFile, LoadError> {
    let off = match off.map(|off| read(off, empty)) {
        Some(Ok(off)) => Some(off),
        Some(Err(LoadError::Io(e))) if e.kind() == std::io::ErrorKind::NotFound => None,
        Some(Err(e)) => return Err(e),
        None => None,
    };
    let mut mf = match read(path, empty) {
        Err(LoadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound && off.is_some() => MatchFile::default(),
        read => read?,
    };
    if let Some(off) = off {
        mf.take_off_file(off).map_err(|_| LoadError::Damaged)?;
    }
    Ok(mf)
}

/// One of the two files, on its own.
pub(super) fn read(path: &Path, empty: Empty) -> Result<MatchFile, LoadError> {
    let contents = String::from_utf8(std::fs::read(path).map_err(LoadError::Io)?).map_err(|_| LoadError::Damaged)?;
    if empty == Empty::IsDamage && contents.trim().is_empty() {
        return Err(LoadError::Damaged);
    }
    MatchFile::from_str(&contents).map_err(|_| LoadError::Damaged)
}

#[derive(Debug)]
pub enum SaveError {
    Validation(Vec<ValidationIssue>),
    /// Our own serialization didn't round-trip through the parser — a bug on our side, not the
    /// user's. Better to refuse the write than risk corrupting their file.
    SelfCheckFailed,
    Io(std::io::Error),
}

impl SaveError {
    pub fn friendly_message(&self, t: &'static Strings) -> String {
        match self {
            SaveError::Validation(issues) => issues
                .iter()
                .map(|i| i.friendly_message(t))
                .collect::<Vec<_>>()
                .join("\n"),
            SaveError::SelfCheckFailed => t.err_self_check.to_string(),
            SaveError::Io(e) => fill(t.err_write_file, &[("err", &crate::i18n::explain_io(t, e))]),
        }
    }
}

/// What went wrong on the way to a save that still went through.
///
/// Neither of these is a reason to throw the user's edit away, and neither ever was. But both used
/// to be announced with `eprintln!`, into a console this binary does not have — see the rule at the
/// top of this module — so those lines went to a handle nobody can read. The user was left
/// believing a backup exists, and the backup is precisely what they reach for when something has
/// gone wrong.
#[derive(Debug, Default)]
pub struct SaveWarnings {
    /// The bytes were written but Windows would not confirm they reached the disk. Expected on a
    /// USB stick or a network share, which this app is carried on.
    pub flush: Option<std::io::Error>,
}

impl SaveWarnings {
    /// The warnings as one block of text, in the order they happened, or `None` if there are none.
    pub fn message(&self, t: &'static Strings) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(e) = &self.flush {
            parts.push(fill(t.save_flush_failed, &[("err", &crate::i18n::explain_io(t, e))]));
        }
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }
}

/// Validates, serializes, re-parses as a self-check, backs up the previous file, and atomically
/// replaces it. Never truncates the live file in place, and never leaves a half-written one:
/// the bytes are on the disk before the rename that makes them the expansions file.
///
/// Returns what degraded on the way, for the caller to put on screen.
///
/// The library is two files (see [`MatchFile::split`]), and they cannot be replaced in one step.
/// So the order is chosen to make the moment between the two harmless: when an expansion is being
/// switched on, `expansions.yml` gains it before the other file loses it; when one is being switched
/// off, the other file gains it before `expansions.yml` loses it. Interrupted at any point, an expansion
/// is in both files or in its old one, never in neither — and [`load`] reads one that is in both
/// as on. The file of switched-off expansions is only rewritten when it changes, and removed when
/// it would be empty, so a library that never switches anything off never has one.
pub fn save(path: &Path, mf: &MatchFile, backups_dir: &Path) -> Result<SaveWarnings, SaveError> {
    let issues = validate(mf);
    if !issues.is_empty() {
        return Err(SaveError::Validation(issues));
    }

    let (base, off) = mf.split();
    let rendered = base
        .to_string_with_banner()
        .map_err(|_| SaveError::SelfCheckFailed)?;
    let off_rendered = if off.entries.is_empty() && off.extra_top_level.is_empty() {
        None
    } else {
        let text = off.to_string_as_off_file().map_err(|_| SaveError::SelfCheckFailed)?;
        MatchFile::from_str(&text).map_err(|_| SaveError::SelfCheckFailed)?;
        Some(text)
    };

    let off_path = off_path(path);
    let off_on_disk = match std::fs::read_to_string(&off_path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(SaveError::Io(e)),
    };
    // A file can become inaccessible or malformed after startup.
    let current = if path.try_exists().map_err(SaveError::Io)? {
        std::fs::read_to_string(path).map_err(SaveError::Io)?
    } else {
        String::new()
    };
    // What is about to be written has to read back, and so does what it replaces. Reading a library is
    // the slow part of a save and the window waits for it, so the two are read side by side.
    let (written, replaced) = std::thread::scope(|scope| {
        let written = scope.spawn(|| MatchFile::from_str(&rendered).map(drop));
        let replaced = MatchFile::from_str(&current).map(drop);
        (written.join(), replaced)
    });
    written
        .map_err(|_| SaveError::Io(std::io::Error::other("the self-check stopped")))?
        .map_err(|_| SaveError::SelfCheckFailed)?;
    replaced.map_err(|_| SaveError::Io(std::io::ErrorKind::InvalidData.into()))?;
    let previous_off = off_on_disk.as_deref().map(MatchFile::from_str).transpose()
        .map_err(|_| SaveError::Io(std::io::ErrorKind::InvalidData.into()))?;
    let mut warnings = SaveWarnings::default();
    // One backup for the whole save, taken before either file is touched — see [`backup`].
    // No backup, no save: the copy is what makes every save recoverable.
    backup(&[path, &off_path], backups_dir).map_err(SaveError::Io)?;
    if off_rendered == off_on_disk {
        write_one(path, &rendered, &mut warnings)?;
        return Ok(warnings);
    }
    // Does the switched-off file lose anything it has on disk now? Then something is being
    // switched on, and `expansions.yml` goes first.
    let losing = previous_off.is_some_and(|old| {
        let remaining: HashSet<_> = off.entries.iter().map(MatchEntry::trigger_str).collect();
        old.entries.iter().any(|e| {
            matches!(e, MatchEntry::Simple(m) if !remaining.contains(m.trigger.as_str()))
        })
    });
    if losing {
        write_one(path, &rendered, &mut warnings)?;
    }
    match &off_rendered {
        Some(text) => write_one(&off_path, text, &mut warnings)?,
        None => std::fs::remove_file(&off_path).map_err(SaveError::Io)?,
    }
    if !losing {
        write_one(path, &rendered, &mut warnings)?;
    }
    Ok(warnings)
}

/// Replaces one file whole (see [`crate::disk`]). The backup was taken by the caller, once for the
/// whole save. A refused flush is said and the save stands, like the backup's.
fn write_one(path: &Path, rendered: &str, warnings: &mut SaveWarnings) -> Result<(), SaveError> {
    if let Some(e) = crate::disk::replace(path, rendered.as_bytes()).map_err(SaveError::Io)? {
        warnings.flush = Some(e);
    }
    Ok(())
}

/// How many saves keep their backup.
const BACKUPS_KEPT: usize = 20;

/// One backup per save: a folder named after the moment, holding the library as it was — each of
/// `files` that exists, copied whole. Restoring is copying them back into the match folder.
///
/// One folder and not one copy per file, because the library is two files and a save can rewrite
/// both: two loose copies per save read as two backups, halved how many saves the cap kept, and
/// left whoever was restoring to work out which `expansions-off.yml` went with which `expansions.yml`. Both
/// files go in even when only one is about to change, so every backup is the whole library on its
/// own.
fn backup(files: &[&Path], backups_dir: &Path) -> std::io::Result<()> {
    let mut present = Vec::new();
    for &path in files {
        if path.try_exists()? {
            present.push(path);
        }
    }
    if present.is_empty() {
        // The first save ever: there is no previous library to keep.
        return Ok(());
    }
    std::fs::create_dir_all(backups_dir)?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Two saves within the same second each get their own folder; reusing the name would let the
    // second overwrite the only copy of what the first replaced.
    let mut n = 1_u64;
    let (folder, staging) = loop {
        let folder = if n == 1 { backups_dir.join(ts.to_string()) } else { backups_dir.join(format!("{ts}-{n}")) };
        let staging = folder.with_extension("partial");
        if folder.try_exists()? {
            n += 1;
            continue;
        }
        match std::fs::create_dir(&staging) {
            Ok(()) => break (folder, staging),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    };
    // Publish both files together. An interrupted copy cannot count towards
    // retention or be mistaken for a complete library on the next save.
    let copied = present.iter().try_for_each(|path| {
        let name = path.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
        let copy = staging.join(name);
        std::fs::copy(path, &copy)?;
        // The backup is the only remaining copy of the previous file the moment the rename in
        // `write_one` lands, so it gets the same flush — and reopened for writing, because
        // FlushFileBuffers needs GENERIC_WRITE and a read handle would be refused outright.
        // A failed backup must not age out a good one.
        std::fs::OpenOptions::new().write(true).open(&copy)?.sync_all()
    });
    if let Err(error) = copied.and_then(|()| crate::disk::rename(&staging, &folder)) {
        for name in present.iter().filter_map(|path| path.file_name()) {
            let _ = std::fs::remove_file(staging.join(name));
        }
        let _ = std::fs::remove_dir(staging);
        return Err(error);
    }
    prune_old_backups(backups_dir, &folder, BACKUPS_KEPT)
}

/// Only recognise the names Khipu wrote. Never follow a junction or descend
/// into a subfolder someone has put in a backup.
pub(super) fn backup_contents(entry: &std::fs::DirEntry) -> Option<Vec<PathBuf>> {
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    let ordinary = |e: &std::fs::DirEntry| {
        e.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
    };
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let name = entry.file_name().into_string().ok()?;
    if !ordinary(entry) {
        return None;
    }
    if entry.file_type().ok()?.is_file() {
        let (file, stamp) = name.strip_suffix(".bak")?.rsplit_once('.')?;
        return (matches!(file, "base.yml" | "_disabled.yml") && number(stamp)).then(Vec::new);
    }
    let (stamp, suffix) = name.split_once('-').unwrap_or((&name, "1"));
    if !number(stamp) || !number(suffix) {
        return None;
    }
    let mut files = Vec::new();
    for child in std::fs::read_dir(entry.path()).ok()? {
        let child = child.ok()?;
        if !ordinary(&child) || !child.file_type().ok()?.is_file()
            || !matches!(child.file_name().to_str()?, "base.yml" | "_disabled.yml" | super::model::LIBRARY_FILE | super::model::OFF_FILE)
        {
            return None;
        }
        files.push(child.path());
    }
    (!files.is_empty()).then_some(files)
}

/// Reserve one slot for the new copy even when clocks move backwards.
fn prune_old_backups(backups_dir: &Path, newest: &Path, keep: usize) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(backups_dir)?
        .flatten()
        .filter(|e| e.path() != newest)
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e)))
        .collect();
    let older = keep.saturating_sub(1);
    if entries.len() <= older {
        return Ok(());
    }
    entries.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    for (path, files) in entries.into_iter()
        .filter_map(|(_, e)| Some((e.path(), backup_contents(&e)?)))
        .skip(older)
    {
        if files.is_empty() {
            let _ = std::fs::remove_file(path);
        } else {
            for file in files {
                let _ = std::fs::remove_file(file);
            }
            let _ = std::fs::remove_dir(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::SimpleMatch;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("khipu-test-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn one_match(trigger: &str) -> MatchFile {
        MatchFile {
            entries: vec![MatchEntry::Simple(SimpleMatch {
                trigger: trigger.to_string(),
                replace: "hola".to_string(),
                vars: vec![],
                label: None,
            })],
            extra_top_level: Default::default(),
            ..Default::default()
        }
    }

    #[test]
    fn legacy_exchange_survives_native_import_save_and_reopen() {
        use crate::{native_insert, transfer};
        // Fixed v1 fixture, independent of the current writer. Include a duplicate,
        // a blocked command, a disabled date and a dated question with a choice.
        let source = r#"espanso_manager_export: 1
expansions:
- trigger: ';a'
  replace: keep
- trigger: ';b'
  replace: "one\r\n\r\ntwo"
- trigger: ';c'
  replace: '{{day}}'
  vars:
    - {name: day, type: date, params: {format: '%Y-%m-%d'}}
  off: true
- trigger: ';d'
  replace: '{{khipu}}'
  favorite: true
  folder: Demo
  label: Demo
  vars:
    - name: khipu
      type: script
      inject_vars: false
      params:
        args: ['%CONFIG%\khipu-form.cmd', '3b64']
        trim: false
        template: '{{day}} [[name]] [[size]]'
        date: {name: day, format: '%Y-%m-%d'}
        fields:
          name: {type: text, multiline: true}
          size: {type: choice, values: [Small, Large], default: Small}
- trigger: ';external'
  replace: '{{x}}'
  vars:
    - {name: x, type: shell, params: {}}
"#;
        let dir = scratch("native-legacy-exchange");
        let original = dir.join("v1.yml");
        std::fs::write(&original, source).unwrap();
        let mut library = one_match(";a");
        let mut export = transfer::read(&original).ok().unwrap();
        assert_eq!(transfer::prepare_native(&library.entries, &mut export), [
            (1, ";a".into(), transfer::ImportIssue::Duplicate),
            (5, ";external".into(), transfer::ImportIssue::Command),
        ]);
        let merged = transfer::merge(&library.entries, export);
        assert_eq!(merged.favorites, [";d"]);
        assert_eq!(merged.folders.last(), Some(&(";d".into(), Some("Demo".into()))));
        library.entries.extend(merged.added);
        library.off.extend(merged.off);
        let path = dir.join("base.yml");
        save(&path, &library, &dir.join("backups")).unwrap();
        let reopened = load(&path).unwrap();
        assert!(reopened.is_off(";c"));
        assert_eq!(reopened.entries.len(), 4);
        let find = |trigger| reopened.entries.iter().find_map(|e| match e {
            MatchEntry::Simple(m) if m.trigger == trigger => Some(m),
            _ => None,
        }).unwrap();
        assert_eq!(find(";a").replace, "hola");
        assert_eq!(find(";b").literal_text().as_deref(), Some("one\n\ntwo"));
        assert_eq!(find(";c").literal_text().unwrap().len(), 10);
        let questions = find(";d");
        assert!(questions.is_native_form());
        assert_eq!(questions.label.as_deref(), Some("Demo"));
        let spec = native_insert::form(questions).unwrap();
        assert_eq!(spec.fields[1].default, "Small");
        assert_eq!(spec.fields[1].options, ["Small", "Large"]);
        assert_eq!(spec.filled(|name| if name == "name" { "Á\nB" } else { "Large" }.into()),
            format!("{} Á\nB Large", spec.date_text()));
        assert_eq!(std::fs::read_to_string(original).unwrap(), source);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_save_leaves_a_readable_file_and_no_scratch_file_beside_it() {
        let dir = scratch("save");
        let path = dir.join("base.yml");

        save(&path, &one_match(":uno"), &dir.join("backups")).unwrap();

        let reloaded = load(&path).unwrap();
        assert_eq!(reloaded.entries.len(), 1);
        assert_eq!(reloaded.entries[0].trigger_str(), ":uno");
        // The temporary file the atomic replace goes through must never be left in the
        // library folder.
        assert!(!path.with_extension("yml.tmp").exists());
    }

    #[test]
    fn saving_over_an_existing_file_replaces_it_and_keeps_a_backup() {
        let dir = scratch("backup");
        let path = dir.join("base.yml");
        let backups = dir.join("backups");

        save(&path, &one_match(":uno"), &backups).unwrap();
        save(&path, &one_match(":dos"), &backups).unwrap();

        assert_eq!(load(&path).unwrap().entries[0].trigger_str(), ":dos");
        assert!(!path.with_extension("yml.tmp").exists());

        let kept: Vec<_> = std::fs::read_dir(&backups).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1, "the first version should have been kept");
        let previous = std::fs::read_to_string(kept[0].path().join("base.yml")).unwrap();
        assert!(previous.contains(":uno"), "backup holds the previous file");
    }

    /// The point of the backup folder: a save that rewrites both files — switching something off —
    /// still leaves one backup, and that one holds the whole library as it was.
    #[test]
    fn a_save_that_touches_both_files_leaves_one_backup_with_both() {
        let dir = scratch("onebackup");
        let path = dir.join("base.yml");
        let backups = dir.join("backups");
        let mut mf = two_matches();
        mf.off.insert(":dos".to_string());
        save(&path, &mf, &backups).unwrap();

        mf.off.clear();
        mf.off.insert(":uno".to_string());
        save(&path, &mf, &backups).unwrap();

        let kept: Vec<_> = std::fs::read_dir(&backups).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1, "one save, one backup");
        let folder = kept[0].path();
        assert!(folder.is_dir());
        let base = std::fs::read_to_string(folder.join("base.yml")).unwrap();
        let off = std::fs::read_to_string(folder.join(crate::yaml::model::OFF_FILE)).unwrap();
        assert!(base.contains(":uno") && !base.contains(":dos"), "base.yml as it was");
        assert!(off.contains(":dos") && !off.contains(":uno"), "and its switched-off file with it");
    }

    /// Saves within the same second are the normal case when dragging things around; each keeps
    /// its own backup rather than the second overwriting the first.
    #[test]
    fn saves_in_the_same_second_keep_separate_backups() {
        let dir = scratch("samesecond");
        let path = dir.join("base.yml");
        let backups = dir.join("backups");
        save(&path, &one_match(":uno"), &backups).unwrap();
        save(&path, &one_match(":dos"), &backups).unwrap();
        save(&path, &one_match(":tres"), &backups).unwrap();
        let kept = std::fs::read_dir(&backups).unwrap().count();
        assert_eq!(kept, 2, "the two saves that replaced something each kept a backup");
    }

    #[test]
    fn an_incomplete_backup_never_joins_the_rotation() {
        let dir = scratch("partial-backup");
        let backups = dir.join("backups");
        let first = dir.join("expansions.yml");
        let second = dir.join(super::super::model::OFF_FILE);
        std::fs::write(&first, "first").unwrap();
        std::fs::create_dir(&second).unwrap();
        assert!(backup(&[&first, &second], &backups).is_err());
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 0);
        assert_eq!(std::fs::read_to_string(first).unwrap(), "first");
    }

    #[test]
    fn rotation_leaves_unrelated_files_and_mixed_folders_alone() {
        let dir = scratch("rotation-boundaries");
        let mixed = dir.join("100-2");
        std::fs::create_dir(&mixed).unwrap();
        let foreign = [dir.join("notes.txt"), dir.join("project.1.bak"), mixed.join("base.yml"), mixed.join("notes.txt")];
        for path in &foreign {
            std::fs::write(path, "keep").unwrap();
        }
        for n in 101..=123 {
            let folder = dir.join(n.to_string());
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("expansions.yml"), "matches: []").unwrap();
        }
        let newest = dir.join("101");
        prune_old_backups(&dir, &newest, BACKUPS_KEPT).unwrap();
        assert!(newest.join("expansions.yml").exists());
        for file in foreign {
            assert_eq!(std::fs::read_to_string(file).unwrap(), "keep");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), BACKUPS_KEPT + 3);
    }

    #[test]
    fn pruning_counts_folders_and_old_loose_files_alike() {
        let dir = scratch("prune");
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::write(backups.join("base.yml.1.bak"), "old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        for i in 0..3 {
            let folder = backups.join(format!("10{i}"));
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("base.yml"), "x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        prune_old_backups(&backups, &backups.join("102"), 2).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        left.sort();
        assert_eq!(left, ["101", "102"]);
    }

    /// Validation runs before anything touches the disk, so a rejected save leaves the stored file
    /// exactly as it was.
    #[test]
    fn a_rejected_save_does_not_touch_the_stored_file() {
        let dir = scratch("validation");
        let path = dir.join("base.yml");
        let backups = dir.join("backups");
        save(&path, &one_match(":uno"), &backups).unwrap();
        let before = std::fs::read_to_string(&path).unwrap();

        let mut duplicated = one_match(":dup");
        duplicated.entries.push(duplicated.entries[0].clone());
        let result = save(&path, &duplicated, &backups);

        assert!(matches!(result, Err(SaveError::Validation(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        assert!(!path.with_extension("yml.tmp").exists());
    }

    #[test]
    fn a_save_with_nothing_to_report_reports_nothing() {
        let dir = scratch("quiet");
        let path = dir.join("base.yml");
        let warnings = save(&path, &one_match(":uno"), &dir.join("backups")).unwrap();
        assert!(warnings.flush.is_none());
    }

    #[test]
    fn a_save_never_proceeds_without_a_readable_disabled_file_and_backup() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = scratch("strict-backup");
        let path = dir.join("base.yml");
        let off = off_path(&path);
        let backups = dir.join("backups");
        let previous = "matches: [{trigger: ':prev', replace: keep}]";
        let disabled = "matches: [{trigger: ':off', replace: keep}]";
        std::fs::write(&path, previous).unwrap();
        std::fs::write(&off, disabled).unwrap();
        let next = one_match(":next");
        let locked = std::fs::OpenOptions::new().read(true).share_mode(0).open(&off).unwrap();
        assert!(save(&path, &next, &backups).is_err());
        drop(locked);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), previous);
        assert_eq!(std::fs::read_to_string(&off).unwrap(), disabled);
        std::fs::write(&backups, "blocked").unwrap();
        assert!(save(&path, &next, &backups).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), previous);
        assert_eq!(std::fs::read_to_string(&off).unwrap(), disabled);
        std::fs::remove_file(&backups).unwrap();
        std::fs::write(&off, "matches: [").unwrap();
        assert!(save(&path, &next, &backups).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), previous);
        assert_eq!(std::fs::read_to_string(&off).unwrap(), "matches: [");
        std::fs::write(&off, disabled).unwrap();
        std::fs::write(&path, "matches: [").unwrap();
        assert!(save(&path, &next, &backups).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "matches: [");
        assert_eq!(std::fs::read_to_string(&off).unwrap(), disabled);
    }

    /// Every save is recoverable from `backups/`; one that could not make its copy does not
    /// happen, and the library stays as it was.
    #[test]
    fn a_backup_that_cannot_be_made_stops_the_save() {
        let dir = scratch("nobackup");
        let path = dir.join("base.yml");
        // There has to be a previous file for a backup to be attempted at all.
        save(&path, &one_match(":uno"), &dir.join("backups")).unwrap();

        // A backups folder that can never be created: its parent is a file.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"not a directory").unwrap();

        assert!(save(&path, &one_match(":dos"), &blocker.join("backups")).is_err());
        assert_eq!(load(&path).unwrap().entries[0].trigger_str(), ":uno");
    }
    fn two_matches() -> MatchFile {
        let mut mf = one_match(":uno");
        mf.entries.extend(one_match(":dos").entries);
        mf
    }

    #[test]
    fn switching_off_moves_the_expansion_to_its_own_file_and_back() {
        let dir = scratch("off");
        let path = dir.join("base.yml");
        let backups = dir.join("backups");
        let mut mf = two_matches();
        save(&path, &mf, &backups).unwrap();
        assert!(!off_path(&path).exists(), "nothing off, no second file");

        mf.off.insert(":dos".to_string());
        save(&path, &mf, &backups).unwrap();
        let base = std::fs::read_to_string(&path).unwrap();
        let off = std::fs::read_to_string(off_path(&path)).unwrap();
        assert!(base.contains(":uno") && !base.contains(":dos"));
        assert!(off.contains(":dos") && !off.contains(":uno"));
        // Beside the library, under its own name. (Before 0.0.12 it also had to start with `_`, the
        // old engine's sign for "do not load"; nothing reads this folder but Khipu now.)
        assert_eq!(off_path(&path), dir.join(crate::yaml::model::OFF_FILE));

        let reloaded = load(&path).unwrap();
        assert_eq!(reloaded.entries.len(), 2);
        assert!(reloaded.is_off(":dos") && !reloaded.is_off(":uno"));

        mf.off.clear();
        save(&path, &mf, &backups).unwrap();
        assert!(!off_path(&path).exists(), "an empty second file is removed, not left empty");
        assert!(std::fs::read_to_string(&path).unwrap().contains(":dos"));
    }

    #[test]
    fn a_library_that_is_all_switched_off_still_loads() {
        let dir = scratch("alloff");
        let path = dir.join("base.yml");
        std::fs::write(off_path(&path), "matches:\n  - trigger: \":uno\"\n    replace: hola\n").unwrap();
        let mf = load(&path).unwrap();
        assert_eq!(mf.entries.len(), 1);
        assert!(mf.is_off(":uno"));
    }

    /// A file broken by hand while Khipu was open is somebody's work: it stays as it is, and so do the
    /// backups.
    #[test]
    fn a_file_broken_after_loading_is_never_saved_over() {
        let dir = scratch("broken-later");
        let path = dir.join("base.yml");
        std::fs::write(&path, "matches:\n  - trigger: \":uno\"\n    replace: hola\n").unwrap();
        let mf = load(&path).unwrap();
        let broken = "matches:\n  - trigger: \":uno\n    replace: [";
        std::fs::write(&path, broken).unwrap();
        assert!(matches!(save(&path, &mf, &dir.join("backups")), Err(SaveError::Io(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        assert!(!dir.join("backups").exists());
    }

    /// What a save interrupted between its two files leaves: the expansion in both. The copy that
    /// fires wins; an identical one in the other file is the leftover and goes, a different one
    /// is someone's text and stays.
    #[test]
    fn an_expansion_in_both_files_is_on_and_only_a_different_copy_is_kept() {
        let dir = scratch("both");
        let path = dir.join("base.yml");
        std::fs::write(&path, "matches:\n  - trigger: \":uno\"\n    replace: hola\n").unwrap();
        std::fs::write(
            off_path(&path),
            "matches:\n  - trigger: \":uno\"\n    replace: hola\n  - trigger: \":uno\"\n    replace: otra\n",
        )
        .unwrap();
        let mf = load(&path).unwrap();
        assert_eq!(mf.entries.len(), 1);
        assert!(!mf.is_off(":uno"));
        assert_eq!(mf.off_kept.len(), 1);

        save(&path, &mf, &dir.join("backups")).unwrap();
        let off = std::fs::read_to_string(off_path(&path)).unwrap();
        assert!(off.contains("otra") && !off.contains("hola"));
    }

    #[test]
    fn a_library_saved_with_a_byte_order_mark_opens_and_saves() {
        let dir = scratch("byte-order-mark");
        let path = dir.join("expansions.yml");
        std::fs::write(&path, "\u{feff}matches:\n- trigger: ;a\n  replace: A\n").unwrap();
        std::fs::write(off_path(&path), "\u{feff}matches:\n- trigger: ;b\n  replace: B\n").unwrap();
        let library = load(&path).unwrap();
        assert_eq!(library.entries.len(), 2);
        save(&path, &library, &dir.join("backups")).unwrap();
        assert_eq!(load(&path).unwrap().entries.len(), 2);
        assert_eq!(crate::transfer::read(&path).ok().map(|e| e.expansions.len()), Some(1));
    }
}
