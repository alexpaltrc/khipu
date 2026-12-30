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

//! Changing the first characters of the triggers: the prefix of Ajustes, with the question about the
//! expansions already there, and the one of a whole folder.
//!
//! **Not here:** what each trigger would become (`crate::folders`).

use std::collections::{HashMap, HashSet};

use super::AppState;
use crate::app::words;
use crate::folders;
use crate::i18n::{explain_io, fill, fill_count};
use crate::yaml::io as yaml_io;
use crate::yaml::model::MatchEntry;

impl AppState {
    pub fn set_prefix(&mut self, prefix: String) {
        if prefix.trim().is_empty() {
            return;
        }
        // The first prefix left behind is the one the expansions still carry, however many are
        // tried after it (or typed a key at a time) before they are renamed.
        if self.settings.prefix != prefix {
            self.prefix_before.get_or_insert_with(|| self.settings.prefix.clone());
            self.prefix_kept.get_or_insert_with(|| self.settings.prefix.clone());
        }
        self.settings.prefix = prefix;
        self.prefix_due = true;
        self.save_settings();
    }

    /// Right after a new prefix is picked in Ajustes: if expansions still carry the one before,
    /// one question offers to change them too. Nothing to change, nothing asked — the new prefix
    /// was only ever for the expansions still to come.
    pub fn offer_prefix_rename(&mut self) {
        self.prefix_due = false;
        let new_prefix = self.settings.prefix.clone();
        let before = self.prefix_before.clone();
        let mut renamed = Vec::new();
        let mut resulting: Vec<String> = Vec::new();

        for entry in &self.match_file.entries {
            if let MatchEntry::Simple(m) = entry {
                // What stays as it is (`:--`, a trigger already wearing the new prefix) is still
                // listed below, so a rename that would land on one of them is caught as the
                // collision it is. The rule itself: [`folders::retarget`].
                let new_trigger = folders::retarget(&m.trigger, before.as_deref(), &new_prefix)
                    .unwrap_or_else(|| m.trigger.clone());
                resulting.push(new_trigger.clone());
                if new_trigger != m.trigger {
                    renamed.push((m.trigger.clone(), new_trigger));
                }
            } else {
                resulting.push(entry.trigger_label());
            }
        }

        let t = self.t();
        if renamed.is_empty() {
            self.prefix_kept = None;
            return;
        }

        let mut seen = HashSet::new();
        let mut collisions = Vec::new();
        for r in &resulting {
            if !seen.insert(folders::reservation(r)) {
                collisions.push(r.clone());
            }
        }
        if !collisions.is_empty() {
            self.set_error_banner(fill(
                t.prefix_collision,
                &[("list", &collisions.join(", "))],
            ));
            self.prefix_kept = None;
            return;
        }

        self.prefix_rename = Some(renamed);
    }

    /// The prefix question answered yes: exactly the renames it listed.
    pub fn accept_prefix_rename(&mut self) {
        let Some(renamed) = self.prefix_rename.take() else {
            return;
        };
        let t = self.t();
        let before = self.snapshot();

        // Exactly the renames the question listed: worked out again here, `:--` lost its symbols
        // to the prefix alone, a change nobody was shown and the collision check never saw.
        let by_old: HashMap<&str, &str> =
            renamed.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();
        for entry in &mut self.match_file.entries {
            if let MatchEntry::Simple(m) = entry
                && let Some(new) = by_old.get(m.trigger.as_str())
            {
                m.trigger = (*new).to_owned();
            }
        }
        self.match_file
            .rename_triggers(renamed.iter().map(|(old, new)| (old.as_str(), new.as_str())));
        self.settings
            .rename_triggers(renamed.iter().map(|(old, new)| (old.as_str(), new.as_str())));
        self.selection_rename_all(renamed.iter().map(|(old, new)| (old.as_str(), new.as_str())));
        let persisted = self.save_settings();
        self.touch_list();
        // From here on the expansions carry the new prefix.
        let prefix_before = self.prefix_before.take();
        self.prefix_kept = None;

        if !persisted || !self.save_and_announce(fill_count(t.prefix_applied, renamed.len(), &[])) {
            // Still the old prefix on disk, so still the old one here, and the offer still to be made.
            self.put_back(before);
            self.selection_rename_all(renamed.iter().map(|(old, new)| (new.as_str(), old.as_str())));
            self.prefix_before = prefix_before;
        }
    }

    /// The prefix question answered «Solo las nuevas»: the new prefix stays, and no trigger changes.
    pub fn decline_prefix_rename(&mut self) {
        self.prefix_rename = None;
        self.prefix_kept = None;
    }

    /// The prefix question answered «Cancelar», or put away with Esc or a click beside it: the new
    /// prefix was only being looked at, so the one in use until then comes back, and nothing is
    /// renamed.
    pub fn cancel_prefix_change(&mut self) {
        self.prefix_rename = None;
        if let Some(kept) = self.prefix_kept.take() {
            if self.prefix_before.as_ref() == Some(&kept) {
                self.prefix_before = None;
            }
            self.settings.prefix = kept;
            self.save_settings();
        }
    }

    pub fn apply_folder_prefix(&mut self, folder: &str, prefix: &str) -> bool {
        if let Some(error) = self.load_error.clone() { self.set_error_banner(error); return false; }
        let changes = match folders::plan(&self.match_file.entries, &self.settings, folder, prefix) {
            Ok(changes) => changes,
            Err(error) => { self.set_error_banner(words::prefix_error(self, &error)); return false; }
        };
        if changes.is_empty() { self.set_info_banner(self.t().prefix_already_applied); return false; }
        let before = self.snapshot();
        let mut candidate = self.match_file.clone();
        let mut settings = self.settings.clone();
        for change in &changes {
            if let MatchEntry::Simple(m) = &mut candidate.entries[change.index] { m.trigger = change.new.clone(); }
        }
        candidate.rename_triggers(changes.iter().map(|c| (c.old.as_str(), c.new.as_str())));
        settings.rename_triggers(changes.iter().map(|c| (c.old.as_str(), c.new.as_str())));
        let warnings = match yaml_io::save(&self.match_file_path, &candidate, &self.backups_dir) {
            Ok(warnings) => warnings,
            Err(error) => { self.set_error_banner(error.friendly_message(self.t())); return false; }
        };
        // If the folder map cannot be persisted, restore the original YAML before accepting the
        // operation. No changed trigger should be left detached from its folder after a restart.
        if let Err(error) = self.settings_store.save(&settings) {
            let t = self.t();
            let mut said = fill(t.settings_save_error, &[("err", &explain_io(t, &error))]);
            if let Err(e) = yaml_io::save(&self.match_file_path, &self.match_file, &self.backups_dir) {
                self.match_file = candidate;
                self.settings = settings;
                self.touch_list();
                said = format!("{said}\n{}", e.friendly_message(t));
            }
            self.set_error_banner(said);
            return false;
        }
        self.match_file = candidate;
        self.settings = settings;
        self.clear_selection();
        self.touch_list();
        let t = self.t();
        let message = fill_count(t.prefix_applied, changes.len(), &[]);
        self.announce(message, warnings.message(t));
        self.record(before, true);
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::app::state::sample;
    use crate::app::state::SettingsStore;
    use crate::settings::Settings;

    fn on_disk(state: &crate::app::state::AppState) -> Settings {
        SettingsStore::new(state.match_file_path.parent().unwrap()).load().0
    }

    #[test]
    fn a_prefix_change_that_chains_keeps_every_folder_star_and_tick() {
        // `;a` becomes `;;a` while `;;a` becomes `;;;a`.
        let mut state = sample("prefix-chain", &[";a", ";;a", ";b"]);
        state.settings.set_folder(";a", Some("Uno".into()));
        state.settings.set_folder(";;a", Some("Dos".into()));
        state.settings.set_favorite(";a", true);
        state.toggle_selected(";a");
        state.set_prefix(";;".into());
        state.offer_prefix_rename();
        assert_eq!(state.prefix_rename.as_ref().map(Vec::len), Some(3));
        state.accept_prefix_rename();

        let triggers: Vec<_> = state.match_file.entries.iter().map(|e| e.trigger_label()).collect();
        assert_eq!(triggers, [";;a", ";;;a", ";;b"]);
        for settings in [&state.settings, &on_disk(&state)] {
            assert_eq!(settings.folder_of(";;a"), Some("Uno"));
            assert_eq!(settings.folder_of(";;;a"), Some("Dos"));
            assert_eq!(settings.favorites.iter().collect::<Vec<_>>(), [";;a"]);
        }
        assert_eq!(state.selected.iter().collect::<Vec<_>>(), [";;a"]);
    }

    #[test]
    fn a_chained_prefix_change_that_cannot_be_written_leaves_the_ticks_alone() {
        let mut state = sample("prefix-chain-back", &[";a", ";;a"]);
        state.toggle_selected(";a");
        state.set_prefix(";;".into());
        state.offer_prefix_rename();
        std::fs::create_dir_all(&state.match_file_path).unwrap();
        state.accept_prefix_rename();
        assert_eq!(state.match_file.entries[0].trigger_str(), ";a");
        assert_eq!(state.selected.iter().collect::<Vec<_>>(), [";a"]);
        assert_eq!(state.selection_anchor.as_deref(), Some(";a"));
    }

    #[test]
    fn cancelling_goes_back_to_the_prefix_that_was_kept_and_not_to_an_older_one() {
        let mut state = sample("prefix-cancel", &[";a"]);
        state.set_prefix(":".into());
        state.offer_prefix_rename();
        state.decline_prefix_rename();
        assert_eq!(state.settings.prefix, ":");

        // Typed a key at a time, as Ajustes does.
        state.set_prefix("/".into());
        state.set_prefix("//".into());
        state.offer_prefix_rename();
        assert_eq!(state.prefix_rename, Some(vec![(";a".into(), "//a".into())]));
        state.cancel_prefix_change();
        assert_eq!(state.settings.prefix, ":");
        assert_eq!(on_disk(&state).prefix, ":");
        assert_eq!(state.match_file.entries[0].trigger_str(), ";a");
    }
}
