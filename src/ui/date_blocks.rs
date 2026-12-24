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

//! Building a custom date format by arranging blocks, instead of by knowing strftime.
//!
//! The four presets cover almost everything, but "Personalizado" used to drop the user in front of
//! an empty box expecting `%B %-d, %Y` — a notation that explains nothing to anyone who has not
//! already learned it. Here the same thing is assembled from named pieces: *Año*, *Mes (nombre)*,
//! *Día*, and separators. You drag what you want into a row, and the result underneath updates as
//! you go.
//!
//! **Not here:** the blocks themselves, and how a format becomes them and back
//! ([`crate::yaml::date_blocks`]).

use crate::i18n::{Lang, Strings};
use crate::yaml::date_blocks::{Block, Drawn, FIELDS, SEPARATORS, insert_index, reordered, timezone_for};

/// Which placed block is being dragged, when one is being reordered.
#[derive(Clone, Copy)]
struct MovedBlock(usize);

/// Draws the builder and returns a new format string if the user rearranged anything.
///
/// Returns `None` when nothing changed, so the caller only writes on a real edit.
pub fn show(
    ui: &mut egui::Ui,
    t: &'static Strings,
    blocks: &[Block],
    month_lang: &mut Lang,
) -> Option<Vec<Block>> {
    let mut next: Option<Vec<Block>> = None;
    let accent = crate::app::accent(ui.visuals());
    let is_light = !ui.visuals().dark_mode;

    ui.label(
        egui::RichText::new(t.blocks_hint)
            .small()
            .color(crate::app::text_tertiary(is_light)),
    );
    ui.add_space(6.0);

    // --- the row being built -------------------------------------------------------------------
    //
    // Hand-rolled rather than `Ui::dnd_drop_zone`, for two reasons: that method paints its own fill
    // over the frame it is given, and it can only hand back one kind of payload — this row has to
    // accept both a new block from the palette and a block already in the row being moved.
    let mut slots: Vec<Drawn> = Vec::new();

    let mut frame = egui::Frame::default()
        .fill(crate::app::win_control(is_light))
        .stroke(egui::Stroke::new(1.0, crate::app::line_strong(is_light)))
        .corner_radius(8u8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .begin(ui);

    {
        let ui = &mut frame.content_ui;
        ui.set_min_width(ui.available_width());
        ui.set_min_height(34.0);
        if blocks.is_empty() {
            ui.label(
                egui::RichText::new(t.blocks_empty).color(crate::app::text_tertiary(is_light)),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                for (i, block) in blocks.iter().enumerate() {
                    // The row is broken by hand. `horizontal_wrapped` only wraps widgets that say
                    // how big they are *before* being laid out, and a chip does not: it is a nested
                    // frame, which takes whatever is left of the current line and draws itself in
                    // it. Left to egui, a format of nine or ten blocks therefore ran straight off
                    // the right-hand edge — the last chip cut in half by the window border, its ×
                    // outside the window and impossible to click, so a block added by accident
                    // could not be taken out again.
                    //
                    // `i > 0` is "there is already something on this line": every pass places a
                    // chip, so ending the line is only ever wrong on the very first one.
                    if i > 0 && ui.available_rect_before_wrap().width() < chip_width(ui, t, *block) {
                        ui.end_row();
                    }
                    let (removed, rect) = placed_chip(ui, t, *block, accent, is_light, i);
                    slots.push(Drawn { top: rect.top(), bottom: rect.bottom(), middle: rect.center().x });
                    if removed {
                        let mut without = blocks.to_vec();
                        without.remove(i);
                        next = Some(without);
                    }
                    ui.add_space(6.0);
                }
            });
        }
    }

    let response = frame.allocate_space(ui);
    let carrying = egui::DragAndDrop::has_payload_of_type::<Block>(ui.ctx())
        || egui::DragAndDrop::has_payload_of_type::<MovedBlock>(ui.ctx());
    if carrying && response.contains_pointer() {
        frame.frame.stroke = egui::Stroke::new(1.5, accent);
    }
    frame.paint(ui);

    // Where in the row the pointer is: everything that comes before it in reading order comes
    // first. That is what lets a block be dropped *between* two others rather than only at the end.
    let insert_at = ui
        .ctx()
        .pointer_interact_pos()
        .map(|p| insert_index(&slots, p.x, p.y))
        .unwrap_or(blocks.len());

    // `Response::dnd_release_payload` cannot be used here. It gates on `hovered()`, and a widget is
    // never "hovered" while something is being dragged over it — for a drop zone that contains its
    // own drag sources, as this row does, the pointer on release is over the chip rather than over
    // the row, so the drop was silently never seen. `contains_pointer` asks the question that was
    // actually meant: is the pointer inside this rectangle.
    let released = ui.input(|i| i.pointer.any_released());
    let dropped_here = released && response.contains_pointer();

    // The type has to be checked *before* taking. `DragAndDrop::take_payload` removes whatever is
    // being carried and only then tries to downcast it, so asking "is it a Block?" while a moved
    // block was in flight threw the moved block away and reported nothing — which is exactly why
    // reordering appeared to do nothing at all.
    let carrying_move = egui::DragAndDrop::has_payload_of_type::<MovedBlock>(ui.ctx());

    if dropped_here && !carrying_move
        && let Some(dropped) = egui::DragAndDrop::take_payload::<Block>(ui.ctx())
    {
        let mut with = blocks.to_vec();
        with.insert(insert_at.min(with.len()), *dropped);
        next = Some(with);
    }
    if let Some(moved) = (dropped_here && carrying_move)
        .then(|| egui::DragAndDrop::take_payload::<MovedBlock>(ui.ctx()))
        .flatten()
    {
        next = reordered(blocks, moved.0, insert_at).or(next);
    }

    // One time zone covers the whole expansion, so this has to be said out loud.
    if timezone_for(blocks).is_some() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(t.blocks_utc_note)
                .small()
                .color(crate::app::text_tertiary(is_light)),
        );
    }

    // Only asked once there is a month spelled out in words to ask about, and asked here rather
    // than at the foot of the form: beside the block it governs, where the answer can be seen in
    // the sample above.
    if blocks.iter().any(|b| matches!(b, Block::MonthName)) {
        ui.add_space(12.0);
        crate::ui::edit_form::month_language(ui, t, month_lang);
    }

    ui.add_space(10.0);

    // --- the palette ---------------------------------------------------------------------------
    ui.label(
        egui::RichText::new(t.blocks_fields)
            .strong()
            .color(crate::app::secondary_text(is_light)),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (i, block) in FIELDS.iter().enumerate() {
            // Broken by hand for the same reason the row above is: a palette chip is a nested frame
            // too. Here it did not run off the edge, it was squeezed against it — the label inside
            // wrapped instead, turning "Minutos" into a column one letter wide. Visible in Spanish
            // at the smallest window the app allows.
            if i > 0 && ui.available_rect_before_wrap().width() < palette_chip_width(ui, t, *block) {
                ui.end_row();
            }
            if let Some(list) = palette_block(ui, t, *block, accent, blocks, i) {
                next = Some(list);
            }
        }
    });

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(t.blocks_separators)
            .strong()
            .color(crate::app::secondary_text(is_light)),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (i, block) in SEPARATORS.iter().enumerate() {
            if i > 0 && ui.available_rect_before_wrap().width() < palette_chip_width(ui, t, *block) {
                ui.end_row();
            }
            if let Some(list) = palette_block(ui, t, *block, accent, blocks, 100 + i) {
                next = Some(list);
            }
        }
    });

    next
}

/// The width of the × built into every placed chip.
const REMOVE_WIDTH: f32 = 26.0;

/// Everything `placed_chip` puts around its label: the padding before it, the gap after it, the
/// divider, the room kept for the ×, and the pixel the frame's stroke adds on each side.
const CHIP_AROUND_LABEL: f32 = 10.0 + 8.0 + 1.0 + REMOVE_WIDTH + 2.0;

/// The same for a palette chip, which is only `chip`'s frame: its horizontal inner margin on each
/// side, plus the pixel of stroke on each side.
const PALETTE_AROUND_LABEL: f32 = 10.0 + 10.0 + 2.0;

/// How wide the label alone comes out, in the font it will actually be drawn in — `chip_text` puts
/// separators in the monospace family, which is wider per character than the proportional one.
fn label_width(ui: &egui::Ui, t: &'static Strings, block: Block) -> f32 {
    egui::WidgetText::from(chip_text(t, block))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

/// How wide a placed chip will be, worked out before it is drawn.
///
/// The row needs this to decide where to break, and it cannot ask afterwards — by then the chip is
/// already over the edge. Rounded up, because a break one pixel early costs nothing and a break one
/// pixel late is a chip cut by the window border.
fn chip_width(ui: &egui::Ui, t: &'static Strings, block: Block) -> f32 {
    (label_width(ui, t, block) + CHIP_AROUND_LABEL).ceil()
}

/// The same for a chip in the palette.
fn palette_chip_width(ui: &egui::Ui, t: &'static Strings, block: Block) -> f32 {
    (label_width(ui, t, block) + PALETTE_AROUND_LABEL).ceil()
}

/// A block already in the row, with its remove control built into it.
///
/// The two sit inside one outline, split by a divider, so the pair reads as a single object with a
/// button on its end — `[ Año │ × ]`. The × is drawn in the destructive red rather than in muted
/// grey: a control the eye has to hunt for is a control nobody finds, and the previous version made
/// people wonder how a block could be taken out at all.
///
/// Returns `true` on the frame the × is clicked.
fn placed_chip(
    ui: &mut egui::Ui,
    t: &'static Strings,
    block: Block,
    accent: egui::Color32,
    is_light: bool,
    index: usize,
) -> (bool, egui::Rect) {
    let mut removed = false;
    let danger = crate::app::danger(is_light);

    // egui's own drag source handles the payload, the threshold and the floating preview. Hand-
    // rolling that with `Ui::interact` looked equivalent and was not: once a drag begins egui routes
    // the interaction to the widget it thinks is being dragged, and a second interaction claiming
    // the same rectangle simply never reported one.
    let id = egui::Id::new("move_block").with(index);
    let dragged = ui
        .dnd_drag_source(id, MovedBlock(index), |ui| {
            egui::Frame::default()
                .fill(chip_fill(block, accent, is_light))
                .stroke(egui::Stroke::new(1.0, chip_stroke(block, accent, is_light)))
                .corner_radius(6u8)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(chip_text(t, block));
                        ui.add_space(8.0);

                        // The divider is what stops the × reading as part of the format.
                        let (line, _) =
                            ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            line,
                            0,
                            chip_stroke(block, accent, is_light).gamma_multiply(0.7),
                        );

                        // Room for the remove control, which is drawn over this space afterwards:
                        // a real button here would be inside the drag source and would lose its
                        // clicks to it.
                        let (slot, _) = ui.allocate_exact_size(
                            egui::vec2(REMOVE_WIDTH, 24.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().text(
                            slot.center(),
                            egui::Align2::CENTER_CENTER,
                            "×",
                            egui::TextStyle::Body.resolve(ui.style()),
                            danger,
                        );
                    });
                });
        })
        .response;

    let rect = dragged.rect;

    // Registered last, so it sits on top of the drag source and takes the clicks that land on it.
    let remove_rect = egui::Rect::from_min_max(
        egui::pos2(rect.right() - REMOVE_WIDTH, rect.top()),
        rect.max,
    );
    let remove = ui.interact(remove_rect, id.with("remove"), egui::Sense::click());
    super::controls::focus_ring(ui, &remove, f32::from(super::controls::RADIUS_CONTROL));
    if remove.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if remove.on_hover_text(t.blocks_remove_tip).clicked() {
        removed = true;
    }

    (removed, rect)
}

/// One block in the palette: draggable onto the row, and clickable as the simpler way to do the
/// same thing. Dragging is what was asked for; clicking is what most people try first.
///
/// `dnd_drag_source` is not used here even though it looks like the obvious fit: it senses dragging
/// only, so the block would never report a click and the simpler gesture would silently do nothing.
/// One interaction that senses both is registered instead — the same approach the expansion rows
/// use, and for the same reason.
fn palette_block(
    ui: &mut egui::Ui,
    t: &'static Strings,
    block: Block,
    accent: egui::Color32,
    current: &[Block],
    salt: usize,
) -> Option<Vec<Block>> {
    let id = egui::Id::new("palette_block").with(salt);

    // Always drawn in place, so picking one up never makes the palette reflow under the pointer.
    let placed = ui.scope(|ui| chip(ui, t, block, accent)).response.rect;
    let response = ui.interact(placed, id, egui::Sense::click_and_drag());
    super::controls::focus_ring(ui, &response, f32::from(super::controls::RADIUS_CONTROL));

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if response.dragged() {
        egui::DragAndDrop::set_payload(ui.ctx(), block);
        // A copy follows the pointer, so it is obvious something is being carried.
        if let Some(pointer) = ui.ctx().pointer_interact_pos() {
            egui::Area::new(id.with("carried"))
                .order(egui::Order::Tooltip)
                .fixed_pos(pointer + egui::vec2(10.0, 10.0))
                .show(ui.ctx(), |ui| {
                    chip(ui, t, block, accent);
                });
        }
    }

    if response.clicked() {
        let mut with = current.to_vec();
        with.push(block);
        return Some(with);
    }
    None
}

/// Value blocks carry a wash of the accent so they read as "something gets filled in here";
/// separators stay neutral, because a separator is exactly the character shown and nothing more.
fn chip_fill(block: Block, accent: egui::Color32, is_light: bool) -> egui::Color32 {
    if block.is_separator() {
        crate::app::win_control(is_light)
    } else {
        crate::app::mix(
            crate::app::win_control(is_light),
            accent,
            if is_light { 0.16 } else { 0.26 },
        )
    }
}

fn chip_stroke(block: Block, accent: egui::Color32, is_light: bool) -> egui::Color32 {
    if block.is_separator() {
        crate::app::line_strong(is_light)
    } else {
        accent
    }
}

fn chip_text(t: &'static Strings, block: Block) -> egui::RichText {
    let label = block.label(t);
    if block.is_separator() {
        egui::RichText::new(label).monospace()
    } else {
        egui::RichText::new(label)
    }
}

/// Draws one block.
fn chip(ui: &mut egui::Ui, t: &'static Strings, block: Block, accent: egui::Color32) {
    let is_light = !ui.visuals().dark_mode;
    egui::Frame::default()
        .fill(chip_fill(block, accent, is_light))
        .stroke(egui::Stroke::new(1.0, chip_stroke(block, accent, is_light)))
        .corner_radius(6u8)
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(chip_text(t, block));
        });
}
