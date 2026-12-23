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

//! What the expansion will write, on a card of its own, where its questions can be tried out.

use super::blanks::bubble_popup;
use super::*;

/// The answers typed into the preview: each blank's name, the value it started with, and what is
/// in it now.
fn preview_answers_key() -> egui::Id {
    egui::Id::new("editor-preview-answers")
}

/// The preview's answers for `spec`, each kept under its blank's name, and following the value the
/// blank starts with until somebody types over it.
fn preview_answers(ctx: &egui::Context, spec: &FormSpec) -> Vec<String> {
    let kept: Vec<(String, String, String)> = ctx.data(|d| d.get_temp(preview_answers_key())).unwrap_or_default();
    spec.fields
        .iter()
        .map(|field| {
            let initial = field.initial();
            match kept.iter().find(|(name, ..)| *name == field.name) {
                Some((_, was, answer)) if answer != was => answer.clone(),
                _ => initial,
            }
        })
        .collect()
}

fn keep_preview_answers(ctx: &egui::Context, spec: &FormSpec, answers: &[String]) {
    let kept: Vec<(String, String, String)> = spec
        .fields
        .iter()
        .zip(answers)
        .map(|(field, answer)| (field.name.clone(), field.initial(), answer.clone()))
        .collect();
    ctx.data_mut(|d| d.insert_temp(preview_answers_key(), kept));
}

/// What the expansion will actually produce, on a card of its own beside the form.
///
/// Everything to the left is the expansion being made; this card only shows it, so it is drawn as
/// something else: a raised card, like the one beside the list, headed «Vista previa» with the
/// trigger said in a sentence, and holding nothing to count or tune. For a date it is the only place
/// the result can be seen at all — nobody reads `%-d de %B de %Y` and sees a date. The sample comes
/// from [`crate::datefmt`], which is the code that runs when the expansion is used, so what is on
/// screen is what will be written.
///
/// A text with questions can be tried out right in it: each answer is clicked, an option to the next
/// one and a typed answer to a box where another is typed. None of it is kept.
pub(super) fn preview_pair(ui: &mut egui::Ui, state: &AppState, edit: &EditState, max_height: f32, is_light: bool) {
    let trigger = edit.trigger();
    let shown = edit.as_spec(&edit.replace);
    let spec = (!shown.fields.is_empty()).then(|| shown.clone());
    let mut answers = spec.as_ref().map(|spec| preview_answers(ui.ctx(), spec));
    let result = &edit.replace;
    let quiet = crate::app::secondary_text(is_light);

    controls::section_frame(is_light).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = controls::GAP;
            crate::ui::glyphs::show(ui, Glyph::View, crate::ui::glyphs::SIZE, quiet);
            ui.label(controls::h3(studio::text(state, "Vista previa", "Preview", "Preview", "पूर्वावलोकन")));
        });
        ui.add_space(controls::GAP_TIGHT);
        // The trigger in the sentence, in the accent the way a trigger is always written.
        let body = egui::TextStyle::Body.resolve(ui.style());
        let mut job = egui::text::LayoutJob::default();
        if trigger.is_empty() {
            let said = studio::text(
                state,
                "Así quedará tu texto.",
                "How your text will look.",
                "Ganito lalabas ang teksto mo.",
                "आपका टेक्स्ट ऐसा दिखेगा।",
            );
            job.append(said, 0.0, egui::TextFormat::simple(body.clone(), quiet));
        } else {
            let said = studio::text(
                state,
                "Así quedará al escribir {trigger}.",
                "How it looks when you type {trigger}.",
                "Ganito ito lalabas kapag tinype mo ang {trigger}.",
                "{trigger} लिखने पर ऐसा दिखेगा।",
            );
            let (before, after) = said.split_once("{trigger}").unwrap_or((said, ""));
            job.append(before, 0.0, egui::TextFormat::simple(body.clone(), quiet));
            job.append(&trigger, 0.0, controls::trigger_format(ui, &body, crate::app::accent(ui.visuals())));
            job.append(after, 0.0, egui::TextFormat::simple(body.clone(), quiet));
        }
        ui.add(egui::Label::new(job).wrap().selectable(false));
        ui.add_space(controls::GAP_ROW);

        controls::inset_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Rounded down to whole lines, so the box never shows the top half of a line of text.
            let line = ui.text_style_height(&egui::TextStyle::Body);
            let cap = (max_height / line).floor().max(3.0) * line;
            egui::ScrollArea::vertical()
                .id_salt("editor-preview")
                .max_height(cap)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if result.is_empty() {
                        ui.label(controls::muted(
                            studio::text(
                                state,
                                "Tu texto aparecerá aquí",
                                "Your text will appear here",
                                "Lalabas ang teksto mo rito",
                                "आपका टेक्स्ट यहाँ दिखेगा",
                            ),
                            is_light,
                        ));
                    } else {
                        // The same job the form window draws, so the date reads as today's, just
                        // as it will once typed.
                        let mut none = Vec::new();
                        let answers = answers.as_mut().unwrap_or(&mut none);
                        try_answers(ui, &shown, answers, is_light);
                    }
                });
        });

        // Said out loud because the preview shows *today*, and a date expansion that wrote today's
        // date for ever would be a bug rather than a feature.
        if edit.replace.trim() == format!("{{{{{}}}}}", edit.date.name) {
            ui.add_space(controls::GAP);
            ui.label(controls::small_muted(
                studio::text(
                    state,
                    "La fecha se calcula cada vez que escribes el activador.",
                    "The date is worked out each time you type the trigger.",
                    "Kinakalkula ang petsa sa tuwing ita-type mo ang trigger.",
                    "हर बार ट्रिगर लिखने पर दिनांक की गणना होती है।",
                ),
                is_light,
            ));
        }

        if let (Some(spec), Some(answers)) = (&spec, &answers) {
            ui.add_space(controls::GAP);
            ui.label(controls::small_muted(
                studio::text(
                    state,
                    "Haz clic en una respuesta para probar otra",
                    "Click an answer to try another",
                    "I-click ang isang sagot para sumubok ng iba",
                    "दूसरा आज़माने के लिए किसी जवाब पर क्लिक करें",
                ),
                is_light,
            ));
            keep_preview_answers(ui.ctx(), spec, answers);
        }
    });
}

fn preview_typing_key() -> egui::Id {
    egui::Id::new("editor-preview-typing")
}

/// Whether the box for another answer is open. Like a pill's bubble, it answers its own Esc.
pub(super) fn answer_is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<(String, u64)>(preview_typing_key())).is_some()
}

/// Lets go of what was tried out on the last expansion edited.
pub(super) fn forget_answers(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<Vec<(String, String, String)>>(preview_answers_key());
        d.remove::<(String, u64)>(preview_typing_key());
    });
}

/// The preview's text with each answer in the accent and ready to be clicked: an option gives way
/// to the next one, a typed answer opens a box beside it to type another. The answer under the
/// pointer, or being typed, wears the same pill as the markers in the text box.
fn try_answers(ui: &mut egui::Ui, spec: &FormSpec, answers: &mut [String], is_light: bool) {
    let ctx = ui.ctx().clone();
    let (job, spans) = crate::ui::form_view::result_job_with_answers(ui, spec, answers, ui.available_width());
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::click());
    let typing = ctx
        .data(|d| d.get_temp::<(String, u64)>(preview_typing_key()))
        .and_then(|(name, opened)| spec.fields.iter().position(|f| f.name == name).map(|i| (i, opened)));
    let hover = response.hover_pos();
    let fill = controls::pill_fill(ui.visuals(), is_light);
    // An answer has no brackets to lend its pill an edge, so the pill reaches a little past it.
    let edge = egui::vec2(3.0, 0.0);
    let mut over = None;
    let mut typing_at = None;
    for (chars, index) in &spans {
        let rects: Vec<egui::Rect> = controls::pill_rects(&galley, rect.min, chars).iter().map(|r| r.expand2(edge)).collect();
        let hovered = hover.is_some_and(|p| rects.iter().any(|r| r.contains(p)));
        let is_typed = typing.is_some_and(|(i, _)| i == *index);
        if hovered || is_typed {
            for r in &rects {
                let r = r.shrink2(egui::vec2(0.0, 1.0));
                ui.painter().rect_filled(r, r.height() * 0.5, fill);
            }
        }
        if hovered && over.is_none() {
            over = Some(*index);
        }
        if is_typed && typing_at.is_none() {
            typing_at = rects.first().copied();
        }
    }
    ui.painter().galley(rect.min, galley, ui.visuals().text_color());
    if over.is_some() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let frame = ctx.cumulative_frame_nr();
    let mut open = typing;
    if let Some(index) = over.filter(|_| response.clicked()) {
        let field = &spec.fields[index];
        if field.kind == FieldKind::Choice && !field.options.is_empty() {
            let now = field.options.iter().position(|o| *o == answers[index]);
            let next = now.map_or(0, |i| (i + 1) % field.options.len());
            answers[index] = field.options[next].clone();
            open = None;
        } else if typing.is_some_and(|(i, _)| i == index) {
            open = None;
        } else {
            open = Some((index, frame));
            typing_at = None;
        }
        ctx.request_repaint();
    }

    // The box for a typed answer, under it, for as long as nothing is clicked away from it.
    if let (Some((index, opened)), Some(anchor)) = (open, typing_at) {
        let id = egui::Id::new("editor-preview-answer");
        let shown = bubble_popup(ui, id.with("popup"), anchor)
            .show(|ui| {
                ui.set_width(BUBBLE_MIN_WIDTH);
                let field = &spec.fields[index];
                let answer = &mut answers[index];
                let box_ = if field.kind == FieldKind::Long {
                    controls::multiline_field(answer).desired_rows(2)
                } else {
                    controls::text_field(answer)
                };
                let typed = ui.add(box_.id(id).desired_width(f32::INFINITY));
                if opened == frame {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
                if typed.changed() {
                    ctx.request_repaint();
                }
                field.kind != FieldKind::Long && typed.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter))
            });
        let away = frame > opened
            && ctx.input(|i| i.pointer.any_click())
            && shown.as_ref().is_some_and(|s| !s.response.contains_pointer());
        let done = shown.as_ref().is_some_and(|s| s.inner || s.response.should_close());
        let name = spec.fields[index].name.clone();
        ctx.data_mut(|d| {
            if away || done {
                d.remove::<(String, u64)>(preview_typing_key());
            } else {
                d.insert_temp(preview_typing_key(), (name, opened));
            }
        });
    } else if open.is_none() {
        ctx.data_mut(|d| d.remove::<(String, u64)>(preview_typing_key()));
    } else if let Some((index, opened)) = open {
        // Opened this frame: its anchor is found on the next one.
        let name = spec.fields[index].name.clone();
        ctx.data_mut(|d| d.insert_temp(preview_typing_key(), (name, opened)));
        ctx.request_repaint();
    }
}
