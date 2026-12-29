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

//! Files that come and go: exporting, importing with its choice of folders, and the logs.
//!
//! **Not here:** the format and what an import may add (`crate::transfer`), and Windows' own dialogs
//! (`crate::shell`).

use std::path::Path;

use super::{AppState, Ask, FileFor};
use crate::app::words;
use crate::i18n::{explain_io, fill};
use crate::transfer::{self, Export, ImportIssue, TransferError};

/// Which half of a transfer the folder picker is standing in front of.
pub enum TransferDirection {
    /// Nothing has been named yet: the picker comes first, and the save dialog after it.
    Export,
    /// The file has already been read, so the picker can offer the folders it turned out to hold.
    Import,
}

/// One folder in the transfer picker, and whether it is travelling.
pub struct TransferGroup {
    /// `None` is the group of expansions that were never put in a folder.
    pub folder: Option<String>,
    pub count: usize,
    pub selected: bool,
}

/// An export or an import held back until the user says which folders it covers.
///
/// The document is carried here whole — already built, for an export, and already read, for an
/// import — and the folders are filtered out of it only when the picker is confirmed. An import
/// cannot ask the question any earlier than this: until the file has been read there is no way to
/// know which folders are in it.
pub struct PendingTransfer {
    pub direction: TransferDirection,
    pub export: Export,
    pub groups: Vec<TransferGroup>,
    /// Imports only: expansions in the file that the picker does not offer, because nothing in
    /// their folder can be added. Added to the skipped count at the end. See
    /// [`crate::transfer::import_groups`].
    pub left_out: usize,
    pub issues: Vec<(usize, String, ImportIssue)>,
}

impl PendingTransfer {
    /// Every folder selected to begin with, so confirming the picker without touching anything
    /// does exactly what the button did before the picker existed.
    ///
    /// Takes the groups already computed rather than working them out again: the caller had to
    /// count them to know whether the picker was worth showing at all.
    fn new(
        direction: TransferDirection,
        export: Export,
        groups: Vec<(Option<String>, usize)>,
    ) -> Self {
        Self {
            direction,
            export,
            groups: groups
                .into_iter()
                .map(|(folder, count)| TransferGroup {
                    folder,
                    count,
                    selected: true,
                })
                .collect(),
            left_out: 0,
            issues: Vec::new(),
        }
    }
}

impl AppState {
    /// Writes one folder's expansions out to a file, with nothing to choose between first: the
    /// folder was already named by the screen this came from.
    pub fn export_folder(&mut self, folder: &str) {
        let export = transfer::build_export(&self.match_file.entries, |trigger| {
            self.settings.folder_of(trigger).map(str::to_owned)
        }, |trigger| self.match_file.is_off(trigger), |trigger| self.settings.is_favorite(trigger));
        let export = transfer::retain_folders(export, &[Some(folder.to_owned())]);
        if !export.expansions.is_empty() {
            self.ask(Ask::File(FileFor::Export { export, folder: Some(folder.to_owned()) }));
        }
    }

    /// Writes the expansions the list shows out to a file the user picks.
    ///
    /// With two or more folders in play the picker comes first, so that sending one folder to a
    /// colleague does not mean handing over the whole collection. With one folder or none there is
    /// nothing to choose between, and the question is skipped rather than asked with a single
    /// possible answer.
    pub fn export_expansions(&mut self) {
        let export = transfer::build_export(&self.match_file.entries, |trigger| {
            self.settings.folder_of(trigger).map(str::to_string)
        }, |trigger| self.match_file.is_off(trigger), |trigger| self.settings.is_favorite(trigger));

        let groups = transfer::groups(&export);
        if groups.len() < 2 {
            self.ask(Ask::File(FileFor::Export { export, folder: None }));
            return;
        }
        self.pending_transfer = Some(PendingTransfer::new(
            TransferDirection::Export,
            export,
            groups,
        ));
    }

    /// Asks where to write the logs file: see [`crate::support`].
    pub fn save_logs(&mut self) {
        self.ask(Ask::File(FileFor::Logs));
    }

    /// Asks for a file to add the expansions of. Never replaces anything: see
    /// [`crate::transfer::merge`].
    pub fn import_expansions(&mut self) {
        self.ask(Ask::File(FileFor::Import));
    }

    /// The file that was asked for. Nothing calls this when the dialog was closed without one, which
    /// is not an error worth a message.
    pub fn picked(&mut self, file: FileFor, path: &Path) {
        match file {
            FileFor::Export { export, .. } => self.write_export(path, &export),
            FileFor::Logs => self.write_logs(path),
            FileFor::Import => self.read_import(path),
        }
    }

    fn write_export(&mut self, path: &Path, export: &Export) {
        let t = self.t();
        let count = export.expansions.len();
        match transfer::write(path, export) {
            Ok(()) => self.set_info_banner(fill(t.export_done, &[("n", &count.to_string())])),
            Err(e) => self.set_error_banner(fill(t.export_error, &[("err", &explain_io(t, &e))])),
        }
    }

    fn write_logs(&mut self, path: &Path) {
        let t = self.t();
        let report = crate::support::report(&self.match_file, self.paused, self.settings.excluded_apps.len());
        match std::fs::write(path, report) {
            Ok(()) => {
                let done = words::text(
                    self,
                    "Registros guardados. Envía el archivo a quien te ayuda.",
                    "Logs saved. Send the file to whoever is helping you.",
                    "Na-save ang mga log. Ipadala ang file sa tumutulong sa iyo.",
                    "लॉग सहेजे गए। फ़ाइल उसे भेजें जो आपकी मदद कर रहा है।",
                );
                self.set_info_banner(done);
            }
            Err(e) => self.set_error_banner(explain_io(t, &e)),
        }
    }

    /// The file is read before anything is asked, because until it has been read there is no way
    /// to know which folders it holds — and those are what the picker offers.
    fn read_import(&mut self, path: &Path) {
        let t = self.t();
        let mut export = match transfer::read(path) {
            Ok(export) => export,
            Err(TransferError::Io(e)) => {
                self.set_error_banner(fill(t.import_error, &[("err", &explain_io(t, &e))]));
                return;
            }
            Err(TransferError::TooLarge) => {
                self.set_error_banner(t.import_too_large);
                return;
            }
            Err(_) => {
                // "Not one of ours" and "valid but empty" land in the same place: either way there
                // is nothing to add, and the file is the thing to look at.
                self.set_error_banner(t.import_not_ours);
                return;
            }
        };

        let issues = transfer::prepare_native(&self.match_file.entries, &mut export);
        // Counted against what is already here, so each folder offers what it will really add.
        let (groups, left_out) = transfer::import_groups(&self.match_file.entries, &export);
        if groups.len() < 2 && issues.is_empty() {
            self.merge_import(export, 0);
            return;
        }
        let mut pending = PendingTransfer::new(TransferDirection::Import, export, groups);
        pending.left_out = left_out;
        pending.issues = issues;
        self.pending_transfer = Some(pending);
    }

    /// Adds an already-read import to what is there, and says what happened. `left_out` is the
    /// number of expansions the picker already knew would be skipped and so never offered.
    fn merge_import(&mut self, export: Export, left_out: usize) {
        let t = self.t();
        let merged = transfer::merge(&self.match_file.entries, export);
        let added = merged.added.len();
        let skipped = merged.skipped + left_out;

        if added == 0 {
            self.set_info_banner(fill(t.import_none_added, &[("k", &skipped.to_string())]));
            return;
        }

        // Also what a failed write goes back to: otherwise the list would show expansions that are
        // not in the file, and the next successful save would write them in unasked.
        let before = self.snapshot();
        self.match_file.entries.extend(merged.added);
        self.match_file.off.extend(merged.off);
        for (trigger, folder) in &merged.folders {
            self.settings.set_folder(trigger, folder.clone());
        }
        for trigger in &merged.favorites {
            self.settings.set_favorite(trigger, true);
        }
        if !self.save_settings() {
            self.put_back(before);
            return;
        }
        self.touch_list();

        let message = if skipped == 0 {
            fill(t.import_done, &[("n", &added.to_string())])
        } else {
            fill(
                t.import_done_skipped,
                &[("n", &added.to_string()), ("k", &skipped.to_string())],
            )
        };
        if self.save_and_announce(message) {
            self.record(before, true);
        } else {
            self.put_back(before);
        }
    }

    /// Closes a folder picker without exporting or importing anything.
    pub fn cancel_pending_transfer(&mut self) {
        self.pending_transfer = None;
    }

    pub fn close_library_review(&mut self) {
        self.review_open = false;
        if !self.settings.library_review_seen {
            self.settings.library_review_seen = true;
            self.save_settings();
        }
    }

    /// Carries out the transfer the picker was standing in front of, with the chosen folders only.
    pub fn confirm_pending_transfer(&mut self) {
        let Some(pending) = self.pending_transfer.take() else {
            return;
        };

        let keep: Vec<Option<String>> = pending
            .groups
            .into_iter()
            .filter(|group| group.selected)
            .map(|group| group.folder)
            .collect();
        if keep.is_empty() {
            // The picker will not let its own button be pressed in this state; this is the second
            // line of defence. An export of nothing would still write a file, and an import of
            // nothing would announce "added: 0" as though something had gone wrong.
            return;
        }

        let export = transfer::retain_folders(pending.export, &keep);
        match pending.direction {
            TransferDirection::Export => {
                let folder = match keep.as_slice() {
                    [Some(name)] => Some(name.clone()),
                    _ => None,
                };
                self.ask(Ask::File(FileFor::Export { export, folder }));
            }
            TransferDirection::Import => self.merge_import(export, pending.left_out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::sample;

    #[test]
    fn a_file_is_asked_for_and_never_waited_for() {
        let mut state = sample("asks", &[";a", ";b"]);
        state.export_expansions();
        state.toggle_pause();
        let mut asks = state.take_asks().into_iter();
        let (Some(Ask::File(file)), Some(Ask::TogglePause), None) = (asks.next(), asks.next(), asks.next()) else {
            panic!("Both, in order")
        };
        assert!(state.take_asks().is_empty());
        let path = state.backups_dir.with_file_name("sent.yml");
        state.picked(file, &path);
        assert!(crate::transfer::read(&path).is_ok_and(|sent| sent.expansions.len() == 2));
        // The same file back: nothing in it is new.
        state.picked(FileFor::Import, &path);
        assert!(state.match_file.entries.len() == 2 && state.banner.is_some());
    }
}
