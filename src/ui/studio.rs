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

//! What more than one screen shares and is not a control: making a new expansion, the folder the
//! list is showing, and the wordings of [`crate::app::words`].
//!
//! **Not here:** anything that writes to disk, and anything that belongs to one screen alone.

use crate::app::{AppState, View};
use crate::ui::edit_form::EditState;
pub use crate::app::words::{count_label, in_lang, plural, prefix_error, text};

pub fn create_expansion(ctx: &egui::Context, state: &mut AppState) {
    let folder = filter(ctx).filter(|f| !f.is_empty());
    let list = state.list();
    let prefix = folder.as_ref().and_then(|f| list.folders.get(f))
        .filter(|info| info.prefixes.len() == 1).and_then(|info| info.prefixes.first())
        .unwrap_or(&state.settings.prefix);
    let mut edit = EditState::new_for_create(prefix);
    // Opened from a folder, it is that folder's; from all of them, the trigger picks one.
    edit.guessing = folder.is_none();
    edit.folder = folder;
    state.view = View::Edit(edit);
}

/// Ctrl+V on the list: a new expansion that already says what was copied, with a word guessed
/// from it to type it. The word arrives selected, so typing replaces the guess.
pub fn create_from_paste(ctx: &egui::Context, state: &mut AppState, text: &str) {
    create_expansion(ctx, state);
    let taken: Vec<String> = state.list().rows.iter().map(|row| row.trigger.clone()).collect();
    if let View::Edit(edit) = &mut state.view {
        edit.replace = text.trim_end().to_owned();
        edit.word = crate::ui::edit_form::suggest_word(text, &edit.prefix, &taken);
    }
}

pub fn filter(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(egui::Id::new("studio-folder")))
}

/// Whether the list shows only the favourites. On top of the folder, not instead of it: the star
/// beside the folder picker narrows whatever the picker is showing.
pub fn favorites_only(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new("studio-favorites")))
        .unwrap_or(false)
}

pub(super) fn set_favorites_only(ctx: &egui::Context, state: &mut AppState, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("studio-favorites"), on));
    // A selection made under one filter cannot be seen under the next.
    state.clear_selection();
    ctx.request_repaint();
}

pub(super) fn set_filter(ctx: &egui::Context, state: &mut AppState, folder: Option<&str>) {
    ctx.data_mut(|d| {
        let key = egui::Id::new("studio-folder");
        if let Some(folder) = folder {
            d.insert_temp(key, folder.to_owned());
        } else {
            d.remove::<String>(key);
        }
    });
    state.clear_selection();
    state.cancel_rename_folder();
    state.search.clear();
    state.view = View::List;
    ctx.request_repaint();
}
