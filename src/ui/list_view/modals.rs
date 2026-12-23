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

//! The dialogs the list opens: moving to a folder, a new folder, renaming, and the question a new
//! prefix asks. A deletion passes through here too, on its way to being seen off.

use super::*;

// ---------------------------------------------------------------------------------------------
// Modals
// ---------------------------------------------------------------------------------------------

/// "Where should these go?" — asked for one expansion from its open row, or for a whole selection
/// from the bulk bar. The same question either way, so the same dialog.
///
/// It opens with the keyboard in a field: typing narrows the folders, and a name no folder has
/// becomes «Crear «…»» at the foot, so a new folder is made and filled in the same gesture. Enter
/// takes the lit line, the arrows move it, one click takes any. Nothing else to press: Esc or a
/// click outside leaves.
pub fn show_move_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some(targets) = ctx.data(|d| d.get_temp::<Vec<String>>(move_targets_key())) else {
        return;
    };
    if targets.is_empty() {
        ctx.data_mut(|d| d.remove::<Vec<String>>(move_targets_key()));
        return;
    }

    /// What one line of the list does when taken.
    #[derive(Clone)]
    enum Pick {
        Folder(String),
        Loose,
        Create(String),
    }

    let t = state.t();
    let field_id = egui::Id::new("library-move-field");
    let query_key = egui::Id::new("library-move-query");
    let lit_key = egui::Id::new("library-move-lit");
    let mut query = ctx.data(|d| d.get_temp::<String>(query_key)).unwrap_or_default();
    let mut lit = ctx.data(|d| d.get_temp::<usize>(lit_key)).unwrap_or(0);

    let list = state.list();

    // Where they all are already, when they agree: that line is shown but cannot be taken.
    let here = {
        let mut places = targets.iter().map(|tr| state.settings.folder_of(tr));
        let first = places.next().flatten();
        places.all(|p| p == first).then_some(first)
    };
    let foldered = targets.iter().any(|tr| state.settings.folder_of(tr).is_some());

    // The folders used lately first, as the drop island offers them, then the rest A→Z.
    let recent = ctx.data(|d| d.get_temp::<Vec<String>>(recent_folders_key())).unwrap_or_default();
    let all = state.settings.all_folder_names();
    let mut ordered: Vec<&String> = recent.iter().filter(|r| all.contains(r)).collect();
    ordered.extend(all.iter().filter(|f| !recent.contains(f)));

    let wanted = query.trim().to_lowercase();
    let mut lines: Vec<(Pick, String, Option<String>, bool)> = ordered
        .into_iter()
        .filter(|f| wanted.is_empty() || f.to_lowercase().contains(&wanted))
        .map(|f| {
            let current = here == Some(Some(f.as_str()));
            let count = list.grouped.iter().find(|(name, _)| name == f).map_or(0, |(_, i)| i.len());
            let tail = if current {
                studio::text(state, "Aquí está", "It's here", "Nandito na", "यहीं है").to_owned()
            } else {
                count.to_string()
            };
            (Pick::Folder(f.clone()), truncate(f, 32), Some(tail), !current)
        })
        .collect();
    if foldered && (wanted.is_empty() || t.no_folder.to_lowercase().contains(&wanted)) {
        lines.push((Pick::Loose, t.no_folder.to_owned(), None, here != Some(None)));
    }
    let exact = all.iter().any(|f| f.trim().to_lowercase() == wanted);
    if !wanted.is_empty() && !exact {
        let name = query.trim().to_owned();
        let label = crate::i18n::fill(
            studio::text(state, "Crear «{name}»", "Create “{name}”", "Gumawa ng “{name}”", "“{name}” बनाएँ"),
            &[("name", &truncate(&name, 32))],
        );
        lines.push((Pick::Create(name), label, None, true));
    }
    let takeable: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].3).collect();
    // The list keeps the height it opened with while the name is typed: the dialog stays where it
    // is instead of shrinking under the field and jumping to the middle again with every letter.
    let rows_at_open = all.len() + usize::from(foldered);

    let mut chosen: Option<Pick> = None;
    let mut close = false;
    let modal = controls::dialog(ctx, "library-move").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 400.0));
        ui.label(controls::h3(studio::text(
            state,
            "Mover a una carpeta",
            "Move to a folder",
            "Ilipat sa isang folder",
            "किसी फ़ोल्डर में ले जाएँ",
        )));
        // Which expansion, or how many: the menu it came from is gone by now.
        ui.add_space(controls::GAP);
        let n = targets.len();
        if n == 1 {
            ui.label(controls::code(truncate(&targets[0], 48), ui.visuals()));
        } else {
            ui.label(controls::muted(studio::count_label(state, n), is_light));
        }
        ui.add_space(controls::GAP_STACK);

        let before = query.clone();
        let hint = studio::text(
            state,
            "Busca o crea una carpeta",
            "Find or make a folder",
            "Maghanap o gumawa ng folder",
            "फ़ोल्डर खोजें या बनाएँ",
        );
        let field = controls::search_field(ui, field_id, &mut query, hint, ui.available_width());
        if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        if query != before {
            lit = 0;
        }
        let (down, up, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if !takeable.is_empty() {
            lit = lit.min(takeable.len() - 1);
            if down {
                lit = (lit + 1) % takeable.len();
            }
            if up {
                lit = (lit + takeable.len() - 1) % takeable.len();
            }
            if enter && (field.has_focus() || field.lost_focus()) {
                chosen = Some(lines[takeable[lit]].0.clone());
            }
        }

        ui.add_space(controls::GAP);
        let tall = (rows_at_open.max(1) as f32 * controls::MENU_ROW).min(260.0);
        egui::ScrollArea::vertical()
            .id_salt("library-move-list")
            .max_height(tall)
            .min_scrolled_height(tall)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (pick, label, tail, takes)) in lines.iter().enumerate() {
                    let glyph = match pick {
                        Pick::Folder(_) => Some(Glyph::Folder),
                        Pick::Loose => None,
                        Pick::Create(_) => Some(Glyph::Add),
                    };
                    let picked = takeable.get(lit) == Some(&i);
                    let line = controls::pick_line(ui, glyph, label, tail.as_deref(), *takes, picked);
                    if picked && (down || up) {
                        line.scroll_to_me(None);
                    }
                    if *takes && line.hovered() {
                        // The pointer and the arrows move one highlight: where the pointer last was
                        // is where Enter goes.
                        if let Some(at) = takeable.iter().position(|&k| k == i) {
                            lit = at;
                        }
                    }
                    if line.clicked() {
                        chosen = Some(pick.clone());
                    }
                }
            });
    });

    if modal.should_close() {
        close = true;
    }
    if let Some(pick) = chosen {
        // Filing them under a new name is what makes the folder, so one Deshacer takes back both
        // the move and the folder.
        let folder = match pick {
            Pick::Folder(name) | Pick::Create(name) => Some(name),
            Pick::Loose => None,
        };
        state.assign_folder_to_triggers(&targets, folder);
        close = true;
    }
    if close {
        ctx.data_mut(|d| {
            d.remove::<Vec<String>>(move_targets_key());
            d.remove::<String>(query_key);
            d.remove::<usize>(lit_key);
        });
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(query_key, query);
            d.insert_temp(lit_key, lit);
        });
    }
}

/// Making a folder that holds nothing yet. It exists the moment it is named — see
/// [`crate::settings::Settings::create_folder`] — so the chip appears straight away and the user can
/// drop things into it.
pub fn show_create_folder_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut name) = ctx.data(|d| d.get_temp::<String>(create_folder_key())) else {
        return;
    };
    let t = state.t();
    let mut close = false;
    let mut create = false;

    // The button says what it does: nothing is being saved, a folder is being made.
    let create_label = studio::text(state, "Crear", "Create", "Gumawa", "बनाएँ");
    let modal = controls::dialog(ctx, "library-create-folder").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 380.0));
        ui.label(controls::h3(studio::text(
            state,
            "Nueva carpeta",
            "New folder",
            "Bagong folder",
            "नया फ़ोल्डर",
        )));
        ui.add_space(controls::GAP);
        ui.label(controls::muted(
            studio::text(
                state,
                "Las carpetas solo ordenan tu lista. No cambian los activadores ni el texto.",
                "Folders only tidy your list. They change neither the triggers nor the text.",
                "Inaayos lang ng folder ang listahan mo. Walang binabago sa trigger o teksto.",
                "फ़ोल्डर केवल सूची व्यवस्थित करते हैं। ट्रिगर या टेक्स्ट नहीं बदलते।",
            ),
            is_light,
        ));
        ui.add_space(controls::GAP_STACK);

        let field = ui.add(
            controls::text_field(&mut name)
                .id(egui::Id::new("library-create-folder-field"))
                .desired_width(ui.available_width())
                .hint_text(t.new_folder),
        );
        if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        ui.add_space(controls::GAP_STACK);
        controls::dialog_buttons(ui, |ui| {
            if controls::button(ui, t.cancel, Tone::Normal, true).clicked() {
                close = true;
            }
            let ready = !name.trim().is_empty();
            if controls::button(ui, create_label, Tone::Primary, ready).clicked() || (enter && ready) {
                create = true;
            }
        });
    });

    if modal.should_close() {
        close = true;
    }
    if create {
        let trimmed = name.trim().to_owned();
        if state.create_folder(&trimmed) {
            studio::set_filter(ctx, state, Some(&trimmed));
            close = true;
        }
    }
    if close {
        ctx.data_mut(|d| d.remove::<String>(create_folder_key()));
    } else {
        ctx.data_mut(|d| d.insert_temp(create_folder_key(), name));
    }
}

/// A new trigger for one expansion, from its right-click menu: the trigger as it is, its word
/// chosen so typing replaces it and the prefix stays.
pub fn show_rename_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some((old, mut draft)) = ctx.data(|d| d.get_temp::<(String, String)>(rename_key())) else {
        return;
    };
    let t = state.t();
    let mut close = false;
    let mut rename = false;

    let new = draft.trim();
    let taken = new != old && state.match_file.entries.iter().any(|e| e.trigger_str() == new);
    let ready = !new.is_empty() && new != old && !taken;
    let change_label = studio::text(state, "Cambiar", "Change", "Palitan", "बदलें");
    let modal = controls::dialog(ctx, "library-rename").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 380.0));
        ui.label(controls::h3(studio::text(
            state,
            "Cambiar activador",
            "Change trigger",
            "Palitan ang trigger",
            "ट्रिगर बदलें",
        )));
        ui.add_space(controls::GAP_STACK);

        let id = egui::Id::new("library-rename-field");
        let first = !ctx.memory(|m| m.has_focus(id)) && egui::TextEdit::load_state(ctx, id).is_none();
        let field = ui.add(
            controls::text_field(&mut draft)
                .id(id)
                .font(egui::TextStyle::Monospace)
                .desired_width(ui.available_width()),
        );
        if first {
            field.request_focus();
            if let Some(mut edit) = egui::TextEdit::load_state(ctx, id) {
                let (prefix, _) = crate::ui::edit_form::split_trigger(&old);
                let start = prefix.chars().count();
                let end = old.chars().count();
                edit.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(start),
                    egui::text::CCursor::new(end),
                )));
                edit.store(ctx, id);
            }
        } else if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if taken {
            ui.add_space(controls::GAP_TIGHT);
            ui.add(egui::Label::new(controls::small_muted(
                fill(t.trigger_duplicate, &[("name", draft.trim())]),
                is_light,
            )).wrap());
        }

        ui.add_space(controls::GAP_STACK);
        controls::dialog_buttons(ui, |ui| {
            if controls::button(ui, t.cancel, Tone::Normal, true).clicked() {
                close = true;
            }
            if controls::button(ui, change_label, Tone::Primary, ready).clicked() || (enter && ready) {
                rename = true;
            }
        });
    });

    if modal.should_close() {
        close = true;
    }
    if rename {
        let new = draft.trim().to_owned();
        if state.rename_expansion(&old, &new) {
            if open_row(ctx).as_deref() == Some(old.as_str()) {
                set_open_row(ctx, Some(&new));
            }
            close = true;
        }
    }
    if close {
        ctx.data_mut(|d| d.remove::<(String, String)>(rename_key()));
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(egui::Id::new("library-rename-field")));
    } else {
        ctx.data_mut(|d| d.insert_temp(rename_key(), (old, draft)));
    }
}

// ---------------------------------------------------------------------------------------------
// The confirmation
// ---------------------------------------------------------------------------------------------

/// Fixed width of the confirmation modal, in points. Fixed rather than fitted, so that the same
/// question is always the same shape whether it is about one expansion or forty.
const MODAL_WIDTH: f32 = 460.0;

/// Horizontal padding inside the block that holds the renames.
const ITEM_BLOCK_PAD: i8 = 10;
/// How many renames the modal shows before it offers "ver más".
const ITEMS_SHOWN: usize = 5;
/// The tallest the list of renames may get. Past this it scrolls in place, so a prefix applied
/// to forty triggers still asks its question in a dialog rather than in a window
/// taller than the screen. Eight rows: it has to be comfortably more than [`ITEMS_SHOWN`], or
/// pressing "ver más" removes the button and shows nothing new, which is what 190.0 did when it
/// turned out to be exactly five rows tall.
const ITEM_LIST_MAX_HEIGHT: f32 = 300.0;

/// One rename in the prefix question: the trigger as it is now, quiet, and the one it becomes in
/// the accent, because that is the one the user will be typing from now on.
fn rename_line(
    ui: &mut egui::Ui,
    old: &str,
    new: &str,
    old_width: f32,
    accent: egui::Color32,
    quiet: egui::Color32,
) {
    ui.horizontal(|ui| {
        ui.scope(|ui| {
            ui.set_min_width(old_width);
            ui.label(egui::RichText::new(old).monospace().color(quiet));
        });
        ui.label(egui::RichText::new("→").color(quiet));
        ui.add(egui::Label::new(egui::RichText::new(new).monospace().color(accent)).truncate());
    });
}

/// Width of the old names' column: the widest of them, capped so that one absurdly long trigger
/// cannot push every new name past the right edge of the modal.
fn trigger_column_width(ui: &egui::Ui, items: &[(String, String)]) -> f32 {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    items
        .iter()
        .map(|(trigger, _)| {
            ui.painter()
                .layout_no_wrap(trigger.clone(), font.clone(), egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max)
        .min(150.0)
        + 10.0
}

/// A deletion, on the frame after it was asked for (see [`crate::app::PendingConfirm`]); and the
/// question a new prefix in Ajustes asks before renaming every trigger to it, in the app's own
/// modal.
///
/// The question has to survive a list of any length without ever growing into a giant window, so
/// the width is fixed, the list shows five with a "ver más" toggle for the rest, and past a
/// certain height it scrolls in place.
pub fn show_pending_confirm(ctx: &egui::Context, state: &mut AppState) {
    if let Some(pending) = state.pending_confirm.as_mut().filter(|p| !matches!(p.kind, PendingConfirmKind::RenamePrefix)) {
        // The list draws the rows once more this frame, keeping what they look like; the next
        // one sees them off.
        if !pending.seen {
            pending.seen = true;
            ctx.request_repaint();
            return;
        }
        start_vanish(ctx);
        state.confirm_pending();
        return;
    }
    let Some(pending) = &state.pending_confirm else {
        return;
    };

    let t = state.settings.t();
    let count = pending.items.len();
    let title = t.prefix_confirm_title;
    // The title names the action but not its size; the list below may be folded at five.
    let intro = crate::i18n::fill_count(t.prefix_confirm_body, count, &[]);
    let expanded = pending.expanded;

    let mut confirm = false;
    let mut keep = false;
    let mut cancel = false;
    let mut expand = false;

    let modal = controls::dialog(ctx, "pending_confirm").show(ctx, |ui| {
        ui.set_width(controls::dialog_width(ctx, MODAL_WIDTH));
        let is_light = !ui.visuals().dark_mode;
        let accent_color = accent(ui.visuals());
        let quiet = crate::app::secondary_text(is_light);
        let trigger_width = trigger_column_width(ui, &pending.items);
        // Taken before anything is drawn, so the block below spans the modal instead of hugging
        // its own longest line.
        let inner_width = ui.available_width().min(MODAL_WIDTH) - 2.0 * ITEM_BLOCK_PAD as f32;

        ui.add(egui::Label::new(controls::h3(title)).wrap());
        ui.add_space(controls::GAP_ROW);
        ui.add(egui::Label::new(intro).wrap());
        ui.add_space(controls::GAP_ROW);

        // The affected expansions in one contained block, so they read as a list of things rather
        // than as more of the sentence above them.
        egui::Frame::default()
            .fill(crate::app::win_control(is_light))
            .stroke(egui::Stroke::new(1.0, hairline(is_light)))
            .corner_radius(controls::RADIUS_CONTROL)
            .inner_margin(egui::Margin::symmetric(ITEM_BLOCK_PAD, 8))
            .show(ui, |ui| {
                ui.set_min_width(inner_width);
                let shown = if expanded { count } else { count.min(ITEMS_SHOWN) };
                // A solid scroll bar that takes up room, not egui's default floating one. The
                // floating bar is painted only while the pointer is inside the area, so a list
                // with seven more rows below the fold looked exactly like a list that ended —
                // measured on the real window, where the capture showed no bar at all. Solid, it
                // appears only when the rows really do overflow, and then it stays put.
                ui.spacing_mut().scroll.floating = false;
                // Every length reads the same way: the same aligned lines, five of them, and a
                // toggle for the rest. A folder of twelve used to draw a sideways-scrolling strip
                // of little cards instead, which asked the user to scroll a confirmation dialog
                // horizontally to find out what it was about to delete — and the strip was cut
                // off mid-word at the modal's own edge, measured on the real window.
                egui::ScrollArea::vertical()
                    .max_height(ITEM_LIST_MAX_HEIGHT)
                    // Full width, not the width of its own longest line: left to shrink, the
                    // scroll bar parks itself immediately after the longest preview instead of
                    // at the edge of the block, and reads as if it were slicing the text.
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (old, new) in pending.items.iter().take(shown) {
                            rename_line(ui, old, new, trigger_width, accent_color, quiet);
                        }
                    });
                if count > shown {
                    ui.add_space(2.0);
                    let label = format!(
                        "{} {}",
                        expand_glyph(ui.ctx()),
                        fill(t.see_more, &[("n", &(count - shown).to_string())])
                    );
                    if ui.small_button(crate::fonts::icon(label)).clicked() {
                        expand = true;
                    }
                }
            });

        ui.add_space(controls::GAP_WIDE);
        controls::dialog_buttons(ui, |ui| {
            // Windows' order for three answers: the two that keep the new prefix, which differ only
            // in what it reaches, and Cancelar, which keeps the old one, as anyone only looking
            // around Ajustes expects.
            if controls::button(ui, t.cancel, Tone::Normal, true).clicked() {
                cancel = true;
            }
            let only_new = studio::text(state, "Solo las nuevas", "Only new ones", "Bago lang", "सिर्फ़ नए");
            if controls::button(ui, only_new, Tone::Normal, true).clicked() {
                keep = true;
            }
            let label = studio::text(state, "Cambiarlas", "Change them", "Palitan", "बदलें");
            if controls::button(ui, label, Tone::Primary, true).clicked() {
                confirm = true;
            }
        });
    });

    // A click beside it or Esc is a «no» to all of it, never a choice between the answers.
    if modal.should_close() {
        cancel = true;
    }
    if expand
        && let Some(p) = &mut state.pending_confirm
    {
        p.expanded = true;
    }
    if confirm {
        state.confirm_pending();
    } else if keep {
        state.cancel_pending_confirm();
    } else if cancel {
        state.cancel_prefix_change();
    }
}
