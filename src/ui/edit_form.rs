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

//! The one form: creating an expansion and editing one, which are the same screen with a different
//! title and a different verb.
//!
//! What is being written, and every rule about it, is [`crate::app::draft`]; here it is only drawn.
//!
//! The date half of the form is a preset picker over [`crate::yaml::presets`] plus, when none of
//! them fits, the block builder in [`crate::ui::date_blocks`]. The month-language control appears
//! wherever a month is actually spelled out, presets and custom alike, because the version that
//! sat at the foot of the form read as missing.
//!
//! ## Two questions, in order
//!
//! Two numbered questions: **¿Qué vas a escribir?** and **¿Qué quieres que aparezca?**. The second
//! is drawn faint while the first is still empty, never locked: the order is a suggestion, and
//! anybody may fill them in any order. A question and the date are a
//! button each under the text, whose right-click menu cuts, copies and pastes.
//! The star, the folder and the name change nothing about what an expansion does, so they are not
//! questions: they wait as quiet buttons at the foot, opposite Guardar. What the expansion will do is shown once,
//! in the preview, and nothing on the form repeats it.
//!
//! ## Leaving is asked about only when there is something to lose
//!
//! The form is copied as it stood when the screen was arrived at. Esc and Cancelar leave at once
//! while the draft still matches that copy, and ask «¿Descartar los cambios?» once it does not.
//!
//! ## Validation is a thing the form knows, not a thing saving discovers
//!
//! [`problem_with`] is worked out once per frame, before anything is drawn, and two places read it:
//! the message beside the field that causes it, and whether Guardar can be pressed at all. Saving
//! is offered only when the form is valid, and this is the only arrangement that makes it
//! actionable, because a button that is dead for a reason printed somewhere else is
//! one nobody can act on. [`crate::app::AppState::save_edit`] still checks for itself: it is reached
//! from Ctrl+S and from tests as well as from this button.

mod blanks;
mod dates;
mod extras;
mod preview;

use crate::app::draft::{problem_text, problem_with, shadowing_pair, DateChoice, EditState, Problem, Tried};
use crate::app::{AppState, View};
use crate::datefmt;
use crate::i18n::{fill, Lang, Strings};
use crate::yaml::form::{self, FieldKind, FormSpec};
use crate::ui::controls::{self, Tone};
use crate::ui::glyphs::Glyph;
use crate::ui::keys;
use crate::ui::studio;
use crate::yaml::presets::DatePreset;

pub use dates::month_language;

use blanks::{replace_id, text_with_blanks, BUBBLE_MIN_WIDTH};
use extras::extras;
use preview::preview_pair;

/// How many lines of the replacement box are visible before it has anything in it.
///
/// It is a floor, not a ceiling: the box grows as the text does and the page scrolls. Six is about
/// an email signature — enough that it does not read as a one-line field, few enough that the
/// preview underneath is still on screen in an ordinary window.
const TEXT_AREA_ROWS: f32 = 6.0;
/// The tallest the preview of the result gets before it scrolls inside itself. Rounded down to a
/// whole number of lines where it is used, so the last line shown is a whole line.
const PREVIEW_MAX_HEIGHT: f32 = 168.0;
/// The widest the form is allowed to get, however wide the window is.
///
/// A replacement box eight hundred points across is not eight hundred points more useful: past a
/// point a line of text stops being comfortable to read, and the two boxes of step 1 start to look
/// like two unrelated things at opposite ends of the screen. Wider windows get margin, not wider
/// boxes.
const FORM_MAX_WIDTH: f32 = 880.0;
/// The preview's column, beside the form in a window wide enough for both. Standing apart and
/// still while the form scrolls, it reads as something to look at, not one more thing to fill in.
const SIDE_WIDTH: f32 = 300.0;
/// The narrowest the form gets to make room for that column. Any narrower and the preview goes back
/// under the text, where it was.
const SIDE_FORM_MIN: f32 = 520.0;
/// Between the parts of the form. With no card around each, the space is what tells them
/// apart, so it is wider than the gap between two things inside one part.
const PART_GAP: f32 = 28.0;
/// Width of the prefix box. Wide enough for the longest suggestion ("//") with the field padding
/// around it, and no wider — the prefix is one or two symbols, not a sentence.
const PREFIX_FIELD_WIDTH: f32 = 72.0;

// --- The screen ---------------------------------------------------------------------------------

/// The form as it stood when the screen was arrived at, kept to tell a draft that has been touched
/// from one that has not. Only a touched one is worth a question on the way out.
fn original_key() -> egui::Id {
    egui::Id::new("editor-original")
}

/// The frame the form was last drawn on, so arriving at it can be told apart from staying on it.
fn seen_key() -> egui::Id {
    egui::Id::new("editor-seen")
}

/// Set while «¿Descartar los cambios?» is on screen.
fn confirm_discard_key() -> egui::Id {
    egui::Id::new("editor-confirm-discard")
}

fn word_field_id() -> egui::Id {
    egui::Id::new("edit-word-field")
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let View::Edit(edit) = &state.view else {
        return;
    };
    let mut edit = edit.clone();
    let t = state.t();
    let lang = state.settings.lang;
    let is_light = !ui.visuals().dark_mode;
    let ctx = ui.ctx().clone();
    // Read before anything here draws a popup: the folder list closes itself on this frame's Esc,
    // and that Esc must not also close the form behind it.
    let popup_was_open = egui::Popup::is_any_open(&ctx);
    // A pill's bubble and the preview's box answer their own Esc, like the discard question.
    let bubble_open = blanks::bubble_is_open(&ctx) || preview::answer_is_open(&ctx);

    let frame = ctx.cumulative_frame_nr();
    let arriving = ctx
        .data(|d| d.get_temp::<u64>(seen_key()))
        .is_none_or(|last| last + 1 < frame);
    ctx.data_mut(|d| d.insert_temp(seen_key(), frame));
    if arriving {
        ctx.data_mut(|d| {
            d.insert_temp(original_key(), edit.clone());
            d.remove::<bool>(confirm_discard_key());
            d.remove::<bool>(step_touched_key(2));
        });
        blanks::forget_bubble(&ctx);
        preview::forget_answers(&ctx);
        // A new expansion starts at its word: the box that has the caret is the first step, and
        // nobody has to be told where to begin.
        // One that already has its word and nothing to say (Enter on a search that found nothing)
        // starts at the text instead.
        if edit.editing_index.is_none() && !edit.word.is_empty() && edit.replace.is_empty() {
            ctx.memory_mut(|m| m.request_focus(replace_id()));
        } else if edit.editing_index.is_none() {
            ctx.memory_mut(|m| m.request_focus(word_field_id()));
            // A word Khipu guessed (Ctrl+V on the list) arrives selected: typing replaces it.
            if !edit.word.is_empty() {
                let mut word_box = egui::text_edit::TextEditState::default();
                word_box.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(edit.word.chars().count()),
                )));
                word_box.store(&ctx, word_field_id());
            }
        }
    }
    let dirty = ctx
        .data(|d| d.get_temp::<EditState>(original_key()))
        .is_none_or(|original| original != edit);
    let confirming = ctx.data(|d| d.get_temp::<bool>(confirm_discard_key())).unwrap_or(false);

    // Worked out before a single widget is drawn, so that the message inside the form and the state
    // of the button at the foot are one answer rather than two that agree most of the time. Both
    // describe the form as the frame found it; a keystroke arriving this frame is answered on the
    // next one, which `show_form` asks for as soon as anything changes.
    let problem = problem_with(state, &edit);
    let can_save = problem.is_none();

    let mut save = false;
    let mut cancel = false;
    let mut delete = false;

    // The title, centred like the library's, above everything that scrolls.
    egui::Panel::top("editor-title")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::default().inner_margin(egui::Margin {
            left: 0,
            right: 0,
            top: 0,
            bottom: controls::GAP_SECTION as i8,
        }))
        .show(ui, |ui| {
            let title = if edit.editing_index.is_none() {
                t.edit_title_new
            } else {
                t.edit_title_existing
            };
            ui.set_min_height(controls::FIELD_HEIGHT);
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(controls::h1(title)).wrap());
            });
        });

    // The actions get a strip of their own at the foot of the window, in the same place whatever
    // the form's height: a form long enough to scroll must not be able to scroll its own Guardar
    // out of reach.
    egui::Panel::bottom("editor-actions")
        .resizable(false)
        .frame(egui::Frame::default().inner_margin(egui::Margin {
            left: 0,
            right: 0,
            top: controls::GAP_SECTION as i8,
            bottom: 2,
        }))
        .show(ui, |ui| {
            // Rule and buttons both keep to the form's own width, preview and all, so the strip
            // reads as the foot of the form rather than of the window.
            let full = ui.available_width();
            let (margin, span, _) = columns(full);
            // The rule sits on the panel's own top edge, which is the inner margin above where the
            // content begins — it separates the strip from the form, so it cannot be inside it.
            let edge = ui.max_rect();
            ui.painter().hline(
                (edge.left() + margin)..=(edge.left() + margin + span),
                edge.top() - controls::GAP_SECTION,
                egui::Stroke::new(1.0, crate::app::hairline(is_light)),
            );
            ui.horizontal(|ui| {
                ui.set_max_width(full - margin);
                ui.add_space(margin);
                ui.spacing_mut().item_spacing.x = controls::GAP_ROW;
                let gap = controls::GAP_ROW;
                // The buttons on the right are measured first, so the folder and the name on the
                // left know how much of the strip they may take.
                let mut right = controls::button_width(ui, t.save) + gap + controls::button_width(ui, t.cancel);
                if edit.editing_index.is_some() {
                    right += controls::GAP_SECTION + gap + controls::button_width(ui, t.delete);
                }
                let room = span - right - controls::FIELD_HEIGHT - 2.0 * gap - controls::GAP_SECTION;
                extras(ui, state, &mut edit, room.max(controls::FIELD_HEIGHT * 2.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let saving = controls::button(ui, t.save, Tone::Primary, can_save);
                    save = match &problem {
                        // Says why it cannot be pressed at the moment somebody tries to press it,
                        // which is a different moment from reading the form.
                        Some(problem) => saving.on_disabled_hover_text(problem_text(state, t, problem)),
                        None => saving.on_hover_text(keys::tip(t.save, keys::SAVE, lang)),
                    }
                    .clicked();
                    cancel = controls::button(ui, t.cancel, Tone::Normal, true)
                        .on_hover_text(keys::tip(t.cancel, keys::BACK, lang))
                        .clicked();
                    if edit.editing_index.is_some() {
                        // Set apart from Guardar: it is the one action here that cannot be taken
                        // back from this screen.
                        ui.add_space(controls::GAP_SECTION);
                        delete = controls::button(ui, t.delete, Tone::Danger, true)
                            .on_hover_text(t.delete_tip)
                            .clicked();
                    }
                });
            });
        });

    let body = ui.available_rect_before_wrap();
    let (margin, span, side) = columns(body.width());
    let width = side.map_or(span, |side| span - side - PART_GAP);
    // With the preview beside it, the form scrolls in a column of its own, scroll bar and all.
    let form_rect = match side {
        Some(_) => egui::Rect::from_min_max(body.min, egui::pos2(body.left() + margin + width, body.bottom())),
        None => body,
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(form_rect), |ui| {
        controls::page_scroll(ui, "editor-body", |ui| {
            ui.horizontal(|ui| {
                // The margin is the whole point of the horizontal, so nothing else may add to it.
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(margin);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    show_form(ui, state, edit, problem.as_ref(), side.is_none(), is_light);
                });
            });
        });
    });
    // After the form, which is where the word changes; the foot shows the folder on the next frame.
    if let View::Edit(edit) = &mut state.view
        && edit.guess_folder(&state.settings)
    {
        ctx.request_repaint();
    }
    // Drawn after the form, so it already shows this frame's keystroke.
    if let (Some(side), View::Edit(edit)) = (side, &state.view) {
        let column = egui::Rect::from_min_size(
            egui::pos2(form_rect.right() + PART_GAP, body.top()),
            egui::vec2(side, body.height()),
        );
        let edit = edit.clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
            // What the card holds around the box: its padding, the heading and the sentence under it.
            let around = 150.0;
            // A form's blanks follow the box, and may run past the window: they scroll, in a column
            // of their own like the form's.
            egui::ScrollArea::vertical().id_salt("editor-side").auto_shrink([false, true]).show(ui, |ui| {
                preview_pair(ui, state, &edit, (column.height() - around).max(PREVIEW_MAX_HEIGHT), is_light);
            });
        });
    }

    // Read on every frame so the key never falls through to another screen, and acted on only when
    // the button beside it could have been pressed: the shortcut is the button, not a way past it.
    // Not under a dialog either: under «Eliminar expansión» it saved the form and left the question
    // asking about a trigger that, renamed, no longer existed.
    let dialog_up = confirming || state.pending_confirm.is_some();
    let ctrl_s = keys::pressed(&ctx, keys::SAVE);
    save |= ctrl_s && can_save && !dialog_up;

    // Esc is Cancelar. Not while a list or a bubble is open over the form — that Esc closes it —
    // nor while a dialog is up, which answers its own Esc.
    let blocked = popup_was_open || bubble_open || dialog_up;
    if !blocked && keys::pressed(&ctx, keys::BACK) {
        cancel = true;
    }

    // Leaving a form that has been written in is asked about; leaving one that has not is not.
    // A question every time would teach people to answer it without reading.
    let mut leave = false;
    if cancel {
        if dirty {
            ctx.data_mut(|d| d.insert_temp(confirm_discard_key(), true));
        } else {
            leave = true;
        }
    }
    if confirming && discard_dialog(&ctx, state) {
        leave = true;
    }

    if let View::Edit(edit) = &state.view {
        let edit = edit.clone();
        if save {
            let trigger = edit.trigger();
            state.save_edit(&edit);
            // Only on the way out. A refused save leaves the form open with its banner, and the
            // library has nothing to point at.
            if matches!(state.view, View::List) {
                super::list_view::mark_saved(&ctx, &trigger);
            }
        } else if leave {
            ctx.data_mut(|d| d.remove::<bool>(confirm_discard_key()));
            state.view = View::List;
        } else if delete
            && let Some(index) = edit.editing_index
        {
            state.request_delete(index);
        }
    }
}

/// Where the form goes in a body `full` wide: its left margin, the width of the form and the
/// preview beside it, and the preview's width when the window has room for it. Both are centred
/// as one block, the way the form alone was.
fn columns(full: f32) -> (f32, f32, Option<f32>) {
    let side = (full >= SIDE_FORM_MIN + PART_GAP + SIDE_WIDTH).then_some(SIDE_WIDTH);
    let span = match side {
        Some(side) => (full - PART_GAP - side).min(FORM_MAX_WIDTH) + PART_GAP + side,
        None => full.min(FORM_MAX_WIDTH),
    };
    (((full - span) * 0.5).max(0.0), span, side)
}

/// «¿Descartar los cambios?» Returns true once the answer is to throw them away; answering the
/// other way, pressing Esc or clicking beside the dialog puts the form back as it was.
fn discard_dialog(ctx: &egui::Context, state: &AppState) -> bool {
    let mut discard = false;
    let mut stay = false;
    let modal = controls::dialog(ctx, "editor-discard").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 380.0));
        ui.label(controls::h3(studio::text(
            state,
            "¿Descartar los cambios?",
            "Discard your changes?",
            "Itapon ang mga pagbabago?",
            "बदलाव छोड़ दें?",
        )));
        ui.add_space(controls::GAP);
        ui.add(
            egui::Label::new(controls::muted(
                studio::text(
                    state,
                    "Lo que escribiste en este formulario no se guardará.",
                    "What you wrote in this form will not be saved.",
                    "Hindi mase-save ang isinulat mo sa form na ito.",
                    "इस फ़ॉर्म में जो लिखा है वह सहेजा नहीं जाएगा।",
                ),
                is_light,
            ))
            .wrap(),
        );
        ui.add_space(controls::GAP_STACK);
        controls::dialog_buttons(ui, |ui| {
            let keep = studio::text(
                state,
                "Seguir editando",
                "Keep editing",
                "Ituloy ang pag-edit",
                "संपादन जारी रखें",
            );
            if controls::button(ui, keep, Tone::Primary, true).clicked() {
                stay = true;
            }
            let drop = studio::text(state, "Descartar", "Discard", "Itapon", "छोड़ें");
            if controls::button(ui, drop, Tone::Danger, true).clicked() {
                discard = true;
            }
        });
    });
    if modal.should_close() || stay {
        ctx.data_mut(|d| d.remove::<bool>(confirm_discard_key()));
    }
    discard
}

/// The disc a step's number sits in, and how far the step's contents stand in from the left so
/// they start under its question rather than under its number.
const STEP_DOT: f32 = 26.0;
const STEP_INDENT: f32 = STEP_DOT + controls::GAP_WIDE;
/// How faint a step is while the one before it is still empty. Faint enough to read as «later»,
/// not so faint that it reads as switched off: it can still be filled in.
const STEP_FAINT: f32 = 0.45;

/// A step's number in its disc and its question beside it.
fn step_heading(ui: &mut egui::Ui, number: usize, question: &str) {
    let (fill, ink) = crate::app::accent_fill(ui.visuals());
    let mut job = egui::text::LayoutJob::default();
    controls::h3(question).append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
    job.wrap.max_width = (ui.available_width() - STEP_INDENT).max(1.0);
    let galley = ui.painter().layout_job(job);
    // The disc is centred on the question's first line, and a question that wraps hangs below it.
    let first = galley.rows.first().map_or(galley.size().y, |row| row.height());
    let line = first.max(STEP_DOT);
    let height = galley.size().y + (line - first);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    // Its own id rather than the next automatic one, which the faint scope around it can share with
    // the step before.
    let response = ui.interact(rect, egui::Id::new(("editor-step-heading", number)), egui::Sense::hover());
    let center = egui::pos2(rect.left() + STEP_DOT * 0.5, rect.top() + line * 0.5);
    ui.painter().circle_filled(center, STEP_DOT * 0.5, fill);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        number.to_string(),
        egui::TextStyle::Body.resolve(ui.style()),
        ink,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + STEP_INDENT, center.y - first * 0.5),
        galley,
        ui.visuals().text_color(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, question));
}

/// What a step holds, set in under its question, and as faint as the step is.
fn step_body<R>(ui: &mut egui::Ui, opacity: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let spacing = ui.spacing().item_spacing;
    ui.horizontal_top(|ui| {
        // The indent is the whole point of the horizontal, so nothing else may add to it.
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(STEP_INDENT);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = spacing;
            ui.set_width(ui.available_width());
            ui.set_opacity(opacity);
            body(ui)
        })
        .inner
    })
    .inner
}

/// How faint step `number` is this frame: eased between faint and full, so filling in the step
/// before it brings this one up rather than switching it on.
fn step_opacity(ui: &egui::Ui, number: usize, lit: bool) -> f32 {
    let t = ui.ctx().animate_bool_with_time(egui::Id::new(("editor-step-lit", number)), lit, 0.2);
    egui::lerp(STEP_FAINT..=1.0, t)
}

/// Set once someone has clicked into step `number` or moved the focus into it. From then on it is
/// lit whether the step before it is filled or not: a step somebody is working in is not «later».
fn step_touched_key(number: usize) -> egui::Id {
    egui::Id::new(("editor-step-touched", number))
}

/// Whether step `number` has been worked in since the editor opened.
fn step_touched(ui: &egui::Ui, number: usize) -> bool {
    ui.data(|d| d.get_temp::<bool>(step_touched_key(number))).unwrap_or(false)
}

/// Marks step `number` as worked in when a press lands in `area` — its question and all it holds —
/// or the focused widget sits in it, by mouse or by Tab.
fn note_step_touch(ui: &egui::Ui, number: usize, area: egui::Rect) {
    if step_touched(ui, number) {
        return;
    }
    let ctx = ui.ctx();
    let pressed = ctx.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| area.contains(p)));
    let focused = ctx
        .memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|r| area.contains(r.rect.center()));
    if pressed || focused {
        ui.data_mut(|d| d.insert_temp(step_touched_key(number), true));
        ctx.request_repaint();
    }
}

/// What you type: the two boxes that make the trigger, what they add up to, and anything wrong with it.
fn when_you_type(
    ui: &mut egui::Ui,
    state: &AppState,
    edit: &mut EditState,
    problem: Option<&Problem>,
    is_light: bool,
) {
    let t = state.t();
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        // Prefix and word are separate boxes so it is obvious which part is which — and so that
        // "apply this prefix everywhere" has an unambiguous piece to replace.
        //
        // Sized by their own margin rather than by `add_sized`. Handing `add_sized` a taller box
        // only stretches the frame: the text stays pinned to the top with the extra height below
        // it, which is exactly why the words in these two boxes once looked like they had floated
        // upward.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = controls::GAP;
            let prefix = ui.add(
                controls::text_field(&mut edit.prefix)
                    .desired_width(PREFIX_FIELD_WIDTH)
                    .hint_text(t.prefix_field_hint),
            );
            controls::say_as(&prefix, studio::text(state, "Prefijo", "Prefix", "Prefix", "उपसर्ग"));
            let word = ui.add(
                controls::text_field(&mut edit.word)
                    .id(word_field_id())
                    .desired_width(ui.available_width().max(90.0))
                    .hint_text(t.word_field_hint),
            );
            controls::say_as(&word, studio::text(state, "Activador", "Trigger", "Trigger", "ट्रिगर"));
            // Enter is «next question»: on to the text, the way Tab would go.
            if word.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                // The text box takes the focus within this same frame, further down: left in the
                // queue, this Enter would open it with an empty first line.
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                ui.memory_mut(|m| m.request_focus(replace_id()));
            }
        });

        if let Some(problem) = problem.filter(|p| !matches!(p, Problem::EmptyList(_))) {
            ui.add_space(controls::GAP_ROW);
            let message = problem_text(state, t, problem);
            match problem {
                // Not an error. It is the step nobody has taken yet, and a brand new form that
                // opens already scolding in red is telling the user off for arriving.
                Problem::Empty => {
                    ui.label(controls::muted(message, is_light));
                }
                _ => controls::notice(ui, &message, Tone::Danger),
            }
        }

        // Said here, while it is still being typed: the moment to learn that a trigger will wait for
        // a space is the moment it is chosen. A note, not a warning — both expansions work.
        if let Some((short, long)) =
            shadowing_pair(&state.match_file.entries, edit.editing_index, &edit.trigger())
        {
            ui.add_space(controls::GAP_ROW);
            ui.label(
                egui::RichText::new(fill(
                    t.trigger_shadow,
                    &[("short", &short), ("long", &long)],
                ))
                .color(crate::app::secondary_text(is_light)),
            );
        }
    });
}

/// What appears: the text, with its blanks and the date as pills, and what it will actually
/// produce.
fn appears_here(ui: &mut egui::Ui, state: &AppState, edit: &mut EditState, inline_preview: bool, is_light: bool) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        // Out of the draft while it is drawn, so the bubbles can reach the rest of the draft at the
        // same time.
        let mut text = std::mem::take(&mut edit.replace);
        text_with_blanks(ui, state, edit, &mut text, is_light);
        edit.replace = text;

        // Here only when the window has no room for it beside the form.
        if inline_preview {
            ui.add_space(controls::GAP_STACK);
            preview_pair(ui, state, edit, PREVIEW_MAX_HEIGHT, is_light);
        }
    });
}

/// The form itself: two numbered questions — what you type and what appears. The title sits above
/// it, outside the scroll, and the star, the folder and the name wait at the foot.
///
/// It takes `edit` by value and puts it back at the end, which is what lets the parts hold
/// `&mut EditState` without the borrow checker having to reason about `state.view` at the same
/// time. The draft is one thing throughout the frame, and it is written back once.
fn show_form(
    ui: &mut egui::Ui,
    state: &mut AppState,
    mut edit: EditState,
    problem: Option<&Problem>,
    inline_preview: bool,
    is_light: bool,
) {
    let first = studio::text(state, "¿Qué vas a escribir?", "What will you type?", "Ano ang ita-type mo?", "आप क्या लिखेंगे?");
    step_heading(ui, 1, first);
    ui.add_space(controls::GAP_ROW);
    step_body(ui, 1.0, |ui| when_you_type(ui, state, &mut edit, problem, is_light));
    ui.add_space(PART_GAP);

    // Each later step is faint until the one before it has something in it — never locked: the
    // order is a suggestion, and someone who starts with the text is not stopped from doing so.
    let second = studio::text(
        state,
        "¿Qué quieres que aparezca?",
        "What do you want to appear?",
        "Ano ang gusto mong lumabas?",
        "आप क्या दिखाना चाहते हैं?",
    );
    let lit = step_opacity(ui, 2, !edit.word.trim().is_empty() || step_touched(ui, 2));
    let top = ui.cursor().top();
    ui.scope(|ui| {
        ui.set_opacity(lit);
        step_heading(ui, 2, second);
    });
    ui.add_space(controls::GAP_ROW);
    step_body(ui, lit, |ui| appears_here(ui, state, &mut edit, inline_preview, is_light));
    note_step_touch(ui, 2, egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top()));
    ui.add_space(controls::GAP);

    // The draft is its own state, and a change to it has to show up on the next frame rather than
    // whenever something else happens to ask for one.
    if matches!(&state.view, View::Edit(current) if current != &edit) {
        ui.ctx().request_repaint();
    }
    state.view = View::Edit(edit);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window opened at its default size shows the preview beside the form, not under it: that
    /// is what the default is for, and a smaller one would put a newcomer's first expansion in
    /// the cramped layout.
    #[test]
    fn the_default_window_has_room_for_the_preview_beside_the_form() {
        let body = crate::display::DEFAULT_SIZE[0] - 2.0 * f32::from(controls::PAGE_MARGIN);
        assert!(columns(body).2.is_some());
    }
}
