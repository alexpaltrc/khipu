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

//! The expansion being written: every field of the editor, what the trigger and the text add up to, and
//! what keeps it from being saved.
//!
//! [`EditState`] is the whole form — every field the user can touch — and it lives in
//! [`View::Edit`], so a half-written expansion survives switching screens and coming back.
//! `build_match` turns it into the `SimpleMatch` that gets saved, and `new_for_edit` turns a stored
//! one back into a form; those two have to stay each other's inverse, or reopening an expansion
//! shows something the user did not write.
//!
//! The trigger is split into prefix and body for editing and rejoined on save, so changing the
//! global prefix is a change to one setting and not to every trigger in the file.
//!
//! `shadowing_pair` warns about one relation only — one trigger being a prefix of another — and
//! deliberately does not warn about the pair the prefix box itself produces. Read its own comment
//! before adding a case to it; the matcher (`crates/typing`) makes most pairs that look dangerous safe.
//!
//! **Not here:** drawing the form, the markers as the text box edits them ([`super::markers`]), what
//! a text suggests about itself ([`super::guess`]), and the saving ([`AppState::save_edit`]).

use super::{AppState, View, guess, words};
use khipu_kit::LONGEST_TEXT;

use crate::i18n::{Lang, Strings, fill};
use crate::settings::Settings;
use crate::yaml::date_blocks::{self, Block};
use crate::yaml::form::{self, FieldKind, FormField, FormSpec};
use crate::yaml::model::{MatchEntry, SimpleMatch, VarEntry};
use crate::yaml::presets::{DatePreset, build_custom_date_var, month_lang_of};

const DATE_VAR_NAME: &str = "fecha";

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

    /// Picks one of the four formats, or with `None` starts building one.
    pub fn choose(&mut self, preset: Option<DatePreset>) {
        match preset {
            Some(p) => {
                self.custom_format = p.format().to_string();
                self.custom_tz = p.tz().unwrap_or("").to_string();
            }
            // Arriving at "Personalizado" starts from nothing.
            //
            // It used to inherit whatever preset was selected a moment ago, which meant the block
            // builder only appeared if that preset happened to be one the blocks can express —
            // coming from the ISO date it showed up, coming from any of the other three it silently
            // did not. Starting empty removes that entirely, and it is the better first impression
            // anyway: an empty row that says where to drop things explains itself, a row pre-filled
            // with somebody else's format does not.
            None if self.preset.is_some() => {
                self.custom_format.clear();
                self.custom_tz.clear();
            }
            None => {}
        }
        self.preset = preset;
    }

    /// The format being built, as blocks, or `None` when the blocks cannot express it.
    ///
    /// Only formats the blocks can carry *back out* go to the builder. The blocks hold one
    /// time zone between them — UTC or the machine's own — and when they are rebuilt they
    /// write the whole `tz` field from that. So a match carrying `tz: Europe/Madrid` handed
    /// to the builder would come back with its time zone deleted the first time any block
    /// was touched: the same silent loss the written field beside the builder exists to prevent,
    /// which is where such a format goes.
    ///
    /// The comparison ignores case for the same reason the preview does: `tz: utc` is read as
    /// UTC, and the two must not disagree about what it means.
    pub fn blocks(&self) -> Option<Vec<Block>> {
        let tz = self.custom_tz.trim();
        let tz_is_utc = tz.eq_ignore_ascii_case("UTC");
        (tz.is_empty() || tz_is_utc).then(|| date_blocks::parse(&self.custom_format, tz_is_utc)).flatten()
    }

    /// Takes the blocks as they stand now.
    pub fn build_from(&mut self, blocks: &[Block]) {
        self.custom_format = date_blocks::to_format(blocks);
        self.custom_tz = date_blocks::timezone_for(blocks).unwrap_or("").to_string();
    }

    /// What the format being built writes right now.
    pub fn custom_sample(&self) -> String {
        let tz = self.custom_tz.trim();
        crate::datefmt::sample(&self.custom_format, (!tz.is_empty()).then_some(tz), self.month_lang)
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

    /// The text as a form sees it: a field for each `[[name]]` in it, in the order the names first appear,
    /// as set here or a short text if nothing was.
    pub fn as_spec(&self, text: &str) -> FormSpec {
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

    /// Makes `picked`, a piece of `text`, a question; a blank piece makes an empty one. Returns what
    /// it is called, and the marker to put in the piece's place.
    pub fn ask_for(&mut self, text: &str, picked: &str, lang: Lang) -> (String, String) {
        let mut taken = form::names(text);
        taken.extend(self.fields.iter().map(|f| f.name.clone()));
        let field = guess::question_from(picked, &taken, lang);
        let name = field.name.clone();
        let marker = self.new_blank(name.clone());
        *self.field_mut(&name) = field;
        (name, marker)
    }

    /// A short text that asks two questions, one typed and one picked from options, in the
    /// interface's language: the quickest way to see what a question is.
    pub fn example(&mut self, lang: Lang) -> String {
        let ask = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let who = ask("¿A quién?", "Who to?", "Para kanino?", "किसे?").to_string();
        let day = ask("¿Qué día?", "Which day?", "Anong araw?", "कौन-सा दिन?").to_string();
        let days: Vec<String> = ask(
            "lunes / martes / miércoles / jueves / viernes",
            "Monday / Tuesday / Wednesday / Thursday / Friday",
            "Lunes / Martes / Miyerkules / Huwebes / Biyernes",
            "सोमवार / मंगलवार / बुधवार / गुरुवार / शुक्रवार",
        )
        .split(" / ")
        .map(String::from)
        .collect();
        let template = ask(
            "Hola {who}, te confirmo nuestra reunión del {day}. ¡Saludos!",
            "Hi {who}, confirming our meeting on {day}. Best!",
            "Hi {who}, kinukumpirma ko ang meeting natin sa {day}. Salamat!",
            "नमस्ते {who}, {day} की हमारी मीटिंग पक्की है। धन्यवाद!",
        );
        let who_marker = self.new_blank(who.clone());
        let day_marker = self.new_blank(day.clone());
        *self.field_mut(&who) = FormField { name: who.clone(), ..Default::default() };
        *self.field_mut(&day) = FormField { name: day.clone(), kind: FieldKind::Choice, default: days[0].clone(), options: days };
        template.replace("{who}", &who_marker).replace("{day}", &day_marker)
    }

    /// Asks the question `old` as `new` instead, in `text` and in what is set on it. Only while `new`
    /// is a name the text can hold: not empty, not another question's, nothing that would end the
    /// marker early. Returns whether it took.
    pub fn rename_blank(&mut self, text: &mut String, old: &str, new: &str) -> bool {
        let new = new.trim();
        let valid = !new.is_empty()
            && new.chars().count() <= form::NAME_MAX
            && !new.contains(['[', ']', '\n', '\r'])
            && !form::names(text).iter().any(|n| n == new);
        if valid {
            *text = form::rename(text, old, new);
            self.fields.retain(|f| f.name != new);
            if let Some(f) = self.fields.iter_mut().find(|f| f.name == old) {
                f.name = new.to_string();
            }
        }
        valid
    }

    /// After an undo or a redo: if `text` asks `first` or `last` again in the place of the other,
    /// which it was renamed from or to, what is set on the question goes back with its name.
    pub fn renamed_back(&mut self, text: &str, first: &str, last: &str) {
        let names = form::names(text);
        let has = |name: &str| names.iter().any(|n| n == name);
        for (back, gone) in [(first, last), (last, first)] {
            let undone = has(back) && !has(gone) && !self.fields.iter().any(|f| f.name == back);
            if let Some(field) = self.fields.iter_mut().find(|f| undone && f.name == gone) {
                field.name = back.to_owned();
            }
        }
    }

    /// Makes the question `name` one picked from options. They start from the answer it already had,
    /// or from one empty row, so there is never a blank list to wonder about; returns whether they
    /// were started here.
    pub fn offer_options(&mut self, name: &str) -> bool {
        let field = self.field_mut(name);
        field.kind = FieldKind::Choice;
        let none = field.options.iter().all(|o| o.trim().is_empty());
        if none {
            field.options = vec![std::mem::take(&mut field.default)];
        }
        none
    }

    /// The date's marker, about to go into `text`. A date written in words starts out in the
    /// interface's language.
    pub fn date_marker(&mut self, text: &str, lang: Lang) -> String {
        if !self.date_in(text) && self.date == DateChoice::default() {
            self.date.month_lang = lang;
        }
        format!("{{{{{}}}}}", self.date.name)
    }

    /// The settings of the field called `name`, made on first touch.
    pub fn field_mut(&mut self, name: &str) -> &mut FormField {
        let at = match self.fields.iter().position(|f| f.name == name) {
            Some(at) => at,
            None => {
                self.fields.push(FormField { name: name.to_string(), ..Default::default() });
                self.fields.len() - 1
            }
        };
        &mut self.fields[at]
    }

    /// Files it in a folder somebody picked, which ends the guessing.
    pub fn choose_folder(&mut self, folder: Option<String>) {
        self.folder = folder;
        self.guessing = false;
    }

    /// Files it in the folder whose name was just typed: one of `existing`, if that is its name in
    /// any case. Returns whether there was a name.
    pub fn name_new_folder(&mut self, existing: &[String]) -> bool {
        let name = self.new_folder_input.trim().to_string();
        if name.is_empty() {
            return false;
        }
        self.choose_folder(Some(crate::folders::named(existing, &name)));
        self.choosing_new_folder = false;
        self.new_folder_input.clear();
        true
    }

    /// A new trigger like the ones in a folder goes there, until somebody chooses otherwise. Returns
    /// whether that changed the folder.
    pub fn guess_folder(&mut self, settings: &Settings) -> bool {
        if !self.guessing {
            return false;
        }
        let guess = crate::folders::guess(&self.trigger(), settings);
        let changed = guess != self.folder;
        self.folder = guess;
        changed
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
pub fn shadowing_pair(
    entries: &[MatchEntry],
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

/// Why the form cannot be saved yet. Three things, and no more than three: a rule that stops
/// somebody saving has to be one they can see the point of at the moment it stops them.
pub enum Problem {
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
    /// A date to be built with no block in it yet: it would write nothing.
    EmptyDate,
}

pub fn problem_with(state: &AppState, edit: &EditState) -> Option<Problem> {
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
    let spec = edit.as_spec(&edit.replace);
    let empty = spec.fields.into_iter().find(|f| f.kind == FieldKind::Choice && f.options.iter().all(|o| o.trim().is_empty()));
    if let Some(list) = empty {
        return Some(Problem::EmptyList(list.name));
    }
    let nothing = edit.date.preset.is_none() && edit.date.custom_format.trim().is_empty();
    (spec.date.is_some() && nothing).then_some(Problem::EmptyDate)
}

pub fn problem_text(state: &AppState, t: &'static Strings, problem: &Problem) -> String {
    match problem {
        Problem::Empty => words::text(
            state,
            "Escribe el activador que quieres usar.",
            "Type the trigger you want to use.",
            "I-type ang trigger na gusto mong gamitin.",
            "जो ट्रिगर चाहिए वह लिखें।",
        )
        .to_string(),
        Problem::PrefixHasLetters => words::text(
            state,
            "El prefijo solo lleva símbolos, como : o //. Las letras van en el activador.",
            "The prefix takes symbols only, such as : or //. Letters belong in the trigger.",
            "Simbolo lang ang prefix, gaya ng : o //. Sa trigger napupunta ang mga letra.",
            "उपसर्ग में केवल चिह्न आते हैं, जैसे : या //। अक्षर ट्रिगर में लिखें।",
        )
        .to_string(),
        Problem::Duplicate(trigger) => fill(t.trigger_duplicate, &[("name", trigger)]),
        Problem::EmptyList(name) => fill(
            words::text(
                state,
                "La lista «{name}» necesita al menos una opción.",
                "The list “{name}” needs at least one option.",
                "Kailangan ng listahang “{name}” ng kahit isang pagpipilian.",
                "सूची “{name}” में कम से कम एक विकल्प चाहिए।",
            ),
            &[("name", name)],
        ),
        Problem::EmptyDate => words::text(
            state,
            "A la fecha le falta al menos una pieza.",
            "The date needs at least one piece.",
            "Kailangan ng petsa ng kahit isang bahagi.",
            "तारीख़ में कम से कम एक हिस्सा चाहिए।",
        )
        .to_string(),
    }
}

/// What was answered in the preview, to see how the text reads. Each is kept under its question's
/// name, and follows the value the question starts with until somebody types over it.
#[derive(Clone, Default)]
pub struct Tried(Vec<(String, String, String)>);

impl Tried {
    pub fn new(spec: &FormSpec, answers: &[String]) -> Self {
        let kept = |(field, answer): (&FormField, &String)| (field.name.clone(), field.initial(), answer.clone());
        Self(spec.fields.iter().zip(answers).map(kept).collect())
    }

    pub fn answers(&self, spec: &FormSpec) -> Vec<String> {
        spec.fields
            .iter()
            .map(|field| match self.0.iter().find(|(name, ..)| *name == field.name) {
                Some((_, was, answer)) if answer != was => answer.clone(),
                _ => field.initial(),
            })
            .collect()
    }
}

// --- The ways into the form ---------------------------------------------------------------------

impl AppState {
    /// Puts the form in front, and keeps how it was: the one way into it.
    fn open_draft(&mut self, edit: EditState) {
        self.opened = Some(edit.clone());
        self.view = View::Edit(edit);
    }

    /// Whether leaving the form would lose anything written in it since it opened, however many times
    /// the window was closed meanwhile. A folder that is still Khipu's guess is nobody's work.
    pub fn draft_changed(&self) -> bool {
        let (View::Edit(now), Some(opened)) = (&self.view, &self.opened) else {
            return false;
        };
        let mut opened = opened.clone();
        if now.guessing {
            opened.folder.clone_from(&now.folder);
        }
        opened != *now
    }

    /// Opens the form empty, from the list showing `folder` (empty is «Sin carpeta»). What is made
    /// there goes in that folder, with the prefix its triggers share, if they share one.
    pub fn start_creating(&mut self, folder: Option<String>) {
        let edit = self.new_draft(folder);
        self.open_draft(edit);
    }

    fn new_draft(&mut self, folder: Option<String>) -> EditState {
        let folder = folder.filter(|f| !f.is_empty());
        let list = self.list();
        let prefix = folder.as_ref().and_then(|f| list.folders.get(f))
            .filter(|info| info.prefixes.len() == 1).and_then(|info| info.prefixes.first())
            .unwrap_or(&self.settings.prefix);
        let mut edit = EditState::new_for_create(prefix);
        // Opened from a folder, it is that folder's; from all of them, the trigger picks one.
        edit.guessing = folder.is_none();
        edit.folder = folder;
        edit
    }

    /// Opens it already saying `text`, with a word guessed from it to type it. One that is too long is
    /// turned away whole.
    pub fn start_from_text(&mut self, folder: Option<String>, text: &str) {
        if text.len() > LONGEST_TEXT {
            return self.refuse_text();
        }
        let mut edit = self.new_draft(folder);
        // Of the whole file: the list may be showing what a search left.
        let taken: Vec<String> = self.match_file.entries.iter().map(MatchEntry::trigger_label).collect();
        edit.replace = text.trim_end().to_owned();
        edit.word = guess::suggest_word(text, &edit.prefix, &taken);
        self.open_draft(edit);
    }

    /// Says that a text was too long to be made an expansion.
    pub fn refuse_text(&mut self) {
        self.set_error_banner(self.t().text_too_long);
    }

    /// Opens it already answering to `trigger`: a search that found nothing, left with Enter. An
    /// expansion already being written, the welcome, or a dialog that asks something stays as it is:
    /// nothing is ever lost to something done in the launcher. Ajustes, which keeps every change as it
    /// is made, closes, so that the form is not under it.
    pub fn start_from_trigger(&mut self, folder: Option<String>, trigger: &str) {
        if matches!(self.view, View::Edit(_) | View::Onboarding) || self.asking() {
            return;
        }
        self.close_settings();
        let mut edit = self.new_draft(folder);
        (edit.prefix, edit.word) = split_trigger(trigger);
        self.open_draft(edit);
    }

    /// Opens an expansion of the list, by its trigger.
    pub fn start_editing(&mut self, trigger: &str) {
        let Some(index) = self.entry_index(trigger) else {
            return;
        };
        if let MatchEntry::Simple(m) = &self.match_file.entries[index] {
            let folder = self.settings.folder_of(&m.trigger).map(str::to_string);
            let edit = EditState { favorite: self.settings.is_favorite(&m.trigger), ..EditState::new_for_edit(index, m, folder) };
            self.open_draft(edit);
        }
    }

    pub fn entry_index(&self, trigger: &str) -> Option<usize> {
        self.match_file.entries.iter().position(|e| e.trigger_str() == trigger)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let spec = edit.as_spec(&text);
        assert_eq!(spec.fields, vec![FormField { name: "campo 1".into(), ..Default::default() }]);

        // Cut and pasted back without a new field in between, it is still what it was.
        edit.field_mut("campo 2").kind = FieldKind::Long;
        assert_eq!(edit.as_spec("[[campo 2]]").fields[0].kind, FieldKind::Long);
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

    /// What the text holds and what is set on the question change name together, or not at all.
    #[test]
    fn a_question_takes_only_a_name_its_marker_can_hold() {
        let mut edit = EditState::new_for_create(":");
        let (name, marker) = edit.ask_for("Hola ", "Ana", Lang::Es);
        assert_eq!((name.as_str(), marker.as_str()), ("Ana", "[[Ana]]"));
        let mut text = "Hola [[Ana]], de [[quién]]".to_string();
        for refused in ["", "  ", "quién", "a]b", "a\nb"] {
            assert!(!edit.rename_blank(&mut text, "Ana", refused), "{refused:?}");
        }
        assert_eq!(text, "Hola [[Ana]], de [[quién]]");
        assert!(edit.rename_blank(&mut text, "Ana", " cliente "));
        assert_eq!(text, "Hola [[cliente]], de [[quién]]");
        assert_eq!(edit.field_mut("cliente").default, "Ana");
        assert_eq!(edit.fields.len(), 1);
    }

    #[test]
    fn what_is_set_on_a_question_goes_back_with_its_name() {
        let mut edit = EditState::new_for_create(";");
        edit.field_mut("día").default = "lunes".into();
        let mut text = "[[día]]".to_owned();
        assert!(edit.rename_blank(&mut text, "día", "cuándo"));
        edit.renamed_back(&text, "día", "cuándo");
        assert_eq!(edit.field_mut("cuándo").default, "lunes", "nothing was undone");
        edit.renamed_back("[[día]]", "día", "cuándo");
        assert_eq!(edit.field_mut("día").default, "lunes");
        edit.renamed_back("[[cuándo]]", "día", "cuándo");
        assert_eq!(edit.field_mut("cuándo").default, "lunes");
    }

    #[test]
    fn an_answer_tried_follows_the_starting_value_until_it_is_typed_over() {
        let asks = |start: &str| FormSpec {
            fields: vec![FormField { name: "n".into(), default: start.into(), ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(Tried::default().answers(&asks("a")), ["a"]);
        assert_eq!(Tried::new(&asks("a"), &["a".into()]).answers(&asks("b")), ["b"]);
        assert_eq!(Tried::new(&asks("a"), &["mine".into()]).answers(&asks("b")), ["mine"]);
    }

    #[test]
    fn a_folder_typed_again_is_the_one_there_is() {
        let mut edit = EditState::new_for_create(":");
        let folders = ["Clientes".to_string()];
        assert!(!edit.name_new_folder(&folders), "nothing typed names nothing");
        assert!(edit.guessing);
        edit.new_folder_input = " clientes ".into();
        assert!(edit.name_new_folder(&folders));
        assert_eq!(edit.folder.as_deref(), Some("Clientes"));
        edit.new_folder_input = "Ventas".into();
        assert!(edit.name_new_folder(&folders));
        assert_eq!(edit.folder.as_deref(), Some("Ventas"));
        assert!(!edit.guessing);
    }

    #[test]
    fn a_text_too_long_for_an_expansion_is_turned_away_whole() {
        let mut state = crate::app::sample("draft-long", &[";a"]);
        let fits = "a".repeat(LONGEST_TEXT);
        state.start_from_text(None, &format!("{fits}a"));
        assert!(matches!(state.view, View::List), "nothing opens");
        assert_eq!(state.banner.as_ref().map(|banner| banner.message.as_str()), Some(state.t().text_too_long));
        state.start_from_text(None, &fits);
        assert!(matches!(&state.view, View::Edit(edit) if edit.replace == fits));
    }

    #[test]
    fn leaving_the_form_asks_only_when_something_was_written() {
        let mut state = crate::app::sample("draft-changed", &[";a"]);
        let written = |state: &mut AppState, write: &dyn Fn(&mut EditState)| {
            let View::Edit(edit) = &mut state.view else { panic!("The form is open") };
            write(edit);
            state.draft_changed()
        };
        state.start_creating(None);
        assert!(!state.draft_changed());
        assert!(!written(&mut state, &|edit| edit.folder = Some("Casa".into())), "Khipu guessed it");
        assert!(written(&mut state, &|edit| edit.choose_folder(None)));
        assert!(!written(&mut state, &|edit| edit.guessing = true));
        assert!(written(&mut state, &|edit| edit.word = "a".into()));
        // What it opened saying is no change, and neither is what was there.
        state.start_from_text(None, "Hola, ¿cómo estás?");
        assert!(!state.draft_changed());
        state.start_editing(";a");
        assert!(!state.draft_changed());
        assert!(written(&mut state, &|edit| edit.favorite = true));
        state.view = View::List;
        assert!(!state.draft_changed());
    }

    #[test]
    fn a_word_is_proposed_that_no_expansion_has_even_out_of_sight() {
        let mut state = crate::app::sample("proposed", &[";reunion"]);
        state.search = "nada que ver".into();
        state.start_from_text(None, "Reunion");
        let View::Edit(edit) = &state.view else { panic!("The form is open") };
        assert!(!state.trigger_taken(&edit.trigger(), None), "{}", edit.trigger());
    }

    #[test]
    fn building_a_format_starts_from_nothing_and_goes_only_to_blocks_that_can_carry_it() {
        let mut date = DateChoice::default();
        date.choose(None);
        assert_eq!((date.custom_format.as_str(), date.blocks()), ("", Some(Vec::new())));
        date.build_from(&[Block::HourUtc, Block::Separator(':'), Block::Minute]);
        assert_eq!((date.custom_format.as_str(), date.custom_tz.as_str()), ("%H:%M", "UTC"));
        // Chosen again, it keeps what was built.
        date.choose(None);
        assert_eq!(date.custom_format, "%H:%M");
        date.custom_tz = "Europe/Madrid".into();
        assert_eq!(date.blocks(), None);
    }

    /// Either would leave a hole where it goes. A date that is only in the draft leaves none.
    #[test]
    fn a_list_and_a_date_with_nothing_in_them_are_not_saved() {
        let state = crate::app::sample("holes", &[]);
        let mut edit = EditState::new_for_create(":");
        edit.word = "cita".into();
        edit.date.choose(None);
        edit.replace = "Hoy".into();
        assert!(problem_with(&state, &edit).is_none());
        for text in ["{{fecha}}", "Hoy es {{fecha}}, [[nombre]]"] {
            edit.replace = text.into();
            assert!(matches!(problem_with(&state, &edit), Some(Problem::EmptyDate)));
        }
        edit.field_mut("nombre").kind = FieldKind::Choice;
        assert!(matches!(problem_with(&state, &edit), Some(Problem::EmptyList(_))));
        edit.field_mut("nombre").options = vec!["Ana".into()];
        edit.date.build_from(&[Block::Year]);
        assert!(problem_with(&state, &edit).is_none());
    }
}
