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
//! `EditState` is the whole form — every field the user can touch — and it lives in
//! `View::Edit`, so a half-written expansion survives switching screens and coming back.
//! `build_match` turns it into the `SimpleMatch` that gets saved, and `new_for_edit` turns a stored
//! one back into a form; those two have to stay each other's inverse, or reopening an expansion
//! shows something the user did not write.
//!
//! The trigger is split into prefix and body for editing and rejoined on save, so changing the
//! global prefix is a change to one setting and not to every trigger in the file.
//!
//! The date half of the form is a preset picker over [`crate::yaml::presets`] plus, when none of
//! them fits, the block builder in [`crate::ui::date_blocks`]. The month-language control appears
//! wherever a month is actually spelled out, presets and custom alike, because the version that
//! sat at the foot of the form read as missing.
//!
//! `shadowing_pair` warns about one relation only — one trigger being a prefix of another — and
//! deliberately does not warn about the pair the prefix box itself produces. Read its own comment
//! before adding a case to it; the matcher (`crates/typing`) makes most pairs that look dangerous safe.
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
mod guess;
mod pills;
mod preview;

use crate::app::{AppState, View};
use crate::datefmt;
use crate::i18n::{fill, Lang, Strings};
use crate::yaml::form::{self, FieldKind, FormField, FormSpec};
use crate::yaml::model::{SimpleMatch, VarEntry};
use crate::ui::controls::{self, Tone};
use crate::ui::glyphs::Glyph;
use crate::ui::keys;
use crate::ui::studio;
use crate::yaml::presets::{build_custom_date_var, month_lang_of, DatePreset};

pub use dates::month_language;
pub use guess::suggest_word;

use blanks::{replace_id, text_with_blanks, BUBBLE_MIN_WIDTH};
use extras::extras;
use preview::preview_pair;

const DATE_VAR_NAME: &str = "fecha";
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

/// How the date a text holds as `{{fecha}}` is written. Kept while its pill is out of the text, so
/// cutting it and putting it back does not lose the format.
#[derive(Debug, Clone, PartialEq)]
pub struct DateChoice {
    /// The name inside its `{{...}}`.
    pub name: String,
    pub preset: Option<DatePreset>,
    pub custom_format: String,
    pub custom_tz: String,
    /// Which language a written-out month or weekday is spelled in, stored in the expansion itself
    /// so it reads the same on every machine it's shared with.
    pub month_lang: Lang,
}

impl Default for DateChoice {
    fn default() -> Self {
        let preset = DatePreset::IsoDateOnly;
        Self {
            name: DATE_VAR_NAME.to_string(),
            preset: Some(preset),
            custom_format: preset.format().to_string(),
            custom_tz: String::new(),
            month_lang: Lang::En,
        }
    }
}

impl DateChoice {
    fn of(var: &VarEntry) -> Self {
        Self {
            name: var.name.clone(),
            preset: DatePreset::detect(var),
            custom_format: var.param_str("format").unwrap_or("").to_string(),
            custom_tz: var.param_str("tz").unwrap_or("").to_string(),
            month_lang: month_lang_of(var),
        }
    }

    /// The `date` variable the file holds.
    fn var(&self) -> VarEntry {
        match self.preset {
            Some(p) => p.build_var(&self.name, self.month_lang),
            None => build_custom_date_var(&self.name, &self.custom_format, Some(&self.custom_tz), self.month_lang),
        }
    }
}

/// Splits a stored trigger into its symbol prefix and the word after it.
///
/// The prefix is the leading run of non-alphanumeric characters, so `"::hola"` becomes
/// `("::", "hola")`. Keeping the two apart is what makes "apply this prefix everywhere" predictable:
/// the prefix is *replaced* rather than something new being stapled on to whatever was already
/// there, no matter whether the old one was one symbol or three.
///
/// A trigger with no letter or digit anywhere in it — `":--"`, `":_"`, `":—"` — is **all word and
/// no prefix**. Nothing in it says where a prefix would end, and calling the whole thing a prefix
/// left it with no word at all: the editor then refused to save it as an empty trigger, which is
/// why `":--" → "—"` could not be created. The prefix operations know the same rule and leave such
/// triggers alone; see [`crate::folders`].
pub fn split_trigger(trigger: &str) -> (String, String) {
    match trigger.char_indices().find(|(_, c)| c.is_alphanumeric()) {
        Some((word_start, _)) => (
            trigger[..word_start].to_string(),
            trigger[word_start..].to_string(),
        ),
        None => (String::new(), trigger.to_string()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditState {
    /// `None` while creating a brand new expansion.
    pub editing_index: Option<usize>,
    /// Held apart from the word so the two can be edited independently; recombined on save.
    pub prefix: String,
    pub word: String,
    /// The text it writes, with its blanks and the date as markers.
    pub replace: String,
    /// What the user calls it, if anything. Written as the library's `label`; empty means no
    /// `label` at all.
    pub name: String,
    /// Optional folder this expansion belongs to. Kept in `settings.json`, never written
    /// into `expansions.yml`.
    pub folder: Option<String>,
    /// Whether the folder is still Khipu's guess from the trigger (see [`crate::folders::guess`]):
    /// true for a new expansion until somebody picks a folder, or opened from one.
    pub guessing: bool,
    pub choosing_new_folder: bool,
    pub new_folder_input: String,
    /// Whether it is a favourite. Ours, like the folder, and saved with Guardar like the rest of
    /// the form: a star changed here and then cancelled stays as it was.
    pub favorite: bool,
    /// What each blank in the text is: its kind, its starting value, a list's options. Keyed by
    /// name, and only for the names someone has set something on; a blank with no entry here is a
    /// short text that starts empty. Kept when its marker leaves the text, so cutting a marker and
    /// putting it back does not lose what was set on it. See [`EditState::form`].
    pub fields: Vec<FormField>,
    /// How the date is written, whether or not the text holds it.
    pub date: DateChoice,
}

impl EditState {
    pub fn new_for_create(default_prefix: &str) -> Self {
        Self {
            editing_index: None,
            prefix: default_prefix.to_string(),
            word: String::new(),
            replace: String::new(),
            name: String::new(),
            folder: None,
            guessing: true,
            choosing_new_folder: false,
            new_folder_input: String::new(),
            favorite: false,
            fields: Vec::new(),
            date: DateChoice::default(),
        }
    }

    pub fn new_for_edit(index: usize, m: &SimpleMatch, folder: Option<String>) -> Self {
        let form = m.as_form();
        // A form is edited as the text it fills in, markers and all.
        let replace = form.as_ref().map_or_else(|| m.replace.clone(), |f| f.template.clone());
        let date = form.as_ref().and_then(|f| f.date.as_ref()).or_else(|| m.as_date_var());
        let (prefix, word) = split_trigger(&m.trigger);
        Self {
            editing_index: Some(index),
            prefix,
            word,
            replace,
            name: m.label.clone().unwrap_or_default(),
            date: date.map(DateChoice::of).unwrap_or_default(),
            folder,
            guessing: false,
            choosing_new_folder: false,
            new_folder_input: String::new(),
            favorite: false,
            fields: form.map(|f| f.fields).unwrap_or_default(),
        }
    }

    /// The form the text makes, if it has any `[[name]]` in it: one field per name, in the order the
    /// names first appear, each as set here or a short text if nothing was.
    pub fn form(&self, text: &str) -> Option<FormSpec> {
        let spec = self.as_spec(text);
        (!spec.fields.is_empty()).then_some(spec)
    }

    /// The text as a form would see it, blanks or not: what the preview shows.
    fn as_spec(&self, text: &str) -> FormSpec {
        FormSpec {
            template: text.to_string(),
            fields: form::names(text)
                .into_iter()
                .map(|name| {
                    self.fields
                        .iter()
                        .find(|f| f.name == name)
                        .cloned()
                        .unwrap_or(FormField { name, ..Default::default() })
                })
                .collect(),
            date: self.date_in(text).then(|| self.date.var()),
        }
    }

    /// Whether the text has the date's marker in it.
    pub fn date_in(&self, text: &str) -> bool {
        !form::var_markers(text, &self.date.name).is_empty()
    }

    /// A new blank's marker, under the first free name. A name is free once its marker is gone
    /// from the text, but what was set on that field is kept for a cut and paste, so a new blank
    /// that takes the name starts over instead of coming back as the old one's list or value.
    fn new_blank(&mut self, name: String) -> String {
        self.fields.retain(|f| f.name != name);
        format!("[[{name}]]")
    }

    /// The settings of the field called `name`, made on first touch.
    fn field_mut(&mut self, name: &str) -> &mut FormField {
        let at = match self.fields.iter().position(|f| f.name == name) {
            Some(at) => at,
            None => {
                self.fields.push(FormField { name: name.to_string(), ..Default::default() });
                self.fields.len() - 1
            }
        };
        &mut self.fields[at]
    }

    /// Resolves the effective folder, taking the "escribiendo una carpeta nueva" text box into
    /// account if that's the mode the user was in when they hit Guardar.
    pub fn resolved_folder(&self) -> Option<String> {
        if self.choosing_new_folder {
            let name = self.new_folder_input.trim();
            if name.is_empty() {
                None
            } else {
                Some(name.to_string())
            }
        } else {
            self.folder.clone()
        }
    }

    /// The trigger as typing will match it: the prefix and the word joined back together.
    ///
    /// The word is stripped of any leading symbols first, by the same rule that splits a stored
    /// trigger into its two halves. Without that the two boxes fought each other: typing `:hola`
    /// into a box labelled "palabra", next to a prefix box already showing `:`, produced `::hola` —
    /// a trigger nobody asked for, and one that then had to be hunted down in Settings. The prefix
    /// box owns the prefix; anything typed in the word box is a word.
    ///
    /// Returns empty only when the word box is empty, so a prefix on its own is caught by the same
    /// check that catches an empty trigger rather than being saved as one. A word box holding
    /// nothing but symbols — `--`, `_`, `—` — is a word: [`split_trigger`] hands it back whole
    /// rather than eating it as a second prefix, so `:` and `--` make `:--`.
    pub fn trigger(&self) -> String {
        let (_, word) = split_trigger(self.word.trim());
        if word.is_empty() {
            return String::new();
        }
        format!("{}{}", self.prefix.trim(), word)
    }

    /// The name as it is written to `label`: trimmed, and absent rather than empty.
    fn label(&self) -> Option<String> {
        let name = self.name.trim();
        (!name.is_empty()).then(|| name.to_string())
    }

    pub fn build_match(&self) -> SimpleMatch {
        let spec = self.as_spec(&self.replace);
        // Any blank makes it a form: one variable that opens Khipu's window. See
        // [`crate::yaml::form`].
        if !spec.fields.is_empty() {
            let trigger = self.trigger();
            return SimpleMatch {
                vars: vec![spec.questions()],
                replace: format!("{{{{{}}}}}", form::VAR_NAME),
                trigger,
                label: self.label(),
            };
        }
        // The date, with no blanks, is a plain date variable.
        SimpleMatch {
            trigger: self.trigger(),
            replace: self.replace.clone(),
            vars: spec.date.into_iter().collect(),
            label: self.label(),
        }
    }
}

/// The pair of triggers where one starts the other, if this one makes such a pair with an existing
/// expansion — shortest first.
///
/// A trigger fires the moment what you have typed ends with it — unless a longer trigger starts
/// the same way. Then the short one waits for a space (or Enter, or Tab) after it, since until then
/// nobody can know which of the two is being typed. So between `:test` and `:testing` both work,
/// but `:test` no longer expands on its last letter, which is worth saying while it is being typed.
/// See `crates/typing`.
///
/// Only the *prefix* relation counts. `:hola` and `::hola` end the same way, not start the same
/// way: typing the long one completes it on its last letter, the longest match wins, and the short
/// one still expands at once. The prefix box and "apply this prefix everywhere" produce exactly
/// that pair, so it says nothing about it.
fn shadowing_pair(
    entries: &[crate::yaml::model::MatchEntry],
    editing: Option<usize>,
    trigger: &str,
) -> Option<(String, String)> {
    if trigger.is_empty() {
        return None;
    }
    entries.iter().enumerate().find_map(|(i, entry)| {
        if Some(i) == editing {
            return None;
        }
        let other = entry.trigger_str();
        // An exact match is a plain duplicate, and saving already refuses that one by name.
        if other.is_empty() || other == trigger {
            return None;
        }
        if trigger.starts_with(other) {
            Some((other.to_string(), trigger.to_string()))
        } else if other.starts_with(trigger) {
            Some((trigger.to_string(), other.to_string()))
        } else {
            None
        }
    })
}

// --- What is wrong, if anything ----------------------------------------------------------------

/// Why the form cannot be saved yet. Three things, and no more than three: a rule that stops
/// somebody saving has to be one they can see the point of at the moment it stops them.
enum Problem {
    /// Nothing in the word box. A step not taken rather than a mistake made, and said as one.
    Empty,
    /// A letter or a digit in the prefix box.
    ///
    /// Worth blocking rather than quietly allowing, because [`split_trigger`] calls the *leading
    /// run of symbols* the prefix: `ab` and `hola` save as `abhola` and reopen as no prefix and the
    /// word `abhola`, and applying a folder prefix to it afterwards would eat the `ab`. By
    /// construction no stored expansion can arrive in this state, so this only ever catches
    /// something typed here a moment ago.
    PrefixHasLetters,
    /// Some other expansion already answers to this trigger. Typing cannot tell the two apart, so
    /// neither would fire.
    Duplicate(String),
    /// A blank set to be a list, with nothing in the list. The window would offer no choice at all.
    EmptyList(String),
}

fn problem_with(state: &AppState, edit: &EditState) -> Option<Problem> {
    let trigger = edit.trigger();
    if trigger.is_empty() {
        return Some(Problem::Empty);
    }
    if edit.prefix.trim().chars().any(char::is_alphanumeric) {
        return Some(Problem::PrefixHasLetters);
    }
    // Advanced matches count too, exactly as they do in `AppState::save_edit`. They are not in the
    // list, so a trigger colliding with one would look free here and then never fire.
    if state.trigger_taken(&trigger, edit.editing_index) {
        return Some(Problem::Duplicate(trigger));
    }
    edit.form(&edit.replace)?
        .fields
        .into_iter()
        .find(|f| f.kind == FieldKind::Choice && f.options.iter().all(|o| o.trim().is_empty()))
        .map(|f| Problem::EmptyList(f.name))
}

fn problem_text(state: &AppState, t: &'static Strings, problem: &Problem) -> String {
    match problem {
        Problem::Empty => studio::text(
            state,
            "Escribe el activador que quieres usar.",
            "Type the trigger you want to use.",
            "I-type ang trigger na gusto mong gamitin.",
            "जो ट्रिगर चाहिए वह लिखें।",
        )
        .to_string(),
        Problem::PrefixHasLetters => studio::text(
            state,
            "El prefijo solo lleva símbolos, como : o //. Las letras van en el activador.",
            "The prefix takes symbols only, such as : or //. Letters belong in the trigger.",
            "Simbolo lang ang prefix, gaya ng : o //. Sa trigger napupunta ang mga letra.",
            "उपसर्ग में केवल चिह्न आते हैं, जैसे : या //। अक्षर ट्रिगर में लिखें।",
        )
        .to_string(),
        Problem::Duplicate(trigger) => fill(t.trigger_duplicate, &[("name", trigger)]),
        Problem::EmptyList(name) => fill(
            studio::text(
                state,
                "La lista «{name}» necesita al menos una opción.",
                "The list «{name}» needs at least one option.",
                "Kailangan ng listahang «{name}» ng kahit isang pagpipilian.",
                "सूची «{name}» में कम से कम एक विकल्प चाहिए।",
            ),
            &[("name", name)],
        ),
    }
}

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
    // A new trigger like the ones in a folder goes there, until somebody chooses otherwise. Done
    // after the form, which is where the word changes; the foot shows it on the next frame.
    if let View::Edit(edit) = &mut state.view
        && edit.guessing
    {
        let guess = crate::folders::guess(&edit.trigger(), &state.settings);
        if guess != edit.folder {
            edit.folder = guess;
            ctx.request_repaint();
        }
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

    use crate::yaml::model::{MatchEntry, SimpleMatch};

    fn stored(triggers: &[&str]) -> Vec<MatchEntry> {
        triggers
            .iter()
            .map(|t| {
                MatchEntry::Simple(SimpleMatch {
                    trigger: (*t).to_string(),
                    replace: "x".to_string(),
                    vars: Vec::new(),
                    label: None,
                })
            })
            .collect()
    }

    #[test]
    fn the_short_trigger_is_named_first_whichever_one_is_being_added() {
        let existing = stored(&[":test"]);
        assert_eq!(
            shadowing_pair(&existing, None, ":testing"),
            Some((":test".to_string(), ":testing".to_string()))
        );
        let existing = stored(&[":testing"]);
        assert_eq!(
            shadowing_pair(&existing, None, ":test"),
            Some((":test".to_string(), ":testing".to_string()))
        );
    }

    #[test]
    fn the_same_word_under_a_different_prefix_is_not_a_warning() {
        // The longest match wins, so `::hola` completes over `:hola` and both expand at once. This is what the prefix box produces on purpose; warning about it
        // would be warning about the feature.
        assert_eq!(shadowing_pair(&stored(&[":hola"]), None, "::hola"), None);
        assert_eq!(shadowing_pair(&stored(&["::hola"]), None, ":hola"), None);
        assert_eq!(shadowing_pair(&stored(&[":hola"]), None, "x:hola"), None);
    }

    #[test]
    fn an_exact_duplicate_is_left_to_the_check_that_names_it() {
        assert_eq!(shadowing_pair(&stored(&[":test"]), None, ":test"), None);
    }

    #[test]
    fn the_row_being_edited_never_shadows_itself() {
        let existing = stored(&[":test", ":other"]);
        assert_eq!(shadowing_pair(&existing, Some(0), ":test"), None);
    }

    fn typed(prefix: &str, word: &str) -> String {
        EditState {
            prefix: prefix.to_string(),
            word: word.to_string(),
            ..EditState::new_for_create("")
        }
        .trigger()
    }

    /// `:--` → `—` was impossible: a word box holding only symbols was read as a second prefix,
    /// which left no word, which the save check reported as an empty trigger.
    #[test]
    fn a_word_made_only_of_symbols_is_a_word() {
        assert_eq!(typed(":", "--"), ":--");
        assert_eq!(typed(":", "_"), ":_");
        assert_eq!(typed(":", "—"), ":—");
        assert_eq!(typed("::", "--"), "::--");
        // Whole thing typed into the word box: no prefix to find, so it is kept entire.
        assert_eq!(split_trigger(":--"), (String::new(), ":--".to_string()));
    }

    /// The two reasons the split exists in the first place, neither of which may move.
    #[test]
    fn the_prefix_box_still_owns_the_prefix_and_an_empty_word_is_still_empty() {
        assert_eq!(typed(":", ":hola"), ":hola");
        assert_eq!(typed(":", "hola"), ":hola");
        assert_eq!(split_trigger("::hola"), ("::".to_string(), "hola".to_string()));
        assert_eq!(typed(":", ""), "");
        assert_eq!(typed(":", "   "), "");
    }

    /// Opening a symbol-only trigger for editing and pressing Guardar has to give it back
    /// unchanged; otherwise the expansion could be created and then never edited again.
    #[test]
    fn a_symbol_only_trigger_survives_a_round_trip_through_the_editor() {
        for trigger in [":--", ":_", ":—", "//", ";;"] {
            let stored = SimpleMatch {
                trigger: trigger.to_string(),
                replace: "—".to_string(),
                vars: Vec::new(),
                label: None,
            };
            let edit = EditState::new_for_edit(0, &stored, None);
            assert_eq!(edit.trigger(), trigger);
            assert_eq!(edit.build_match().trigger, trigger);
        }
    }

    /// A date pill is a plain `date` variable when nothing needs filling in, the form's `date`
    /// when something does, and either way reopens as the same text with the same format.
    #[test]
    fn a_date_pill_survives_the_editor_alone_and_in_a_form() {
        for text in ["Hoy es {{fecha}}.", "{{fecha}} — Hola [[cliente]]", "{{fecha}}"] {
            let mut edit = EditState::new_for_create(":");
            edit.word = "hoy".into();
            edit.date.preset = Some(DatePreset::DayMonthYear);
            edit.date.month_lang = Lang::Es;
            edit.replace = text.into();
            let m = edit.build_match();
            let is_form = text.contains("[[");
            assert_eq!(m.as_form().is_some(), is_form);
            if is_form {
                assert_eq!(m.as_form().unwrap().date.unwrap().param_str("format"), Some("%-d %B %Y"));
            } else {
                assert_eq!(m.replace, text);
                assert_eq!(m.as_date_var().map(|v| v.var_type.as_str()), Some("date"));
            }
            assert!(MatchEntry::Simple(m.clone()).is_safely_editable());
            let back = EditState::new_for_edit(0, &m, None);
            assert_eq!(back.replace, text);
            assert_eq!(back.date.preset, Some(DatePreset::DayMonthYear));
            assert_eq!(back.build_match(), m);
        }
    }

    /// A field deleted from the text and a new one added in its place: the new one takes the
    /// freed name, and used to take the deleted one's list and options with it.
    #[test]
    fn a_new_field_does_not_inherit_a_deleted_one() {
        let mut edit = EditState::new_for_create(":");
        edit.field_mut("campo 1").kind = FieldKind::Choice;
        edit.field_mut("campo 1").options = vec!["a".into(), "b".into()];
        let text = edit.new_blank("campo 1".into());
        let spec = edit.form(&text).unwrap();
        assert_eq!(spec.fields, vec![FormField { name: "campo 1".into(), ..Default::default() }]);

        // Cut and pasted back without a new field in between, it is still what it was.
        edit.field_mut("campo 2").kind = FieldKind::Long;
        assert_eq!(edit.form("[[campo 2]]").unwrap().fields[0].kind, FieldKind::Long);
    }

    /// Editing used to write `label: None` whatever the file said, so saving any change to an
    /// expansion with a name threw the name away.
    #[test]
    fn a_name_survives_the_editor_and_an_empty_one_is_not_written() {
        let stored = SimpleMatch {
            trigger: ";firma".to_string(),
            replace: "Saludos".to_string(),
            vars: Vec::new(),
            label: Some("Firma del correo".to_string()),
        };
        let edit = EditState::new_for_edit(0, &stored, None);
        assert_eq!(edit.build_match(), stored);

        let mut cleared = edit.clone();
        cleared.name = "   ".to_string();
        assert_eq!(cleared.build_match().label, None);

        let mut padded = edit;
        padded.name = "  Firma  ".to_string();
        assert_eq!(padded.build_match().label.as_deref(), Some("Firma"));
    }
}
