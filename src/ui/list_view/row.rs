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

//! One expansion, drawn: the comfortable row, the compact one and the card of the grid, with what a
//! click, a right click and a drag on it do.
//!
//! **Not here:** which rows are drawn and where, which is the list's ([`super`]).

use super::*;
use crate::app::search::find_ignoring_case;

/// Draws one row, or a gap of exactly its height when it is far enough off screen not to matter.
///
/// Returns whether the row ended up highlighted, which is what the next row needs in order to know
/// whether to draw a rule above itself: a hairline through a tinted block reads as damage.
pub(super) fn show_row(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    row: &ListRow,
    visible: &[usize],
    pass: RowPass<'_>,
    is_open: bool,
    focusable: bool,
    previous_lit: bool,
) -> bool {
    let id = row_id(&row.trigger);
    let dragging = pass.dragged_id == Some(id);
    let flashed = pass.flash.is_some_and(|(lit, _)| lit == id);

    // Rows far outside the visible window are replaced by a gap of exactly their own height.
    //
    // Nothing off-screen can be seen, hovered or clicked, so laying one out in full is work with no
    // observable effect — and with a few thousand expansions in a single flat list, that work was
    // the entire cost of a scroll. The height is not guessed: it is measured from rows that *were*
    // drawn, in this same density, so the gap is the exact size of the thing it stands in for and
    // the scrollbar stays truthful. Until a row has been measured, rows are drawn normally, so the
    // list can never be wrong.
    //
    // The band kept either side of the viewport means a row is already laid out by the time it
    // scrolls into view. A row being dragged is always drawn wherever it is, and so are the chosen
    // row — the arrows may have just moved the choice off screen, and it has to scroll itself back
    // — the one Tab stops on, and the one saved a moment ago, which asks to be scrolled into view.
    //
    // "Until a row has been measured" means a row of this very frame, not of an earlier one. Waiting
    // for the next frame to use a height measured in this one used to lay out every row of the
    // list on the first frame of every start: with 2,000 expansions, 75 MB taken and given back
    // before the window had even been shown.
    let known_height = pass.known_height.or_else(|| {
        ui.ctx().data(|d| d.get_temp::<f32>(row_height_key(pass.compact, pass.grid, pass.select_mode)))
    });
    if !dragging && !is_open && !flashed && !focusable && pass.paired != Some(id) && !pass.joined.contains(&id)
        && let Some(height) = known_height
    {
        let top = ui.cursor().top();
        let view = ui.clip_rect();
        let band = height * 3.0;
        let far = top + height < view.top() - band || top > view.bottom() + band;
        if far && !under_marquee(ui.ctx(), top, height) {
            ui.add_space(height);
            return false;
        }
    }

    let before = ui.cursor().top();
    let lit =
        show_row_inner(ui, state, list, row, id, visible, pass, is_open, focusable, previous_lit);
    if !dragging {
        let height = ui.cursor().top() - before;
        // `known_height` is this frame's snapshot, so on the one frame where the height actually
        // changes — a switch between the two densities, or entering the picking mode — every drawn
        // row writes it once instead of just the first.
        //
        // A difference under half a point is not a change. Were two rows ever a hair apart again,
        // each frame would otherwise write the other's height, and the gaps standing in for the
        // skipped rows would grow and shrink by turns: rows shaking for as long as the window is open.
        if height > 1.0 && pass.known_height.is_none_or(|known| (known - height).abs() >= 0.5) {
            ui.ctx().data_mut(|d| {
                d.insert_temp(row_height_key(pass.compact, pass.grid, pass.select_mode), height)
            });
        }
    }
    lit
}

pub(super) fn show_row_inner(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    row: &ListRow,
    drag_id: egui::Id,
    visible: &[usize],
    pass: RowPass<'_>,
    is_open: bool,
    focusable: bool,
    previous_lit: bool,
) -> bool {
    let t = state.t();
    let trigger = row.trigger.as_str();
    let is_selected = state.selected.contains(trigger);
    // Marked as chosen while its menu, or what the menu opened, is about it: otherwise nothing
    // says which card a right click landed on.
    // So is every card a box being drawn has picked: no tick boxes show until it is let go.
    let marked = (is_open && !another_in_question(ui.ctx(), state, list, visible, trigger))
        || in_question(ui.ctx(), state, drag_id, trigger)
        || (is_selected && marquee_rect(ui.ctx()).is_some());
    let is_light = !ui.visuals().dark_mode;
    let accent_color = accent(ui.visuals());
    let hovered_row = pass.hovered == Some(drag_id);
    let flash = pass
        .flash
        .and_then(|(lit, amount)| (lit == drag_id).then_some(amount));
    // The hover is not the row's to paint: see [`Glide`].
    let lit = is_selected || marked || flash.is_some();

    // The rule between two rows, drawn rather than implied by a box around each. It stops at
    // anything tinted, so a highlighted row reads as one continuous shape.
    let under_glide = pass.glide.is_some_and(|band| band.contains(ui.cursor().top()));
    if !previous_lit && !lit && !under_glide {
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            egui::Stroke::new(1.0, hairline(is_light)),
        );
    }

    // How many expansions a drag starting here would carry. The payload itself is only assembled
    // if a drag actually begins: building it eagerly meant copying the whole selection once for
    // every selected row, on every frame — quadratic work for something nobody had asked for yet.
    let drag_count = if is_selected { state.selected.len() } else { 1 };
    let make_payload = || -> DragPayload {
        if is_selected {
            state.selected.iter().cloned().collect()
        } else {
            vec![trigger.to_owned()]
        }
    };

    let mut bg = if marked || is_selected {
        if hovered_row {
            crate::app::selection_hover_tint(is_light)
        } else {
            crate::app::selection_tint(is_light)
        }
    } else {
        egui::Color32::TRANSPARENT
    };
    // A row saved a moment ago is lit over whatever else it would have been, and fades from there
    // back to the list's own colour, behind the words rather than across them.
    if let Some(amount) = flash {
        bg = crate::app::wash(is_light, accent_color, if is_light { 0.11 } else { 0.20 } * amount);
    }

    // A card stands on the page in the card's own colour with the one line colour round it, as a
    // section does; the pointer over it moves it a step towards the hover wash, since in the grid
    // there is no wash to glide between cards. The chosen card is ringed in the accent instead of
    // wearing the row's bar, the way Windows 11 marks the chosen item of a grid.
    let frame = if pass.grid {
        let card = crate::app::win_card(is_light);
        let fill = if bg != egui::Color32::TRANSPARENT {
            bg
        } else if hovered_row && pass.dragged_id.is_none() {
            card.blend(crate::app::hover_tint(is_light).gamma_multiply(0.6))
        } else {
            card
        };
        // Under the pointer a card also rises a little off the page: the one shadow on something
        // that does not float, faint and short, and it comes and goes over a tenth of a second. A
        // contrast theme gets none, as it gets no other shadow.
        let rising = hovered_row && pass.dragged_id.is_none() && crate::app::contrast().is_none();
        let pace = if crate::theme::animations_enabled() { CARD_RISE } else { 0.0 };
        let rise = ui.ctx().animate_bool_with_time(drag_id.with("rise"), rising, pace);
        let shadow = egui::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: egui::Color32::from_black_alpha(((if is_light { 22.0 } else { 70.0 }) * rise) as u8),
        };
        // Always one point: the frame counts its stroke into its size, so the chosen card's ring is
        // painted over it afterwards rather than widening it.
        egui::Frame::default().fill(fill).stroke(egui::Stroke::new(1.0, hairline(is_light))).shadow(shadow)
    } else {
        egui::Frame::default().fill(bg)
    };

    let mut edit_clicked = false;
    let mut clicked_with: Option<(bool, bool)> = None;
    let mut menu: Option<RowMenu> = None;

    // Under the row's own fill: where it lights as something carried is held over it.
    let behind = ui.painter().add(egui::Shape::Noop);
    let framed = frame
        .corner_radius(controls::RADIUS_CONTROL)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The row dropped on gives way to the box for the folder's name as that comes in: on
            // Mica the box is a translucent wash, so the words under it must go, not be covered.
            if pass.paired == Some(drag_id) {
                ui.multiply_opacity((1.0 - 2.0 * pair_shown(ui.ctx())).max(0.0));
            }
            // The horizontal wrapper is what keeps a row as tall as its content: without it the
            // frame is handed the whole remaining height of the list and stretches to fill it.
            let outer = ui.horizontal(|ui| {
                // Chosen, while the chosen are carried by another of them: it rides along, and
                // once they are let go it rides back.
                let ride = if pass.returning {
                    pass.joined.contains(&drag_id).then_some(drag_id)
                } else {
                    pass.dragged_id.filter(|&held| pass.riding && is_selected && held != drag_id)
                };
                drag_source(ui, drag_id, drag_count, ride, focusable, make_payload, |ui| {
                    closed_row(ui, row, pass, is_selected, is_light);
                })
            });

            if let Some(resp) = &outer.inner {
                // What a screen reader says for the card: the trigger, its name, what it writes and
                // what is special about it. Built only when one is listening.
                resp.widget_info(|| {
                    let mut said = vec![row.trigger.clone()];
                    said.extend(row.name.clone());
                    said.push(row.preview.clone());
                    if row.favorite {
                        said.push(studio::text(state, "favorita", "starred", "paborito", "पसंदीदा").into());
                    }
                    if row.form {
                        said.push(studio::text(state, "con preguntas", "with questions", "may mga tanong", "सवालों के साथ").into());
                    }
                    if row.off {
                        said.push(studio::text(state, "apagada", "off", "naka-off", "बंद").into());
                    }
                    // A box to tick while picking several; otherwise a button that opens it.
                    if pass.select_mode {
                        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, is_selected, said.join(", "))
                    } else {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, said.join(", "))
                    }
                });
                if resp.hovered() {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(hovered_row_pending_key(), drag_id));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                }
                // The chosen row keeps the arrows for the list: without the lock, egui would move
                // the keyboard to whatever widget lies above or below it.
                if resp.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            drag_id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                horizontal_arrows: pass.grid,
                                ..Default::default()
                            },
                        )
                    });
                }
                // `clicked()` on its own is not enough. egui stops calling a press a click once the
                // pointer has drifted more than six points, or once the button has been held past
                // 0.8 s — and neither of those makes it a drag *here*, where a drag has to clear
                // eighteen. Between the two thresholds sits a band that used to do nothing
                // whatsoever: a click with an unsteady hand, and a click held still while reading
                // the row it is aimed at. Both are clicks.
                //
                // The second arm has to be qualified, because a genuine drag ends here too: egui
                // forgets the drag on the release frame, so the row is drawn as an ordinary row
                // again and reports `drag_stopped` exactly like a wobble does. The latch is what
                // still knows the difference, and without it dropping a whole selection into a
                // folder would collapse it to the one row that happened to be grabbed.
                let by_enter = resp.clicked()
                    && resp.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if resp.double_clicked() || (by_enter && !pass.select_mode) {
                    edit_clicked = true;
                } else if resp.clicked() || (resp.drag_stopped() && !drag_is_deliberate(ui)) {
                    clicked_with = Some(ui.input(|i| (i.modifiers.command, i.modifiers.shift)));
                }
                // A right click is the quick way to everything that can be done to a card besides
                // editing it, which a plain click already does. Not while picking several: there a
                // click ticks.
                if !pass.select_mode {
                    let lang = state.settings.lang;
                    egui::Popup::context_menu(resp).width(MENU_WIDTH).show(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let star_tip = if row.favorite {
                            studio::text(state, "Quitar de favoritos", "Remove from favorites", "Alisin sa mga paborito", "पसंदीदा से हटाएँ")
                        } else {
                            studio::text(state, "Añadir a favoritos", "Add to favorites", "Idagdag sa mga paborito", "पसंदीदा में जोड़ें")
                        };
                        let [star, move_it] = controls::menu_pair(
                            ui,
                            [
                                controls::PairItem {
                                    glyph: if row.favorite { Glyph::StarFilled } else { Glyph::Star },
                                    glyph_ink: row.favorite.then(|| accent(ui.visuals())),
                                    label: studio::text(state, "Favorita", "Favorite", "Paborito", "पसंदीदा"),
                                    tip: star_tip,
                                },
                                controls::PairItem {
                                    glyph: Glyph::MoveToFolder,
                                    glyph_ink: None,
                                    label: studio::text(state, "Mover", "Move", "Ilipat", "ले जाएँ"),
                                    tip: studio::text(
                                        state,
                                        "Mover a carpeta",
                                        "Move to folder",
                                        "Ilipat sa folder",
                                        "फ़ोल्डर में ले जाएँ",
                                    ),
                                },
                            ],
                        );
                        if star {
                            menu = Some(RowMenu::Favorite);
                        }
                        if move_it {
                            menu = Some(RowMenu::Move);
                        }
                        controls::menu_separator(ui);
                        let rename = studio::text(
                            state,
                            "Cambiar activador",
                            "Change trigger",
                            "Palitan ang trigger",
                            "ट्रिगर बदलें",
                        );
                        if controls::menu_item(ui, Some(Glyph::Tag), rename, None, Tone::Normal, true).clicked() {
                            menu = Some(RowMenu::Rename);
                        }
                        let switch = if row.off {
                            studio::text(state, "Encender", "Turn on", "Buksan", "चालू करें")
                        } else {
                            studio::text(state, "Apagar", "Turn off", "Patayin", "बंद करें")
                        };
                        if controls::menu_item(ui, Some(Glyph::Power), switch, None, Tone::Normal, true).clicked() {
                            menu = Some(RowMenu::Switch);
                        }
                        controls::menu_separator(ui);
                        let delete_keys = keys::text(keys::DELETE, lang);
                        if controls::menu_item(ui, Some(Glyph::Delete), t.delete, Some(&delete_keys), Tone::Danger, true)
                            .clicked()
                        {
                            menu = Some(RowMenu::Delete);
                        }
                    });
                }
            }
        });

    if marquee_rect(ui.ctx()).is_some_and(|r| r.intersects(framed.response.rect)) {
        ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<String>>(marquee_hits_key()).push(trigger.to_owned()));
    }

    pair_onto(ui, framed.response.rect, trigger, behind, is_light);
    if pass.paired == Some(drag_id) {
        pair_name_box(ui, state, framed.response.rect, is_light);
    }

    // Under the pointer: tell the wash where to go. Not while something is being dragged — the
    // wash following a drag across the list would compete with the drop targets.
    if !pass.grid
        && pass.dragged_id.is_none()
        && marquee_rect(ui.ctx()).is_none()
        && ui.rect_contains_pointer(framed.response.rect)
    {
        let rect = framed.response.rect;
        ui.ctx().data_mut(|d| d.insert_temp(glide_target_key(), rect));
    }

    // A short bar in the accent beside the chosen row; the only other accent in the list is the
    // favourites' star. It grows in when the row is chosen, and the card's ring fades in, and both
    // go the same way out when the choice moves on. Asked every frame, chosen or not, so the first
    // frame of a choice is the start of the way in rather than the end of it.
    let pace = if crate::theme::animations_enabled() { CHOSEN_GROW } else { 0.0 };
    let chosen = ui.ctx().animate_bool_with_time_and_easing(
        drag_id.with("chosen"),
        marked,
        pace,
        egui::emath::easing::cubic_out,
    );
    if chosen > 0.0 && pass.grid {
        ui.painter().rect_stroke(
            framed.response.rect,
            controls::RADIUS_CONTROL,
            egui::Stroke::new(2.0, crate::app::accent_fill(ui.visuals()).0.gamma_multiply(chosen)),
            egui::StrokeKind::Inside,
        );
    } else if chosen > 0.0 {
        controls::accent_bar_grown(ui, framed.response.rect, chosen);
    }

    // Brought into view once, on the first frame after the save, or after the arrows moved the
    // choice. `None` for the alignment means "only as far as it takes to see it", so a row that
    // was on screen anyway does not jump.
    let scroll_flash =
        flash.is_some() && ui.ctx().data(|d| d.get_temp::<bool>(flash_scroll_key())) == Some(true);
    if scroll_flash {
        ui.scroll_to_rect(framed.response.rect, None);
        ui.ctx().data_mut(|d| d.insert_temp(flash_scroll_key(), false));
    }
    if is_open && ui.ctx().data_mut(|d| d.remove_temp::<bool>(scroll_to_open_key())).is_some() {
        ui.scroll_to_rect(framed.response.rect, None);
    }

    if let Some((ctrl, shift)) = clicked_with {
        let picking = pass.select_mode;
        if picking || ctrl || shift {
            // Ctrl- or Shift-clicking a row is how someone who already knows Windows asks for
            // several, so it turns the mode on rather than being ignored.
            set_select_mode(ui.ctx(), true);
            set_open_row(ui.ctx(), None);
            let order = visible_order(list, visible);
            // In picking mode a plain click is a tick, which is what Ctrl already means here.
            state.click_select(trigger, ctrl || picking, shift, &order);
        } else {
            edit_clicked = true;
        }
        ui.ctx().request_repaint();
    }
    // The row stays the current one while it is edited, so the list comes back to it, marked and
    // in view, when the editor closes.
    if edit_clicked {
        set_open_row(ui.ctx(), Some(trigger));
        ui.ctx().data_mut(|d| d.insert_temp(scroll_to_open_key(), true));
        state.start_editing(trigger);
    }
    match menu {
        Some(RowMenu::Favorite) => {
            start_travel(ui.ctx(), trigger);
            state.set_favorite(trigger, !row.favorite);
        }
        Some(RowMenu::Switch) => state.set_off(&[trigger.to_owned()], !row.off),
        Some(RowMenu::Rename) => {
            ui.ctx().data_mut(|d| d.insert_temp(rename_key(), (trigger.to_owned(), trigger.to_owned())));
        }
        Some(RowMenu::Move) => ask_to_move(ui.ctx(), vec![trigger.to_owned()]),
        Some(RowMenu::Delete) => {
            if let Some(index) = state.entry_index(trigger) {
                state.request_delete(index);
            }
        }
        None => {}
    }

    lit
}

/// The row: a tick box when picking, the trigger in its column, and what it writes, quietly.
fn closed_row(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_selected: bool, is_light: bool) {
    if pass.grid {
        grid_card(ui, row, pass, is_selected, is_light);
        return;
    }
    if !pass.compact {
        comfortable_row(ui, row, pass, is_selected, is_light);
        return;
    }
    let pad_y = controls::ROW_PAD_DENSE;

    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: controls::ROW_PAD_X as i8,
            right: controls::ROW_PAD_X as i8,
            top: pad_y as i8,
            bottom: pad_y as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls::GAP_WIDE;

                if pass.select_mode {
                    controls::checkbox(ui, is_selected);
                }

                // A switched-off expansion is still here to read and to switch back on, so it stays a
                // row like any other; it only steps back, trigger and text alike, to the colour of
                // something that cannot be used right now.
                let strong = if row.off {
                    crate::app::disabled_text(is_light)
                } else {
                    ui.visuals().strong_text_color()
                };
                // The trigger in the accent, as in the comfortable rows and the grid; where a search
                // found something in it, the rest steps back so the find is what stays lit.
                let code_ink = if row.off { strong } else { accent(ui.visuals()) };
                let trigger_text = || egui::RichText::new(&row.trigger).monospace().color(code_ink);
                let found = !row.off && !find_ignoring_case(&row.trigger, pass.needle).is_empty();
                let trigger_ink = if found { crate::app::secondary_text(is_light) } else { code_ink };
                // A hard column, not a minimum: a trigger wider than the column is cut short here
                // and shown whole in the editor. Letting it push past instead would move the start
                // of the replacement from row to row.
                let spacing = ui.spacing().item_spacing.x;
                // Laid out and truncated the way a label would be, but painted by hand, a hair
                // below centre: centred, the smaller monospace stood a point above the
                // replacement. See [`controls::baseline_drop`].
                let mono = egui::TextStyle::Monospace.resolve(ui.style());
                let mut job = egui::text::LayoutJob::default();
                controls::marked(&mut job, &row.trigger, pass.needle, &mono, trigger_ink, accent(ui.visuals()));
                let trigger = egui::WidgetText::from(job).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    (pass.trigger_w - spacing).max(1.0),
                    egui::TextStyle::Body,
                );
                let (slot, hover) = ui.allocate_exact_size(trigger.size(), egui::Sense::hover());
                let drop = pass.baseline_drop.get().unwrap_or_else(|| {
                    let drop = controls::baseline_drop(
                        ui,
                        egui::RichText::new("x"),
                        egui::RichText::new("x").monospace(),
                    );
                    pass.baseline_drop.set(Some(drop));
                    drop
                });
                let elided = trigger.elided;
                ui.painter().galley(
                    slot.left_top() + egui::vec2(0.0, drop),
                    trigger,
                    egui::Color32::PLACEHOLDER,
                );
                if elided && pass.dragged_id.is_none() && ui.rect_contains_pointer(slot) {
                    pointer_tip(ui, hover.id, slot, trigger_text());
                }
                let padding = pass.trigger_w - slot.width() - spacing;
                if padding > 0.0 {
                    ui.add_space(padding);
                }
                let quiet = if row.off {
                    crate::app::disabled_text(is_light)
                } else {
                    crate::app::secondary_text(is_light)
                };
                // A favourite wears its star at the far end, in the accent, and a form its mark
                // just inside it, as in the comfortable rows; the text stops short of both rather
                // than running underneath.
                let marks = usize::from(row.favorite) + usize::from(row.form);
                let marks_room = marks as f32 * (ROW_STAR + spacing);
                let label = ui
                    .scope(|ui| {
                        ui.set_max_width((ui.available_width() - marks_room).max(1.0));
                        let text =
                            controls::named_text(ui, row.name.as_deref(), strong, &row.preview, row.live, quiet, pass.needle);
                        controls::label_with_pills(ui, text, is_light)
                    })
                    .inner;
                let mut mark_right = ui.max_rect().right();
                let mark_at = |right: f32| {
                    egui::Rect::from_center_size(
                        egui::pos2(right - ROW_STAR * 0.5, label.rect.center().y),
                        egui::Vec2::splat(ROW_STAR),
                    )
                };
                if row.favorite {
                    let ink = if row.off {
                        crate::app::disabled_text(is_light)
                    } else {
                        accent(ui.visuals())
                    };
                    let star = mark_at(mark_right);
                    glyphs::paint(ui, star, Glyph::StarFilled, ROW_STAR, ink);
                    mark_right = star.left() - controls::GAP;
                }
                if row.form {
                    let mark = mark_at(mark_right);
                    let ink = if row.off { strong } else { crate::app::secondary_text(is_light) };
                    glyphs::paint(ui, mark, Glyph::Rename, ROW_STAR, ink);
                    if pass.dragged_id.is_none() && ui.rect_contains_pointer(mark) {
                        pointer_tip(ui, hover.id.with("form"), mark, pass.form_tip);
                    }
                }
            });
        });
}

/// The share of a comfortable row's first line a trigger may take before it is cut short; the name
/// beside it gets the rest.
const COMFORTABLE_TRIGGER_SHARE: f32 = 0.45;

/// The comfortable row: an expansion as a small card of two lines. The first says what it is — its
/// name, and the trigger at the far end in the accent, the way a trigger is always written — and
/// the second, quietly, what it writes. Without a name, the trigger takes the name's place.
///
/// Every row is exactly two lines tall, whatever it holds, because the list stands rows it has not
/// drawn in for gaps of the height of one it has: see [`show_row`].
fn comfortable_row(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_selected: bool, is_light: bool) {
    let pad_y = controls::ROW_PAD_COMFORTABLE as i8;
    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: controls::ROW_PAD_X as i8,
            right: controls::ROW_PAD_X as i8,
            top: pad_y,
            bottom: pad_y,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls::GAP_WIDE;
                if pass.select_mode {
                    controls::checkbox(ui, is_selected);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = controls::GAP_TIGHT;
                    comfortable_first_line(ui, row, pass, is_light);
                    let quiet = if row.off {
                        crate::app::disabled_text(is_light)
                    } else {
                        crate::app::secondary_text(is_light)
                    };
                    let text = controls::named_text(ui, None, quiet, &row.preview, row.live, quiet, pass.needle);
                    controls::label_with_pills(ui, text, is_light);
                });
            });
        });
}

/// How long the chosen row's bar takes to grow in, and a card's ring to show.
const CHOSEN_GROW: f32 = 0.167;

/// How long a card takes to rise under the pointer, and to settle back.
const CARD_RISE: f32 = 0.1;

/// How narrow a card in the grid may get before a line holds one card fewer.
pub(super) const GRID_CARD_MIN: f32 = 220.0;
/// How many lines of what an expansion writes a card shows before it cuts it short.
const GRID_PREVIEW_LINES: usize = 3;

/// A card in the grid: the comfortable row's first line — name, star and trigger — and under it up
/// to three lines of what it writes, wrapped instead of cut at the first.
///
/// The room for those three lines is kept whether the text fills them or not, so every card in the
/// grid is the same height and every line of cards is too: the grid stands lines it has not drawn
/// in for gaps the height of one it has, as the list does with rows — see [`show_grid`].
fn grid_card(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_selected: bool, is_light: bool) {
    let pad_y = controls::ROW_PAD_COMFORTABLE as i8;
    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: controls::ROW_PAD_X as i8,
            right: controls::ROW_PAD_X as i8,
            top: pad_y,
            bottom: pad_y,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = controls::GAP_WIDE;
                if pass.select_mode {
                    controls::checkbox(ui, is_selected);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = controls::GAP;
                    comfortable_first_line(ui, row, pass, is_light);
                    let quiet = if row.off {
                        crate::app::disabled_text(is_light)
                    } else {
                        crate::app::secondary_text(is_light)
                    };
                    let width = ui.available_width().max(1.0);
                    let mut job = controls::named_text(ui, None, quiet, &row.preview, row.live, quiet, pass.needle);
                    job.wrap = egui::text::TextWrapping {
                        max_width: width,
                        // A date is one pill, and a pill broken over two lines reads as two.
                        max_rows: if row.live { 1 } else { GRID_PREVIEW_LINES },
                        break_anywhere: false,
                        overflow_character: Some('…'),
                    };
                    let body = egui::TextStyle::Body.resolve(ui.style());
                    let line = ui.fonts_mut(|f| f.row_height(&body));
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(width, line * GRID_PREVIEW_LINES as f32),
                        egui::Sense::hover(),
                    );
                    controls::paint_pills(ui, &galley, rect.min, is_light);
                    ui.painter().galley(rect.min, galley, egui::Color32::PLACEHOLDER);
                });
            });
        });
}

/// The name on the left, the trigger on the right, and a favourite's star just before the trigger;
/// a form's mark, quieter, before that.
/// Painted by hand rather than laid out as labels, for the same reason as the compact row's trigger:
/// the smaller monospace has to sit a hair low to share a baseline with the words.
fn comfortable_first_line(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_light: bool) {
    let width = ui.available_width();
    let off = crate::app::disabled_text(is_light);
    let strong = if row.off { off } else { ui.visuals().strong_text_color() };
    let code_ink = if row.off { off } else { accent(ui.visuals()) };
    let marks = row.favorite as u8 + row.form as u8;
    let star_room = marks as f32 * (ROW_STAR + controls::GAP);
    let gap = controls::GAP_WIDE;
    let trigger_text = || egui::RichText::new(&row.trigger).monospace().color(code_ink);
    let hit = accent(ui.visuals());
    let body = egui::TextStyle::Body.resolve(ui.style());
    // A trigger is already in the accent, so where a search found something in it, the rest of it
    // steps back instead and the find is what stays lit.
    let trigger_job = || {
        let found = !row.off && !find_ignoring_case(&row.trigger, pass.needle).is_empty();
        let ink = if found { crate::app::secondary_text(is_light) } else { code_ink };
        let mut job = egui::text::LayoutJob::default();
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        controls::marked(&mut job, &row.trigger, pass.needle, &mono, ink, hit);
        job
    };
    let galley = |ui: &egui::Ui, job: egui::text::LayoutJob, room: f32| {
        egui::WidgetText::from(job).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            room.max(1.0),
            egui::TextStyle::Body,
        )
    };
    // With a name, the trigger goes to the right; without one, it is what names the row.
    let (left, right) = match row.name.as_deref() {
        Some(name) => {
            let trigger = galley(ui, trigger_job(), width * COMFORTABLE_TRIGGER_SHARE - star_room);
            let room = width - trigger.size().x - star_room - gap;
            let semibold = egui::FontId::new(body.size, crate::fonts::semibold_family());
            let mut job = egui::text::LayoutJob::default();
            controls::marked(&mut job, name, pass.needle, &semibold, strong, hit);
            (galley(ui, job, room), Some(trigger))
        }
        None => (galley(ui, trigger_job(), width - star_room - gap), None),
    };
    let drop = pass.baseline_drop.get().unwrap_or_else(|| {
        let drop = controls::baseline_drop(ui, egui::RichText::new("x"), egui::RichText::new("x").monospace());
        pass.baseline_drop.set(Some(drop));
        drop
    });
    // The same height on every row, name or not, from the fonts alone and never from what a row
    // holds: a row with a name came out a sixteenth of a point taller at 150 %, and the list, which
    // measures rows to stand in for the ones it skips, then flipped between the two heights on every
    // frame, shaking the rows and never resting. See [`show_row`].
    let name_font = egui::FontId::new(
        egui::TextStyle::Body.resolve(ui.style()).size,
        crate::fonts::semibold_family(),
    );
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let ppp = ui.ctx().pixels_per_point();
    let height =
        (ui.fonts_mut(|f| f.row_height(&name_font).max(f.row_height(&mono))) * ppp).ceil() / ppp;
    let (rect, hover) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

    let left_is_trigger = right.is_none();
    let left_top = rect.center().y - left.size().y * 0.5 + if left_is_trigger { drop } else { 0.0 };
    let left_rect = egui::Rect::from_min_size(egui::pos2(rect.left(), left_top), left.size());
    let mut cut_trigger = left_is_trigger && left.elided;
    let mut trigger_rect = if left_is_trigger { left_rect } else { egui::Rect::NOTHING };
    ui.painter().galley(left_rect.min, left, egui::Color32::PLACEHOLDER);

    let mut star_right = rect.right();
    let mut form_mark = egui::Rect::NOTHING;
    if let Some(trigger) = right {
        let at = egui::pos2(
            rect.right() - trigger.size().x,
            rect.center().y - trigger.size().y * 0.5 + drop,
        );
        trigger_rect = egui::Rect::from_min_size(at, trigger.size());
        cut_trigger = trigger.elided;
        star_right = at.x - controls::GAP;
        ui.painter().galley(at, trigger, egui::Color32::PLACEHOLDER);
    }
    if row.favorite {
        let star = egui::Rect::from_center_size(
            egui::pos2(star_right - ROW_STAR * 0.5, rect.center().y),
            egui::Vec2::splat(ROW_STAR),
        );
        let ink = if row.off { off } else { accent(ui.visuals()) };
        glyphs::paint(ui, star, Glyph::StarFilled, ROW_STAR, ink);
        star_right = star.left() - controls::GAP;
    }
    if row.form {
        // In the secondary ink and never the accent: it tells a form from a text without asking to
        // be looked at. The same glyph the editor's «add a blank» wears.
        let mark = egui::Rect::from_center_size(
            egui::pos2(star_right - ROW_STAR * 0.5, rect.center().y),
            egui::Vec2::splat(ROW_STAR),
        );
        let ink = if row.off { off } else { crate::app::secondary_text(is_light) };
        glyphs::paint(ui, mark, Glyph::Rename, ROW_STAR, ink);
        form_mark = mark;
    }
    // Asked of the pointer, not of `hover`: the row's own click area is laid over this line after
    // it is drawn, so `hover` never hears the pointer while it is on a card.
    if pass.dragged_id.is_some() {
        return;
    }
    if cut_trigger && ui.rect_contains_pointer(trigger_rect) {
        pointer_tip(ui, hover.id.with("trigger"), trigger_rect, trigger_text());
    } else if ui.rect_contains_pointer(form_mark) {
        pointer_tip(ui, hover.id.with("form"), form_mark, pass.form_tip);
    }
}

/// A tooltip over `rect` for a row line that a later click area covers, so its own response never
/// hears the pointer: asked of the pointer instead, after the pause every other tooltip waits for.
fn pointer_tip(ui: &egui::Ui, id: egui::Id, rect: egui::Rect, text: impl Into<egui::WidgetText>) {
    let delay = ui.style().interaction.tooltip_delay;
    let still = ui.input(|i| i.pointer.time_since_last_movement());
    if still >= delay {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id, rect).show(|ui| ui.label(text));
    } else {
        ui.ctx().request_repaint_after_secs(delay - still);
    }
}
