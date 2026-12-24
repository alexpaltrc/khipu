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

//! How the date in an expansion is written: the four formats, each beside the date it gives right
//! now, and the way into building a fifth ([`crate::ui::date_blocks`]).

use super::*;

/// How a worked example of a date is drawn: monospaced so it reads as literal output rather than as
/// prose, and muted so it supports the option it sits beside instead of competing with it.
fn sample_text(sample: &str) -> egui::RichText {
    egui::RichText::new(sample).monospace().weak()
}

/// Where the worked examples start, measured from the left edge of the option list.
///
/// The five options and their samples read as two columns, the way the trigger and its preview do
/// in the main list: every example begins on the same invisible line, so the eye compares four
/// dates instead of hunting for each one at a different indent.
///
/// This is not a constant, because the labels are translated — "Fecha y hora en UTC (ISO 8601)" is
/// a different width in each of the four languages, and a number picked for Spanish would either
/// crowd Hindi or waste half the row in English. It is the widest label plus the fixed chrome a
/// radio button puts around its text, and that chrome is *learned from a real one* (see
/// [`date_option`]) rather than reconstructed from egui's internal spacing, so a future change to
/// that spacing cannot quietly break the alignment.
fn option_column(ui: &egui::Ui, labels: &[&str]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widest = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let chrome = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(radio_chrome_id()))
        .unwrap_or(48.0);
    widest + chrome + SAMPLE_GUTTER
}

/// The clear space between the longest option and where the examples begin.
///
/// Wider than the ordinary gap between two widgets, and deliberately so: this is the seam between
/// two columns, not the join between two things on one line. At a single gap the longest option and
/// its example touched, and the whole point of the alignment — four results read as a list — was
/// lost on the row that needed it most.
const SAMPLE_GUTTER: f32 = 30.0;

fn radio_chrome_id() -> egui::Id {
    egui::Id::new("radio_chrome")
}

/// One row of the date picker: the option, then the date it would produce right now, the latter
/// pushed out to `column` so all of them line up.
///
/// `sample` is optional because "Personalizado" has nothing to show until it is selected and has
/// blocks in it.
///
/// Returns `true` on the frame the option is clicked.
fn date_option(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    sample: Option<String>,
    column: f32,
) -> bool {
    let mut clicked = false;
    let stack_sample = sample.as_ref().is_some_and(|s| {
        let width = ui.painter().layout_no_wrap(s.clone(),egui::TextStyle::Monospace.resolve(ui.style()),egui::Color32::PLACEHOLDER).size().x;
        column + width > ui.available_width()
    });
    ui.horizontal(|ui| {
        let placed = ui.radio(selected, label);
        clicked = placed.clicked();

        // What a radio button adds around its own text — the circle, the gap, the padding. Taken
        // from one that has actually been laid out, and remembered, so the next frame can size the
        // column before drawing anything.
        //
        // Measured once and then left alone. It is the same number for every row and every frame —
        // it comes from the style, not the text — so re-deriving it meant laying every label out a
        // second time, five extra text layouts per frame, to arrive at the number already stored.
        if ui.ctx().data(|d| d.get_temp::<f32>(radio_chrome_id())).is_none() {
            let font = egui::TextStyle::Button.resolve(ui.style());
            let text_width = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font, egui::Color32::PLACEHOLDER)
                .size()
                .x;
            let chrome = placed.rect.width() - text_width;
            if chrome > 0.0 {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(radio_chrome_id(), chrome));
            }
        }

        if let Some(sample) = sample.as_ref().filter(|_| !stack_sample) {
            let padding = column - placed.rect.width() - ui.spacing().item_spacing.x;
            if padding > 0.0 {
                ui.add_space(padding);
            }
            // On the option's baseline rather than centred beside it. See [`controls::baseline`].
            let drop = controls::baseline_drop(ui, egui::RichText::new("x"), egui::RichText::new("x").monospace());
            let line = egui::WidgetText::from(sample_text(sample)).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            let (rect, _) = ui.allocate_exact_size(egui::vec2(line.size().x, placed.rect.height()), egui::Sense::hover());
            let top = rect.center().y - line.size().y * 0.5 + drop;
            ui.painter().galley(egui::pos2(rect.left(), top), line, ui.visuals().weak_text_color());
        }
    });
    if let Some(sample) = sample.as_ref().filter(|_| stack_sample) {
        ui.indent(egui::Id::new(label).with("sample"),|ui| { ui.add(egui::Label::new(sample_text(sample)).wrap()); });
    }
    clicked
}

/// The month a format spells out in words has to be spelled out in *some* language, and this is
/// where that is chosen.
///
/// It appears in two places — under the presets that write a month out, and inside the block
/// builder as soon as a "Mes (nombre)" block is in the row — so it lives in one function. The
/// alternative, one control at the foot of the form serving both, is what it used to be: for a
/// custom format it ended up below two palettes, nowhere near the block that needed it, and read
/// as missing entirely.
pub fn month_language(ui: &mut egui::Ui, t: &'static Strings, month_lang: &mut Lang) {
    field_label(ui, t.month_language_label);
    // Each language written in its own script, exactly as in the interface's own language picker
    // in Settings — and in the same control, so the two are recognisably the same question asked
    // twice rather than two different-looking widgets.
    let labels: Vec<&str> = Lang::ALL
        .iter()
        .map(|lang| crate::fonts::lang_label(ui.ctx(), *lang))
        .collect();
    let selected = Lang::ALL.iter().position(|l| l == month_lang);
    if let Some(picked) = controls::segmented(ui, "month_lang", &labels, selected) {
        *month_lang = Lang::ALL[picked];
    }
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(t.month_language_hint)
            .small()
            .color(crate::app::text_tertiary(!ui.visuals().dark_mode)),
    );
}

/// The caption above a control. Small and in the secondary colour, matching the section headings in
/// Settings and the folder names in the list — one register for "this names what is below it", used
/// everywhere, so the eye learns it once.
fn field_label(ui: &mut egui::Ui, text: &str) {
    let is_light = !ui.visuals().dark_mode;
    ui.label(
        egui::RichText::new(text)
            .strong()
            .color(crate::app::secondary_text(is_light)),
    );
    ui.add_space(4.0);
}

/// The four real formats, the way into building a fifth, and the way out for one the blocks cannot
/// express.
pub(super) fn date_options(
    ui: &mut egui::Ui,
    t: &'static Strings,
    date: &mut DateChoice,
) {
    // Every option carries the date it would produce *right now*, right next to it. That is the
    // whole explanation most people need: you pick the one that looks like what you want, instead
    // of decoding "%B %-d, %Y" to find out.
    let mut labels: Vec<&str> = DatePreset::ALL.iter().map(|p| p.label(t)).collect();
    labels.push(t.preset_custom);
    let column = option_column(ui, &labels);

    for p in DatePreset::ALL {
        if date_option(
            ui,
            date.preset == Some(p),
            p.label(t),
            Some(p.sample(date.month_lang)),
            column,
        ) {
            date.choose(Some(p));
        }
    }

    let custom = date.preset.is_none();
    let sample = custom.then(|| date.custom_sample());
    if date_option(ui, custom, t.preset_custom, sample, column) {
        date.choose(None);
    }

    if date.preset.is_none() {
        ui.indent("custom_date", |ui| {
            // The builder is the whole of it now. The strftime field, the time-zone box and the
            // "Ejemplo: %Y-%m-%d" line that used to sit underneath are gone: they were the old way
            // of doing this, kept as a safety net, and leaving them there just asked people to
            // learn the notation the blocks exist to replace. The time zone is no longer typed
            // either — it follows from whether an "Hora (UTC)" block is in the row.
            match date.blocks() {
                Some(blocks) => {
                    if let Some(rebuilt) = crate::ui::date_blocks::show(ui, t, &blocks, &mut date.month_lang) {
                        date.build_from(&rebuilt);
                    }
                }
                None => {
                    // An imported or hand-edited format the blocks cannot express. Shown rather
                    // than silently rewritten, since rewriting it would lose part of what the
                    // author meant.
                    let is_light = !ui.visuals().dark_mode;
                    ui.label(controls::muted(t.blocks_advanced, is_light));
                    ui.add_space(controls::GAP);
                    ui.horizontal(|ui| {
                        ui.label(controls::field_label(t.format_label));
                        ui.add(controls::text_field(&mut date.custom_format).desired_width(220.0));
                    });
                    // The third place this question has to be asked, and the one it was missing
                    // from. A format the blocks cannot express is the *only* kind that can carry
                    // `%A`, `%b` or `%h`, so this branch is where a written month or weekday is
                    // most likely to turn up — and saving pins a `locale:` for it either way.
                    // Without the picker an imported `%A %-d %B %Y` that named no language quietly
                    // became English, with nothing on screen to say so or to say otherwise.
                    if datefmt::needs_locale(&date.custom_format) {
                        ui.add_space(controls::GAP_SECTION);
                        month_language(ui, t, &mut date.month_lang);
                    }
                }
            }
        });
    }

    // Under the presets, the same question the block builder asks about its own row: a format that
    // writes the month in words has to say which words.
    if date.preset.is_some_and(|p| datefmt::needs_locale(p.format())) {
        ui.add_space(controls::GAP_SECTION);
        month_language(ui, t, &mut date.month_lang);
    }
}
