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

//! A form's blanks asked for in Khipu's own design, and the text that results.
//!
//! Two callers share the fields and the preview: the launcher's questions window
//! ([`crate::ui::search_view`]), which a typed trigger or Alt+Space opens, and the editor's
//! «Probar», so what the editor promises is what the window does.
//!
//! **Not here:** reading the form out of the file (`crate::yaml::form`), and anything that saves.
use crate::app::{accent, secondary_text};
use crate::i18n::Lang;
use crate::ui::controls;
use crate::ui::studio::in_lang;
use crate::yaml::form::{FieldKind, FormSpec, Piece};

/// The tallest the preview grows before it scrolls.
const PREVIEW_MAX: f32 = 140.0;

/// What each field holds when the form opens, in the order of [`FormSpec::fields`].
pub fn initial_answers(spec: &FormSpec) -> Vec<String> {
    spec.fields.iter().map(|f| f.initial()).collect()
}

/// The text the form produces with these answers.
pub fn filled(spec: &FormSpec, answers: &[String]) -> String {
    spec.filled(|name| answer_of(spec, answers, name).to_string())
}

fn answer_of<'a>(spec: &FormSpec, answers: &'a [String], name: &str) -> &'a str {
    spec.fields
        .iter()
        .position(|f| f.name == name)
        .and_then(|i| answers.get(i))
        .map_or("", String::as_str)
}

/// A field's name as its label: the first letter raised, the rest as the user wrote it.
fn label(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn field_id(salt: &str, index: usize) -> egui::Id {
    egui::Id::new((salt, "form-field", index))
}

/// One label and one control per field. Enter in a typed answer goes to the next one, and
/// from the last one asks to insert; Ctrl+Enter asks to insert from anywhere. Returns whether
/// the user asked to insert.
pub fn fields(
    ui: &mut egui::Ui,
    salt: &str,
    spec: &FormSpec,
    answers: &mut [String],
    focus_first: bool,
) -> bool {
    let mut submit = ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
    let typed: Vec<usize> = spec
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.kind != FieldKind::Choice)
        .map(|(i, _)| i)
        .collect();
    // Enter hands the focus on a frame late. Handed on at once, the next field took it in the
    // same frame, read that same Enter as its own and let go again: no field focused, nothing
    // looking focused, and the window seemingly stuck.
    let pending = egui::Id::new((salt, "form-focus-next"));
    let next_focus = ui.data_mut(|d| d.remove_temp::<usize>(pending));
    if let Some(next) = next_focus {
        ui.memory_mut(|m| m.request_focus(field_id(salt, next)));
    } else if focus_first {
        if let Some(&first) = typed.first() {
            ui.memory_mut(|m| m.request_focus(field_id(salt, first)));
        }
    }
    for (i, field) in spec.fields.iter().enumerate() {
        if i > 0 {
            ui.add_space(controls::GAP_WIDE);
        }
        ui.label(controls::field_label(label(&field.name)));
        ui.add_space(controls::GAP_TIGHT);
        let answer = &mut answers[i];
        match field.kind {
            // One box for every typed answer, a line tall and growing with what is written: Enter
            // moves on, as in any form, and Shift+Enter starts another line.
            FieldKind::Short | FieldKind::Long => {
                let newline = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter);
                let response = ui.add(
                    controls::multiline_field(answer)
                        .id(field_id(salt, i))
                        .desired_rows(1)
                        .return_key(newline)
                        .desired_width(f32::INFINITY),
                );
                controls::say_as(&response, &label(&field.name));
                let enter = ui.input(|inp| inp.key_pressed(egui::Key::Enter) && !inp.modifiers.shift);
                if response.has_focus() && enter {
                    match typed.iter().find(|&&next| next > i) {
                        Some(&next) => {
                            ui.data_mut(|d| d.insert_temp(pending, next));
                            ui.ctx().request_repaint();
                        }
                        None => submit = true,
                    }
                }
            }
            FieldKind::Choice => choice(ui, salt, i, &label(&field.name), &field.options, answer),
        }
    }
    submit
}

/// A list's options: side by side as segments while they fit, a drop-down when they do not.
fn choice(ui: &mut egui::Ui, salt: &str, index: usize, name: &str, options: &[String], answer: &mut String) {
    let options: Vec<&str> = options.iter().map(|o| o.trim()).filter(|o| !o.is_empty()).collect();
    if options.is_empty() {
        ui.label(controls::muted("—", !ui.visuals().dark_mode));
        return;
    }
    let selected = options.iter().position(|o| *o == answer.as_str());
    if options.len() <= 4 && controls::segmented_natural_width(ui, &options) <= ui.available_width() {
        if let Some(picked) = controls::segmented(ui, (salt, "form-choice", index), &options, selected) {
            *answer = options[picked].to_string();
        }
        return;
    }
    let picker = egui::ComboBox::from_id_salt((salt, "form-combo", index))
        .selected_text(answer.as_str())
        .truncate()
        .width(ui.available_width())
        .icon(controls::dropdown_chevron)
        .show_ui(ui, |ui| {
            for option in &options {
                if controls::dropdown_choice(ui, option, answer.as_str() == *option) {
                    *answer = option.to_string();
                }
            }
        });
    controls::say_as(&picker.response, name);
}

/// The text as it will be inserted: what is fixed in the ordinary ink, each answer in the accent,
/// and a blank still empty shown by its name, faintly. The date is today's, in the accent like an
/// answer.
pub fn result_preview(ui: &mut egui::Ui, spec: &FormSpec, answers: &[String]) {
    controls::inset_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let job = result_job(ui, spec, answers, ui.available_width());
        egui::ScrollArea::vertical()
            .max_height(PREVIEW_MAX)
            .auto_shrink([false, true])
            .show(ui, |ui| ui.label(job));
    });
}

/// The text of [`result_preview`] without its box, `wrap` wide.
pub fn result_job(
    ui: &egui::Ui,
    spec: &FormSpec,
    answers: &[String],
    wrap: f32,
) -> egui::text::LayoutJob {
    result_job_with_answers(ui, spec, answers, wrap).0
}

/// The same text, and where each question's answer sits in it (chars) with the index of its field,
/// so the editor's preview can let each one be clicked to try another.
pub fn result_job_with_answers(
    ui: &egui::Ui,
    spec: &FormSpec,
    answers: &[String],
    wrap: f32,
) -> (egui::text::LayoutJob, Vec<(std::ops::Range<usize>, usize)>) {
    let is_light = !ui.visuals().dark_mode;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let answer_ink = accent(ui.visuals());
    let faint = secondary_text(is_light);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut at = 0;
    let mut piece = |job: &mut egui::text::LayoutJob, text: &str, color: egui::Color32| {
        job.append(text, 0.0, egui::TextFormat::simple(font.clone(), color));
        let start = at;
        at += text.chars().count();
        start..at
    };
    let date = spec.date_text();
    let mut spans = Vec::new();
    for part in spec.pieces() {
        match part {
            Piece::Text(text) => {
                piece(&mut job, text, ink);
            }
            Piece::Blank(name, _) => {
                let chars = match answer_of(spec, answers, name) {
                    "" => piece(&mut job, &label(name), faint),
                    answer => piece(&mut job, answer, answer_ink),
                };
                if let Some(index) = spec.fields.iter().position(|f| f.name == name) {
                    spans.push((chars, index));
                }
            }
            Piece::Date(_) => {
                piece(&mut job, &date, answer_ink);
            }
        }
    }
    (job, spans)
}

/// The words of the window, which has no [`crate::app::AppState`] to ask.
pub fn insert_label(lang: Lang) -> &'static str {
    in_lang(lang, "Insertar", "Insert", "Ilagay", "डालें")
}

pub fn preview_label(lang: Lang) -> &'static str {
    in_lang(lang, "Así quedará", "How it will read", "Ganito ang lalabas", "ऐसा दिखेगा")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::form::FormField;

    #[test]
    fn the_answers_go_where_their_names_were() {
        let spec = FormSpec {
            template: "Hola [[cliente]], [[tono]]. Adiós, [[cliente]].".into(),
            fields: vec![
                FormField { name: "cliente".into(), ..Default::default() },
                FormField {
                    name: "tono".into(),
                    kind: FieldKind::Choice,
                    options: vec!["Formal".into(), "Cercano".into()],
                    ..Default::default()
                },
            ],
            date: None,
        };
        let mut answers = initial_answers(&spec);
        assert_eq!(answers, ["", "Formal"]);
        answers[0] = "Ana".into();
        assert_eq!(filled(&spec, &answers), "Hola Ana, Formal. Adiós, Ana.");
        assert_eq!(label("cliente"), "Cliente");
        assert_eq!(label("ñandú"), "Ñandú");
    }
}
