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

//! What the list shows and what is chosen in it: the folder, the kind, the star and the search, the rows ticked
//! and the ones held by the pointer. Nothing here reaches the disk but what is dropped on a folder.

use std::collections::BTreeSet;

use super::{AppState, Kind, ListCache, View};
use crate::app::words;

impl AppState {
    /// Follows a renamed expansion through the selection.
    ///
    /// `selected` and `selection_anchor` hold trigger strings, and a trigger is not an identity —
    /// it is the one thing about an expansion the user is most likely to change. Renaming without
    /// this leaves the old name behind: the bar counts a row that is no longer there, and the next
    /// drag carries the dead name into [`AppState::assign_folder_to_triggers`].
    pub(super) fn selection_rename(&mut self, old: &str, new: &str) {
        self.selection_rename_all([(old, new)]);
    }

    /// The same for many renames made at once, which may chain: see
    /// [`crate::settings::Settings::rename_triggers`].
    pub(super) fn selection_rename_all<'a>(&mut self, renames: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let mut anchor = None;
        let mut ticked = Vec::new();
        for (old, new) in renames {
            if self.selected.remove(old) {
                ticked.push(new.to_string());
            }
            if self.selection_anchor.as_deref() == Some(old) {
                anchor = Some(new.to_string());
            }
        }
        self.selected.extend(ticked);
        if anchor.is_some() {
            self.selection_anchor = anchor;
        }
    }

    /// Drops a deleted expansion from the selection. The anchor goes with it: a Shift-click
    /// extending from a row that no longer exists finds nothing to measure from and silently
    /// degrades into a plain click, which is a worse answer than starting a fresh range.
    pub(super) fn selection_forget(&mut self, trigger: &str) {
        self.selected.remove(trigger);
        if self.selection_anchor.as_deref() == Some(trigger) {
            self.selection_anchor = None;
        }
    }

    pub fn toggle_selected(&mut self, trigger: &str) {
        if !self.selected.remove(trigger) {
            self.selected.insert(trigger.to_string());
        }
        self.selection_anchor = Some(trigger.to_string());
    }

    /// A click that ticks a row, by the conventions of a Windows file list: Ctrl adds or removes one,
    /// and Shift extends from the last one clicked to this. Either starts choosing several, and while
    /// that goes on a plain click is a Ctrl-click.
    ///
    /// `visible_order` is the list exactly as drawn, so a Shift range covers what the user actually
    /// sees between the two rows rather than some hidden underlying order.
    pub fn click_select(
        &mut self,
        trigger: &str,
        ctrl: bool,
        shift: bool,
        visible_order: &[String],
    ) {
        let ctrl = ctrl || self.picking;
        self.picking = true;
        if shift
            && let Some(anchor) = self.selection_anchor.clone()
        {
            let from = visible_order.iter().position(|t| t == &anchor);
            let to = visible_order.iter().position(|t| t == trigger);
            if let (Some(a), Some(b)) = (from, to) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                if !ctrl {
                    self.selected.clear();
                }
                for t in &visible_order[lo..=hi] {
                    self.selected.insert(t.clone());
                }
                // The anchor deliberately stays put, so dragging the shift-click around keeps
                // growing and shrinking the same range.
                return;
            }
        }

        if ctrl {
            self.toggle_selected(trigger);
            return;
        }

        // Shift with nothing to start from: this row alone, or none if it already was.
        let only_this = self.selected.len() == 1 && self.selected.contains(trigger);
        self.clear_selection();
        if !only_this {
            self.toggle_selected(trigger);
        }
    }

    /// Shows a folder in the list, from its top and with nothing ticked: a selection made under one
    /// filter cannot be seen under the next.
    pub fn show_folder(&mut self, folder: Option<String>) {
        self.folder = folder;
        self.drop_selection();
        self.picking = false;
        self.search.clear();
        self.view = View::List;
    }

    /// Looks for `text` in the folder being shown.
    pub fn search_for(&mut self, text: &str) {
        if self.search != text {
            self.search = text.to_owned();
            self.drop_selection();
        }
    }

    /// What was ticked goes out of sight, and choosing ends with it: it is said, since nobody asked.
    fn drop_selection(&mut self) {
        if !self.selected.is_empty() {
            self.stop_picking();
            self.set_info_banner(words::text(
                self,
                "Se quitó la selección al cambiar de carpeta o de búsqueda.",
                "The selection was cleared when the folder or search changed.",
                "Inalis ang pinili nang magbago ang folder o paghahanap.",
                "फ़ोल्डर या खोज बदलने पर चयन हटा दिया गया।",
            ));
        }
    }

    pub fn show_favorites(&mut self, only: bool) {
        self.favorites_only = only;
        self.clear_selection();
    }

    /// Shows those of one kind, or of any.
    pub fn show_kind(&mut self, kind: Option<Kind>) {
        self.kind = kind;
        self.clear_selection();
    }

    /// Every expansion again: no folder, no kind, no star, nothing looked for.
    pub fn show_everything(&mut self) {
        (self.kind, self.favorites_only) = (None, false);
        self.show_folder(None);
    }

    /// Every row gets its box. Deleting, moving or taking back what is ticked does not end it.
    pub fn start_picking(&mut self) {
        self.picking = true;
    }

    pub fn stop_picking(&mut self) {
        self.picking = false;
        self.clear_selection();
    }

    /// Picks an expansion up from the list, with everything ticked if it is.
    pub fn grab(&mut self, trigger: &str) {
        self.by_folders = false;
        self.dragging = Some(if self.selected.contains(trigger) {
            self.triggers_where(|state, trigger| state.selected.contains(trigger))
        } else {
            vec![trigger.to_owned()]
        });
    }

    /// Lets go of what is held on a folder, or on «Sin carpeta».
    pub fn drop_in(&mut self, folder: Option<String>) {
        if let Some(triggers) = self.dragging.take() {
            self.assign_folder_to_triggers(&triggers, folder);
        }
    }

    /// Lets go of it anywhere else: everything stays where it was.
    pub fn let_go(&mut self) {
        self.dragging = None;
    }

    /// Asks which folder `triggers` go to. [`AppState::assign_folder_to_triggers`] answers.
    pub fn start_moving(&mut self, triggers: Vec<String>) {
        self.moving = Some(triggers);
    }

    pub fn cancel_moving(&mut self) {
        self.moving = None;
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.selection_anchor = None;
    }

    /// What a box dragged across the list picked, so far. Choosing several starts when it is let go
    /// ([`AppState::start_picking`]): the rows do not move under it. The anchor goes: a Shift-click
    /// after it starts a fresh range, there being no one row the box was started from.
    pub fn set_selection(&mut self, selected: BTreeSet<String>) {
        self.selected = selected;
        self.selection_anchor = None;
    }

    /// «Seleccionar todas»: every expansion in `shown`, which is what the folder, the star and the
    /// search leave, and nothing else. What is hidden cannot be acted on from there.
    pub fn select_all(&mut self, list: &ListCache, shown: &[usize]) {
        let triggers = list.triggers(shown);
        self.selection_anchor = triggers.first().cloned();
        self.selected.extend(triggers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::sample;

    #[test]
    fn everything_is_what_the_filter_shows_and_a_range_follows_its_order() {
        let mut state = sample("select", &[";a", ";b", ";c", ";d"]);
        let list = state.list();
        state.select_all(&list, &[1, 2]);
        assert_eq!(state.selected.iter().collect::<Vec<_>>(), [";b", ";c"]);
        assert_eq!(state.selection_anchor.as_deref(), Some(";b"));
        // Drawn in another order, the range is what lies between the two rows as they are seen.
        let seen = [";d", ";b", ";a", ";c"].map(str::to_owned);
        state.click_select(";a", false, true, &seen);
        assert_eq!(state.selected.iter().collect::<Vec<_>>(), [";a", ";b"]);
    }

    #[test]
    fn what_is_dropped_on_a_folder_goes_there_and_the_folder_is_the_first_offered() {
        let mut state = sample("carry", &[";a", ";b", ";c"]);
        let folder = |state: &AppState, trigger| state.settings.folder_of(trigger).map(str::to_owned);
        state.toggle_selected(";a");
        state.toggle_selected(";c");
        state.grab(";b");
        assert_eq!(state.dragging.as_deref(), Some(&[";b".to_owned()][..]), "it is not one of the ticked");
        state.let_go();
        state.grab(";c");
        state.drop_in(Some("Casa".into()));
        assert_eq!([";a", ";b", ";c"].map(|t| folder(&state, t)), [Some("Casa".into()), None, Some("Casa".into())]);
        state.start_moving(vec![";b".into()]);
        assert!(state.covered());
        state.assign_folder_to_triggers(&[";b".into()], Some("Banco".into()));
        assert!(!state.covered());
        assert_eq!(state.recent_folders, ["Banco", "Casa"]);
        state.folder = Some("Banco".into());
        state.undo(true);
        assert_eq!(state.folder, None, "a folder taken back is not one to be left in");
    }

    #[test]
    fn what_is_ticked_goes_with_the_folder_and_the_search_and_says_so() {
        let mut state = sample("picking", &[";a", ";b"]);
        let seen = [";a", ";b"].map(str::to_owned);
        state.click_select(";a", true, false, &seen);
        assert!(state.picking && state.selected.contains(";a"));
        // Once choosing, a plain click ticks too.
        state.click_select(";b", false, false, &seen);
        assert_eq!(state.selected.len(), 2);
        state.show_favorites(true);
        assert!(state.picking && state.selected.is_empty() && state.banner.is_none());
        state.toggle_selected(";a");
        state.show_kind(Some(Kind::Plain));
        assert!(state.picking && state.selected.is_empty() && state.banner.is_none());
        state.search_for("text");
        assert!(state.picking && state.banner.is_none(), "nothing was lost");
        state.toggle_selected(";a");
        state.search_for("tex");
        assert!(!state.picking && state.selected.is_empty() && state.banner.is_some());
        state.start_picking();
        state.show_folder(Some("Casa".into()));
        assert!(!state.picking && state.kind.is_some() && state.favorites_only, "one narrows what the others show");
        state.show_everything();
        assert_eq!((&state.folder, state.kind, state.favorites_only, state.search.as_str()), (&None, None, false, ""));
    }
}
