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

//! Changing the library: saving, renaming, switching off and deleting expansions, and their folders.
//!
//! Every change goes the same way: a [`super::history::Snapshot`], the change in memory, the file, and a step in the
//! [`super::history::History`]. If the file cannot be written the snapshot goes back, so the list never shows what the
//! disk does not have.

use std::collections::HashSet;

use super::{AppState, View};
use crate::app::draft::EditState;
use crate::i18n::{fill, fill_count};
use crate::yaml::io as yaml_io;
use crate::yaml::model::MatchEntry;

impl AppState {
    /// Stars or unstars one expansion, at once: a star is a mark on the list, not an edit, and
    /// asking for Guardar to keep one would be asking for a step nobody expects.
    pub fn set_favorite(&mut self, trigger: &str, on: bool) {
        if self.settings.is_favorite(trigger) == on {
            return;
        }
        let before = self.snapshot();
        self.settings.set_favorite(trigger, on);
        self.touch_list();
        if self.save_settings() {
            self.record(before, false);
        } else {
            self.put_back(before);
        }
    }

    /// Removes every entry whose trigger is in `triggers`, cleaning up their folder assignments
    /// too. Matches by trigger rather than index, which moves as they go.
    fn remove_by_triggers(&mut self, triggers: &[String]) {
        // A `HashSet` membership check keeps this O(n) even for a huge bulk delete — `.retain`
        // with `.any(...)` over `triggers` for every entry would be O(entries × triggers), which
        // gets slow fast once both sides are in the thousands.
        let to_remove: HashSet<&str> = triggers.iter().map(String::as_str).collect();
        self.match_file
            .entries
            .retain(|e| !to_remove.contains(e.trigger_str()));
        self.match_file.prune_off();
        for t in triggers {
            self.settings.remove_trigger(t);
            self.selection_forget(t);
        }
        let _ = self.settings_store.save(&self.settings);
        self.touch_list();
    }

    /// Deletes what is ticked, as [`AppState::delete`] does.
    pub fn delete_selected(&mut self) {
        // Only what is still in the file: the selection holds names no row answers to while a
        // rename is being followed.
        let triggers = self.triggers_where(|state, trigger| state.selected.contains(trigger));
        if triggers.is_empty() {
            return;
        }
        let before = self.snapshot();
        self.remove_by_triggers(&triggers);
        self.clear_selection();
        let message = fill_count(self.t().selection_deleted, triggers.len(), &[]);
        if self.save_and_announce(message) {
            self.record(before, true);
        } else {
            self.put_back(before);
        }
    }

    /// Deletes a folder and every expansion in it, as [`AppState::delete`] does.
    pub fn delete_folder(&mut self, folder: &str) {
        let triggers = self.triggers_where(|state, trigger| state.settings.folder_of(trigger) == Some(folder));
        let before = self.snapshot();
        let message = fill_count(self.t().folder_deleted, triggers.len(), &[("name", folder)]);
        // The name goes with the contents. Left behind, the folder would come back as an empty one
        // the moment the list was rebuilt.
        self.settings.forget_folder(folder);
        // An empty folder is only a name in the settings: the expansions are not written for it.
        let written = !triggers.is_empty();
        let done = if written {
            self.remove_by_triggers(&triggers);
            self.save_and_announce(message)
        } else {
            let done = self.save_settings();
            if done {
                self.touch_list();
                self.set_info_banner(message);
            }
            done
        };
        if !done {
            self.put_back(before);
            return;
        }
        self.clear_selection();
        self.view = View::List;
        self.record(before, written);
    }

    /// The triggers `keep` answers to, in the order of the file.
    pub(super) fn triggers_where(&self, keep: impl Fn(&Self, &str) -> bool) -> Vec<String> {
        self.match_file.entries.iter().map(MatchEntry::trigger_label).filter(|trigger| keep(self, trigger)).collect()
    }

    /// Makes a folder that holds nothing yet. Returns whether the name was free.
    pub fn create_folder(&mut self, name: &str) -> bool {
        let before = self.snapshot();
        if !self.settings.create_folder(name) {
            let t = self.t();
            self.set_error_banner(fill(t.folder_name_taken, &[("name", name.trim())]));
            return false;
        }
        if !self.save_settings() {
            self.put_back(before);
            return false;
        }
        self.touch_list();
        self.record(before, false);
        true
    }

    /// Deletes the expansion at `index` of the file. Nothing is asked: it goes, and the island offers
    /// to take it back, as Ctrl+Z does. By place and not by trigger, because a hand-edited file can
    /// hold two with the same one.
    ///
    /// Unlike [`AppState::delete_selected`] this leaves the selection alone: deleting one row is no
    /// reason to forget what was ticked in the list.
    pub fn delete(&mut self, index: usize) {
        let Some(trigger) = self.match_file.entries.get(index).map(MatchEntry::trigger_label) else {
            return;
        };
        let before = self.snapshot();
        self.match_file.entries.remove(index);
        self.match_file.prune_off();
        // Its folder and star are filed by trigger, and stay for the other one that has it.
        if !self.match_file.entries.iter().any(|e| e.trigger_str() == trigger) {
            self.settings.remove_trigger(&trigger);
            self.selection_forget(&trigger);
        }
        let _ = self.settings_store.save(&self.settings);
        self.touch_list();
        self.view = View::List;
        let t = self.t();
        if self.save_and_announce(t.expansion_deleted) {
            self.record(before, true);
        } else {
            self.put_back(before);
        }
    }

    /// Gives a folder another name. The same one, or none, is no change.
    pub fn rename_folder(&mut self, old: &str, new: &str) {
        let new = new.trim().to_string();
        if new.is_empty() || new == old {
            return;
        }
        let t = self.t();
        if self.settings.all_folder_names().iter().any(|f| f == &new) {
            self.set_error_banner(fill(t.folder_name_taken, &[("name", &new)]));
            return;
        }
        let before = self.snapshot();
        for folder in self.settings.folder_by_trigger.values_mut() {
            if folder == old {
                *folder = new.clone();
            }
        }
        // And the declaration, when there is one — otherwise renaming an empty folder would leave
        // the old name behind and create a second, equally empty one beside it.
        if self.settings.folders.remove(old) {
            self.settings.folders.insert(new.clone());
        }
        if !self.save_settings() {
            self.put_back(before);
            return;
        }
        for folder in self.folder.iter_mut().chain(&mut self.recent_folders).filter(|folder| **folder == old) {
            folder.clone_from(&new);
        }
        self.touch_list();
        if matches!(self.view, View::FolderOptions(ref f) if f == old) {
            self.view = View::FolderOptions(new.clone());
        }
        self.set_info_banner(fill(t.folder_renamed, &[("name", &new)]));
        self.record(before, false);
    }

    /// Reconciles the folder map with the file, once, at startup.
    ///
    /// See [`crate::settings::Settings::drop_folders_not_in`] for what an orphan assignment costs. Every entry is
    /// checked, not just the ones the list shows: an advanced match is invisible here but is very
    /// much still in the file, and its folder is not stale just because this app declines to draw
    /// a row for it.
    ///
    /// Skipped when the file could not be read. A failed load leaves an empty model behind, and
    /// pruning against that would delete every folder the user has for the one reason that is
    /// certainly not their doing — the same reasoning that stops [`Self::save_and_announce`] from
    /// writing.
    ///
    /// Skipped too when there is nothing in the file: a library moved away or lost for a moment looks
    /// just like that, and its folders and stars exist nowhere else to come back with it.
    pub(super) fn drop_orphan_folders(&mut self) {
        if self.load_error.is_some() || self.match_file.entries.is_empty() {
            return;
        }
        let live: HashSet<String> = self
            .match_file
            .entries
            .iter()
            .map(MatchEntry::trigger_label)
            .collect();
        // Written back only when something actually went, so an ordinary start still touches
        // nothing on disk.
        if self.settings.drop_folders_not_in(&live) > 0 {
            let _ = self.settings_store.save(&self.settings);
        }
    }

    /// Moves a group of expansions into `folder`, or clears their folder if `None`, wherever that was
    /// chosen: the dialog, the island, what an expansion was dropped on.
    pub fn assign_folder_to_triggers(&mut self, triggers: &[String], folder: Option<String>) {
        self.moving = None;
        // Where each of these lived a moment ago, so the message can offer to put them back — and,
        // first, so anything already where it is being sent can be dropped from the operation.
        //
        // Without this, dragging an expansion that belongs to no folder onto the empty strip that
        // means "no folder" still announced a move and offered to undo one. Nothing had changed.
        // A gesture that does nothing should say nothing.
        //
        // A trigger that no longer names anything is dropped here rather than filed. The folder map
        // is keyed by trigger, and a key with no expansion behind it is unreachable: the list groups
        // only rows that exist, so no folder header is ever drawn for it and there is nothing to
        // click to rename or delete it — while it goes on offering its folder in the edit form's
        // picker and goes on claiming that name against a real folder being renamed.
        let previous: Vec<(String, Option<String>)> = {
            let live: HashSet<&str> = self
                .match_file
                .entries
                .iter()
                .map(MatchEntry::trigger_str)
                .collect();
            triggers
                .iter()
                .filter(|trigger| live.contains(trigger.as_str()))
                .map(|trigger| {
                    (
                        trigger.clone(),
                        self.settings.folder_of(trigger).map(str::to_string),
                    )
                })
                .filter(|(_, was)| was.as_deref() != folder.as_deref())
                .collect()
        };

        if previous.is_empty() {
            return;
        }
        let triggers: Vec<String> = previous.iter().map(|(t, _)| t.clone()).collect();
        let triggers = &triggers[..];

        let before = self.snapshot();
        for trigger in triggers {
            self.settings.set_folder(trigger, folder.clone());
        }
        if !self.save_settings() {
            self.put_back(before);
            return;
        }
        // By the name it was filed under, which has no spaces around it.
        if let Some(folder) = self.settings.folder_of(&triggers[0]).map(str::to_owned) {
            self.recent_folders.retain(|recent| *recent != folder);
            self.recent_folders.insert(0, folder);
        }
        self.touch_list();
        self.clear_selection();
        let t = self.t();
        let n = triggers.len();
        match &folder {
            Some(f) => self.set_info_banner(fill_count(t.moved_to_folder, n, &[("name", f)])),
            None => self.set_info_banner(fill_count(t.removed_from_folder, n, &[])),
        }
        self.record(before, false);
    }

    /// Switches expansions off, or back on.
    ///
    /// Off, an expansion stays in the list and in its folder, but moves to `expansions-off.yml`, which
    /// typing does not read, and leaves the launcher. On, it goes back to `expansions.yml` and to both.
    /// Those already where they are asked to be are dropped first, so the message counts only what
    /// actually changed — and a gesture that changes nothing says nothing.
    pub fn set_off(&mut self, triggers: &[String], off: bool) {
        let changing: Vec<String> = triggers
            .iter()
            .filter(|trigger| self.match_file.is_off(trigger) != off)
            .filter(|trigger| {
                self.match_file
                    .entries
                    .iter()
                    .any(|e| matches!(e, MatchEntry::Simple(m) if m.trigger == **trigger))
            })
            .cloned()
            .collect();
        if changing.is_empty() {
            return;
        }

        let before = self.snapshot();
        for trigger in &changing {
            if off {
                self.match_file.off.insert(trigger.clone());
            } else {
                self.match_file.off.remove(trigger);
            }
        }
        // Switched off, an expansion also goes to the end of the list in memory, because that is
        // where the next start will find it: read back, the file of switched-off expansions comes
        // after `expansions.yml`. Left where it was, the order on screen would change on a restart.
        if off {
            let (moving, staying): (Vec<MatchEntry>, Vec<MatchEntry>) = std::mem::take(&mut self.match_file.entries)
                .into_iter()
                .partition(|e| changing.iter().any(|t| t == e.trigger_str()));
            self.match_file.entries = staying;
            self.match_file.entries.extend(moving);
        }
        self.touch_list();

        let t = self.t();
        let template = if off { t.turned_off } else { t.turned_on };
        let message = fill_count(template, changing.len(), &[]);
        if self.save_and_announce(message) {
            self.record(before, true);
        } else {
            // Not on disk, so not on screen either: the red banner says why.
            self.put_back(before);
        }
    }

    /// Whether another expansion already has this trigger, compared the way the typing watch
    /// matches: two spellings of the same accented letter are the same trigger.
    pub fn trigger_taken(&self, trigger: &str, except: Option<usize>) -> bool {
        self.match_file.entries.iter().enumerate().any(|(i, entry)| {
            Some(i) != except && khipu_typing::same_trigger(entry.trigger_str(), trigger)
        })
    }

    /// Moves what is filed by trigger along with an expansion just renamed. In a hand-edited file
    /// another one may still have the old trigger, and it keeps its folder, star and off mark.
    fn follow_rename(&mut self, old: &str, new: &str) {
        let twin = old != new && self.match_file.entries.iter().any(|e| e.trigger_str() == old);
        let folder = self.settings.folder_of(old).map(str::to_owned);
        let (favorite, off) = (self.settings.is_favorite(old), self.match_file.is_off(old));
        self.match_file.rename_trigger(old, new);
        self.settings.rename_trigger(old, new);
        self.selection_rename(old, new);
        if twin {
            self.settings.set_folder(old, folder);
            self.settings.set_favorite(old, favorite);
            if off {
                self.match_file.off.insert(old.to_owned());
            }
        }
    }

    pub fn save_edit(&mut self, edit: &EditState) {
        let t = self.t();
        let new_match = edit.build_match();
        if new_match.trigger.trim().is_empty() {
            self.set_error_banner(t.trigger_empty);
            return;
        }

        // Advanced matches count too. They are not shown in the list, so a trigger that collides
        // with one would look free, save without complaint, and then never fire.
        if self.trigger_taken(&new_match.trigger, edit.editing_index) {
            self.set_error_banner(fill(t.trigger_duplicate, &[("name", &new_match.trigger)]));
            return;
        }

        let previous_trigger = edit.editing_index.and_then(|i| match &self.match_file.entries[i] {
            MatchEntry::Simple(m) => Some(m.trigger.clone()),
            MatchEntry::Advanced(_) => None,
        });

        // What to put back if the file cannot be written. Until `expansions.yml` has it, the edit exists
        // only in the form — so the form stays, and the list must not show a row that disk lacks.
        let before = self.snapshot();

        match edit.editing_index {
            Some(index) => self.match_file.entries[index] = MatchEntry::Simple(new_match.clone()),
            None => self.match_file.entries.push(MatchEntry::Simple(new_match.clone())),
        }

        if let Some(previous_trigger) = &previous_trigger {
            self.follow_rename(previous_trigger, &new_match.trigger);
        }
        self.settings.set_folder(&new_match.trigger, edit.resolved_folder(&self.settings.all_folder_names()));
        self.settings.set_favorite(&new_match.trigger, edit.favorite);
        self.touch_list();

        if self.save_settings() && self.save_and_announce(t.expansion_saved) {
            self.view = View::List;
            self.saved = Some(new_match.trigger);
            self.record(before, true);
        } else {
            // The red banner `save_and_announce` raised says why; the draft is still on screen,
            // untouched, to try again or cancel.
            self.put_back(before);
            if let Some(previous_trigger) = &previous_trigger {
                self.selection_rename(&new_match.trigger, previous_trigger);
            }
        }
    }

    /// Gives one expansion a new trigger, the way the editor would, without opening it: its
    /// folder, star, off mark and place in a selection go with it, and the island offers it back.
    /// Returns whether it was written; a refusal raises its own banner.
    pub fn rename_expansion(&mut self, old: &str, new: &str) -> bool {
        let t = self.t();
        let new = new.trim();
        if new.is_empty() {
            self.set_error_banner(t.trigger_empty);
            return false;
        }
        if new == old {
            return true;
        }
        let Some(index) = self
            .match_file
            .entries
            .iter()
            .position(|e| matches!(e, MatchEntry::Simple(m) if m.trigger == old))
        else {
            return false;
        };
        if self.trigger_taken(new, Some(index)) {
            self.set_error_banner(fill(t.trigger_duplicate, &[("name", new)]));
            return false;
        }

        let before = self.snapshot();

        if let MatchEntry::Simple(m) = &mut self.match_file.entries[index] {
            m.trigger = new.to_owned();
        }
        self.follow_rename(old, new);
        self.touch_list();

        if self.save_settings() && self.save_and_announce(t.trigger_changed) {
            self.record(before, true);
            true
        } else {
            self.put_back(before);
            self.selection_rename(new, old);
            false
        }
    }

    /// Writes `expansions.yml` and says so. The typing watch picks the change up right after
    /// ([`Self::publish_typing`]). Returns whether the file was written.
    pub(super) fn save_and_announce(&mut self, success_message: impl Into<String>) -> bool {
        // The model never came from disk. Writing it back would put an empty file where one we
        // could not read used to be, and every expansion in it would be gone. Say so instead, in
        // the same words the dialog at startup used.
        if let Some(message) = self.load_error.clone() {
            self.set_error_banner(message);
            return false;
        }
        let t = self.t();
        match yaml_io::save(&self.match_file_path, &self.match_file, &self.backups_dir) {
            Ok(warnings) => {
                self.announce(success_message.into(), warnings.message(t));
                true
            }
            Err(e) => {
                self.set_error_banner(e.friendly_message(t));
                false
            }
        }
    }

    /// Says what a write did, with any warning under it in the red banner.
    pub(super) fn announce(&mut self, message: String, warning: Option<String>) {
        match &warning {
            None => self.set_info_banner(message),
            Some(warning) => self.set_error_banner(format!("{message}\n\n{warning}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{View, sample};

    #[test]
    fn saving_with_a_folder_half_named_goes_to_the_one_there_is() {
        let mut state = sample("half-named", &[";a", ";b"]);
        state.assign_folder_to_triggers(&[";a".into()], Some("Trabajo".into()));
        state.start_editing(";b");
        let View::Edit(draft) = &mut state.view else { panic!("the editor is open") };
        draft.choosing_new_folder = true;
        draft.new_folder_input = "trabajo".into();
        let draft = draft.clone();
        state.save_edit(&draft);
        assert_eq!(state.settings.all_folder_names(), ["Trabajo"]);
        assert_eq!(state.settings.folder_by_trigger[";b"], "Trabajo");
    }

    #[test]
    fn a_folder_renamed_is_still_the_one_being_shown() {
        let mut state = sample("renamed", &[";a"]);
        state.assign_folder_to_triggers(&[";a".into()], Some("Casa".into()));
        state.show_folder(Some("Casa".into()));
        state.rename_folder("Casa", "Hogar");
        assert_eq!((state.folder.as_deref(), &state.recent_folders[..]), (Some("Hogar"), &["Hogar".to_owned()][..]));
    }
}
