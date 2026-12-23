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

//! The star, the folder and the name, waiting at the foot of the form opposite Guardar.

use super::*;

/// The widest a folder's name gets at the foot before it is cut with «…».
const EXTRA_MAX_WIDTH: f32 = 180.0;
/// How wide the name's box is at the foot, when there is room.
const NAME_WIDTH: f32 = 220.0;
/// How wide the folder flyout opens.
const EXTRA_MENU_WIDTH: f32 = 260.0;
/// How tall the folders in the folder flyout grow before they scroll.
const EXTRA_FOLDERS_MAX_HEIGHT: f32 = 240.0;

/// The box for a new folder's name, so «Nueva carpeta» can put the cursor in it.
fn new_folder_field_id() -> egui::Id {
    egui::Id::new("edit-new-folder-name")
}

/// The star, the folder and the name: the three things an expansion may have that change nothing
/// about what it does. They wait at the foot, opposite Guardar, as quietly as they can: the star
/// and the folder are one icon each until they hold something, and the name is a word that becomes
/// a box when typed in. Making an expansion asks for two answers, and what each extra is for is
/// said on hover. `room` is all the folder and the name may take, so the row never runs into
/// Guardar.
pub(super) fn extras(ui: &mut egui::Ui, state: &AppState, edit: &mut EditState, room: f32) {
    let star_tip = studio::text(
        state,
        "Favorita: sale primero en la lista y en el buscador",
        "Favorite: comes first in the list and in search",
        "Paborito: nauuna sa listahan at sa paghahanap",
        "पसंदीदा: सूची और खोज में सबसे पहले आता है",
    );
    if controls::star_button(ui, edit.favorite, star_tip).clicked() {
        edit.favorite = !edit.favorite;
    }

    let folder_tip = studio::text(
        state,
        "Carpeta: para encontrarla aquí. La expansión funciona igual en cualquier carpeta",
        "Folder: for finding it here. The expansion works the same in any folder",
        "Folder: para mahanap ito rito. Pareho ang gana ng expansion sa kahit anong folder",
        "फ़ोल्डर: इसे यहाँ खोजने के लिए। विस्तार किसी भी फ़ोल्डर में एक जैसा काम करता है",
    );
    let start = ui.cursor().left();
    let shown = edit.folder.clone().unwrap_or_default();
    let button = controls::tool_button(ui, Glyph::Folder, &shown, edit.folder.is_some(), EXTRA_MAX_WIDTH.min(room * 0.5), folder_tip);
    folder_menu(ui, state, edit, &button);

    // Typed where it stands: a name is a few words, not a reason to open anything. Its hint is the
    // one word that says what it is, so it needs no icon.
    let name_tip = studio::text(
        state,
        "Nombre (opcional): para reconocerla en la lista y encontrarla en el buscador",
        "Name (optional): to recognise it in the list and find it in search",
        "Pangalan (opsyonal): para makilala ito sa listahan at mahanap sa paghahanap",
        "नाम (वैकल्पिक): ताकि सूची में इसे पहचान सकें और खोज में ढूँढ सकें",
    );
    let word = studio::text(state, "Nombre", "Name", "Pangalan", "नाम");
    let left = room - (ui.cursor().left() - start) - controls::GAP_ROW;
    let field = controls::quiet_field(ui, egui::Id::new("edit-name"), &mut edit.name, word, NAME_WIDTH.min(left))
        .on_hover_text(name_tip);
    controls::say_as(&field, word);
}

/// The folder flyout: no folder, every folder, and a new one named in place. A folder named here
/// exists only in this draft until Guardar, like any other change on the form.
fn folder_menu(ui: &egui::Ui, state: &AppState, edit: &mut EditState, button: &egui::Response) {
    let t = state.t();
    let ctx = ui.ctx();
    // Closed with a name half typed, the flyout opens next time on the list again.
    if edit.choosing_new_folder && !egui::Popup::is_id_open(ctx, egui::Popup::default_response_id(button)) && !button.clicked() {
        edit.choosing_new_folder = false;
        edit.new_folder_input.clear();
    }
    let mut folder_names = state.settings.all_folder_names();
    // A folder named in this draft is not in the settings yet, but it is the one chosen, so the
    // list has to be able to show it as chosen.
    if let Some(pending) = edit.folder.as_ref().filter(|f| !folder_names.contains(f)) {
        folder_names.push(pending.clone());
        folder_names.sort_by_key(|f| f.to_lowercase());
    }
    let new_folder = t.new_folder;
    let by_keyboard = button.clicked() && button.has_focus();
    egui::Popup::menu(button)
        // Choosing a folder closes it (see [`controls::menu_check_item`]); typing a new one must not.
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::TOP_START)
        .gap(controls::GAP_TIGHT)
        .width(EXTRA_MENU_WIDTH)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let first = ui.next_auto_id();
            if controls::menu_check_item(ui, t.no_folder, None, edit.folder.is_none()).clicked() {
                edit.folder = None;
                edit.guessing = false;
            }
            if by_keyboard {
                ui.memory_mut(|m| m.request_focus(first));
            }
            egui::ScrollArea::vertical()
                .id_salt("editor-folder-menu")
                .max_height(EXTRA_FOLDERS_MAX_HEIGHT)
                .show(ui, |ui| {
                    for name in &folder_names {
                        let chosen = edit.folder.as_deref() == Some(name.as_str());
                        if controls::menu_check_item(ui, &crate::app::truncate(name, 32), None, chosen).clicked() {
                            edit.folder = Some(name.clone());
                            edit.guessing = false;
                        }
                    }
                });
            controls::menu_separator(ui);
            if edit.choosing_new_folder {
                // The line becomes the box for the name, where it was.
                let field = menu_field(
                    ui,
                    controls::text_field(&mut edit.new_folder_input)
                        .id(new_folder_field_id())
                        .hint_text(t.new_folder),
                );
                let name = edit.new_folder_input.trim().to_string();
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.is_empty() {
                    // An existing name typed again is that folder, chosen.
                    let existing = folder_names.iter().find(|f| f.to_lowercase() == name.to_lowercase());
                    edit.folder = Some(existing.cloned().unwrap_or(name));
                    edit.guessing = false;
                    edit.choosing_new_folder = false;
                    edit.new_folder_input.clear();
                    ui.close();
                }
            } else if controls::menu_item_staying(ui, Some(Glyph::Add), new_folder).clicked() {
                edit.choosing_new_folder = true;
                edit.new_folder_input.clear();
                ui.data_mut(|d| d.insert_temp(focus_due_key(), true));
            }
        });
}

/// Set when a flyout's box should take the cursor, and cleared once it has it. Asked for on the
/// frame of the click, the focus is lost again to that same click, so the box keeps asking until
/// it holds it.
fn focus_due_key() -> egui::Id {
    egui::Id::new("editor-flyout-focus-due")
}

/// A box inside a flyout, drawn as boxes are everywhere else — a menu takes the borders off the
/// widgets in it — and as wide as the flyout.
fn menu_field(ui: &mut egui::Ui, field: egui::TextEdit<'_>) -> egui::Response {
    let response = ui
        .scope(|ui| {
            ui.style_mut().visuals.widgets = ui.ctx().global_style().visuals.widgets.clone();
            ui.add(field.desired_width(ui.available_width()))
        })
        .inner;
    if ui.data(|d| d.get_temp::<bool>(focus_due_key())).unwrap_or(false) {
        if response.has_focus() {
            ui.data_mut(|d| d.remove::<bool>(focus_due_key()));
        } else {
            ui.memory_mut(|m| m.request_focus(response.id));
        }
    }
    response
}
