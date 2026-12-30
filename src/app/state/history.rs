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

//! Taking changes back and doing them again: what a step holds, and what undoes one that could not be
//! written.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

use super::notes::POSTED;
use super::{AppState, BannerKind, View};
use crate::app::words;
use crate::i18n::fill;
use crate::yaml::io as yaml_io;
use crate::yaml::model::MatchEntry;

/// The changes that can be taken back, and the ones taken back that can be done again.
///
/// Saving, deleting, starring, switching off and filing into folders each push a step here — so
/// none of them needs to ask first whether it is wanted, and none of them is final the moment it is
/// done: the island offers «Deshacer» for a few seconds, and Ctrl+Z and the ⋯ menu go on offering it
/// after the island has gone.
///
/// Only while the list is as the last step left it. Anything that changes the list without a step
/// (the file edited by hand, the prefix renamed in Ajustes) makes `revision` fall behind, and the
/// history is let go of: putting back an old state would wipe out that change too, unseen.
#[derive(Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    revision: u64,
}

/// One step of the [`History`]: everything as it was on the other side of it.
struct Step {
    state: Snapshot,
    /// Whether `expansions.yml` differs across it, so that taking it back must write the file and hand
    /// the expansions to the typing watcher again. Not for a star or a folder, which live in `settings.json` alone.
    file: bool,
    /// What the island said when it was done ("Expansión eliminada"), said again when it is undone.
    said: String,
}

/// How many steps back Ctrl+Z reaches. Each holds a copy of the expansions, so the history cannot
/// be endless; fifty is far more than anyone retraces, and small beside the expansions themselves.
const HISTORY_DEPTH: usize = 50;

/// The expansions, which of them are off, and the folders and stars filed against them — the
/// whole of what a save or a deletion touches, and nothing of the window's own preferences.
pub struct Snapshot {
    entries: Vec<MatchEntry>,
    off: BTreeSet<String>,
    folder_by_trigger: BTreeMap<String, String>,
    folders: BTreeSet<String>,
    favorites: BTreeSet<String>,
    /// The list's revision when it was taken: see [`AppState::record`].
    revision: u64,
    /// The number the next message will take: one posted since is about the change made since.
    posted: u64,
}

impl AppState {
    /// Everything a change can touch, as it is now, for the [`History`] and for a change whose file
    /// cannot be written to be taken back.
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot {
            entries: self.match_file.entries.clone(),
            off: self.match_file.off.clone(),
            folder_by_trigger: self.settings.folder_by_trigger.clone(),
            folders: self.settings.folders.clone(),
            favorites: self.settings.favorites.clone(),
            revision: self.list_revision,
            posted: POSTED.load(Ordering::Relaxed),
        }
    }

    /// Puts back what a snapshot holds, in memory and in `settings.json` — everything but
    /// `expansions.yml`. A change whose file could not be written comes back through here: the red
    /// banner says why, and the list never hides a row that still expands.
    pub(super) fn put_back(&mut self, snapshot: Snapshot) {
        self.restore(snapshot);
        let _ = self.settings_store.save(&self.settings);
    }

    /// The same in memory alone.
    fn restore(&mut self, snapshot: Snapshot) {
        let Snapshot { entries, off, folder_by_trigger, folders, favorites, .. } = snapshot;
        self.match_file.entries = entries;
        self.match_file.off = off;
        self.settings.folder_by_trigger = folder_by_trigger;
        self.settings.folders = folders;
        self.settings.favorites = favorites;
        self.touch_list();
    }

    /// Keeps a change just made in the [`History`], `before` being everything as it was, and lets
    /// the message it posted take it back. Only a plain message: a save that came with a warning
    /// is in red, and the warning is the thing to read. Nor one said inside Ajustes, which went to
    /// its own note and left whatever was in the banner there. A change that said nothing — a star,
    /// a new empty folder — is kept all the same, for Ctrl+Z.
    pub(super) fn record(&mut self, before: Snapshot, file: bool) {
        // What the island said about it, said again when it is undone.
        let said = self
            .note_slot(self.settings_open)
            .as_ref()
            .filter(|b| b.seq >= before.posted)
            .map(|b| b.message.clone())
            .unwrap_or_default();
        let posted = before.posted;
        if before.revision != self.history.revision {
            // Something changed the list since the last step without leaving one: the old steps
            // would take that away too.
            self.history = History::default();
        }
        self.history.done.push(Step { state: before, file, said });
        if self.history.done.len() > HISTORY_DEPTH {
            self.history.done.remove(0);
        }
        self.history.undone.clear();
        self.history.revision = self.list_revision;
        let revision = self.list_revision;
        if self.settings_open {
            return;
        }
        if let Some(banner) = self.banner.as_mut().filter(|b| b.kind == BannerKind::Info && b.seq >= posted) {
            banner.undo = Some(revision);
        }
    }

    /// Whether Ctrl+Z has something to take back.
    pub fn can_undo(&self) -> bool {
        self.history.revision == self.list_revision && !self.history.done.is_empty()
    }

    /// Whether Ctrl+Y has something to do again.
    pub fn can_redo(&self) -> bool {
        self.history.revision == self.list_revision && !self.history.undone.is_empty()
    }

    /// Takes back the last change. `quiet` when the island's own «Deshacer» asked: the list going
    /// back, and the island to «+», is the answer. From the keyboard or the menu the change may be
    /// nowhere in sight, so the island says what was taken back.
    ///
    /// Going across closes whatever is open, so while an expansion is written it is not done.
    pub fn undo(&mut self, quiet: bool) {
        if !matches!(self.view, View::Edit(_))
            && self.can_undo()
            && let Some(step) = self.history.done.pop()
        {
            self.step_across(step, true, quiet);
        }
    }

    /// Does again the last change taken back.
    pub fn redo(&mut self) {
        if !matches!(self.view, View::Edit(_))
            && self.can_redo()
            && let Some(step) = self.history.undone.pop()
        {
            self.step_across(step, false, false);
        }
    }

    /// Puts back the state on the other side of `step`, and keeps where it came from as the step
    /// that leads back: undone, it waits to be done again, and done again, to be undone.
    fn step_across(&mut self, step: Step, undoing: bool, quiet: bool) {
        let Step { state, file, said } = step;
        let here = self.snapshot();
        self.banner = None;
        self.restore(state);
        if !self.save_settings() {
            // The folders and stars are still on disk as they were, so on screen too.
            self.restore(here);
            self.history = History::default();
            return;
        }
        self.clear_selection();
        // Whatever was open was about an expansion that may no longer be there.
        self.view = View::List;
        let t = self.t();
        if file {
            match yaml_io::save(&self.match_file_path, &self.match_file, &self.backups_dir) {
                Ok(warnings) => {
                    if let Some(warning) = warnings.message(t) {
                        self.set_error_banner(warning);
                    }
                }
                Err(e) => {
                    // Not on disk, so not on screen: back to where it was. The history goes with it,
                    // its steps no longer lining up with what the file holds.
                    self.put_back(here);
                    self.history = History::default();
                    self.set_error_banner(e.friendly_message(t));
                    return;
                }
            }
        }
        // A change that said nothing is undone saying nothing: it was in sight, a star or a folder.
        if !quiet && !said.is_empty() && self.banner.is_none() {
            let template = if undoing { t.undone_what } else { t.redone_what };
            self.set_info_banner(fill(template, &[("what", words::without_stop(&said))]));
        }
        let back = Step { state: here, file, said };
        if undoing {
            self.history.undone.push(back);
        } else {
            self.history.done.push(back);
        }
        self.history.revision = self.list_revision;
    }
}
