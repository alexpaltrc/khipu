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

//! Expansions with questions: a text with blanks the person fills in when it fires.
//!
//! They are written as data only, one variable of type `khipu.questions` whose parameters hold the
//! text (`template`), the blanks (`fields`) and an optional date. Nothing in it is ever run.
//!
//! ## The format before 0.0.12
//!
//! Up to 0.0.11, a form was one `script` variable that ran Khipu through a helper the old engine
//! called, `%CONFIG%\khipu-form.cmd`, with the trigger in hexadecimal as its second argument:
//!
//! ```yaml
//! - trigger: ":cliente"
//!   replace: "{{khipu}}"
//!   vars:
//!     - name: khipu
//!       type: script
//!       params:
//!         args: ["%CONFIG%\\khipu-form.cmd", "3a636c69656e7465"]
//!         trim: false
//!         template: "Hola [[cliente]], …"
//!         fields:
//!           cliente: { type: text }
//!           tono: { type: choice, values: [Formal, Cercano], default: Formal }
//! ```
//!
//! They are recognized only when the wrapper is exactly what Khipu wrote — the helper's name and
//! the expansion's own trigger — so a hand-written script never passes for a question. Nothing in
//! them is run: the template and fields are read as data. On start, [`upgrade_questions`] rewrites
//! every one of them in the new format, once; the copy in `.khipu/before-native-v1` keeps the
//! originals. Until then (an import, a library put back by hand) one is still read where it is,
//! and becomes the new format the moment it is edited or renamed ([`SimpleMatch::rename`]). The old
//! shape is still what the v1 export writes, so a file exported here opens in an older Khipu.
//!
//! What does **not** go here: the window (`crate::screens::questions`), and the editor's half
//! (`crate::app::draft`).
use super::model::{SimpleMatch, VarEntry};
use serde_norway::{Mapping, Value};

/// The one variable a form has, and what `replace` says to insert it.
pub const VAR_NAME: &str = "khipu";
const QUESTIONS: &str = "khipu.questions";
/// The first argument of a form written before 0.0.12.
const HELPER_ARG: &str = "%CONFIG%\\khipu-form.cmd";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FieldKind {
    /// One line.
    #[default]
    Short,
    /// Several lines.
    Long,
    /// One of a list of options.
    Choice,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormField {
    /// What `[[...]]` holds in the text, and the label the field is shown with.
    pub name: String,
    pub kind: FieldKind,
    /// What the field holds when the window opens. For a list, the option chosen at first.
    pub default: String,
    /// A list's options, in order. Ignored by the other two kinds, but kept, so switching a field
    /// to text and back does not lose them.
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormSpec {
    /// The text, with a `[[name]]` where each answer goes.
    pub template: String,
    /// One per name in the text, in the order they first appear.
    pub fields: Vec<FormField>,
    /// The date the text holds as `{{name}}`, if it has one: a `date` variable in the library's
    /// format, which the window formats as typing would.
    pub date: Option<VarEntry>,
}

/// One stretch of a text, as the editor and the window see it.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece<'a> {
    /// Written as it stands.
    Text(&'a str),
    /// A `[[name]]`: its trimmed name, and the marker as written.
    Blank(&'a str, &'a str),
    /// Where the date goes: the marker as written.
    Date(&'a str),
}

/// Every `{{name}}` for `name` in the text, spaces inside the braces allowed as the library
/// format always has, as byte ranges of the whole marker.
pub fn var_markers(text: &str, name: &str) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find("{{").map(|i| at + i) {
        let inner_start = open + 2;
        let Some(close) = text[inner_start..].find("}}").map(|i| inner_start + i) else {
            break;
        };
        if !name.is_empty() && text[inner_start..close].trim() == name {
            found.push(open..close + 2);
            at = close + 2;
        } else {
            at = open + 1;
        }
    }
    found
}

/// The text cut into what is fixed, its blanks, and where the date goes (its `{{name}}` marker,
/// for the name given). The text is cut before anything is put in, so brackets in an answer are
/// never read as a blank.
pub fn pieces<'a>(text: &'a str, date: Option<&str>) -> Vec<Piece<'a>> {
    fn segment<'a>(out: &mut Vec<Piece<'a>>, part: &'a str) {
        let mut last = 0;
        for (range, name) in markers(part) {
            if range.start > last {
                out.push(Piece::Text(&part[last..range.start]));
            }
            out.push(Piece::Blank(name, &part[range.clone()]));
            last = range.end;
        }
        if last < part.len() {
            out.push(Piece::Text(&part[last..]));
        }
    }
    let mut out = Vec::new();
    let mut last = 0;
    for range in date.map(|name| var_markers(text, name)).unwrap_or_default() {
        segment(&mut out, &text[last..range.start]);
        out.push(Piece::Date(&text[range.clone()]));
        last = range.end;
    }
    segment(&mut out, &text[last..]);
    out
}

/// The longest a field's name may be. Past this it is a sentence in brackets, not a blank.
pub const NAME_MAX: usize = 40;

/// Every `[[name]]` in the text, as `(byte range of the whole marker, trimmed name)`.
///
/// A marker never spans a line and never holds another `[`, so a stray `[[` in ordinary text is
/// left as text.
pub fn markers(text: &str) -> Vec<(std::ops::Range<usize>, &str)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find("[[").map(|i| at + i) {
        let inner_start = open + 2;
        let Some(close) = text[inner_start..].find("]]").map(|i| inner_start + i) else {
            break;
        };
        let inner = &text[inner_start..close];
        if inner.contains(['[', '\n', '\r']) {
            at = open + 1;
            continue;
        }
        let name = inner.trim();
        if !name.is_empty() && name.chars().count() <= NAME_MAX {
            found.push((open..close + 2, name));
        }
        at = close + 2;
    }
    found
}

/// The names the text asks for, each once, in the order they first appear.
pub fn names(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for (_, name) in markers(text) {
        if !seen.iter().any(|s| s == name) {
            seen.push(name.to_string());
        }
    }
    seen
}

/// Every marker naming `old` renamed to `new`, spacing inside the brackets and all.
pub fn rename(template: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut last = 0;
    for (range, name) in markers(template) {
        if name == old {
            out.push_str(&template[last..range.start]);
            out.push_str("[[");
            out.push_str(new);
            out.push_str("]]");
            last = range.end;
        }
    }
    out.push_str(&template[last..]);
    out
}

/// A question's name as its label: the first letter raised, the rest as the user wrote it.
pub fn label(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The trigger as the helper's argument: hexadecimal, so no character of it can mean anything to
/// the command line on the way through.
pub fn encode_trigger(trigger: &str) -> String {
    trigger.bytes().map(|b| format!("{b:02x}")).collect()
}

pub fn decode_trigger(hex: &str) -> Option<String> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

fn key(name: &str) -> Value {
    Value::String(name.to_string())
}

/// A part of the text a form writes that is not always the same.
pub struct Part {
    pub at: std::ops::Range<usize>,
    /// Which question it answers; the date, none.
    pub question: Option<usize>,
    pub answered: bool,
}

impl FormSpec {
    /// The variable this form is saved as, for the expansion answering to `trigger`.
    pub fn to_var(&self, trigger: &str) -> VarEntry {
        let mut var = self.questions();
        var.var_type = "script".into();
        var.params.insert(
            key("args"),
            Value::Sequence(vec![key(HELPER_ARG), key(&encode_trigger(trigger))]),
        );
        var.params.insert(key("trim"), Value::Bool(false));
        var.inject_vars = Some(false);
        var
    }

    /// Stored independently of the trigger, so renames cannot leave stale arguments.
    pub fn questions(&self) -> VarEntry {
        let mut fields = Mapping::new();
        for field in &self.fields {
            let mut spec = Mapping::new();
            let kind = match field.kind {
                FieldKind::Short | FieldKind::Long => "text",
                FieldKind::Choice => "choice",
            };
            spec.insert(key("type"), key(kind));
            if field.kind == FieldKind::Long {
                spec.insert(key("multiline"), Value::Bool(true));
            }
            let options: Vec<Value> = field
                .options
                .iter()
                .map(|o| o.trim())
                .filter(|o| !o.is_empty())
                .map(key)
                .collect();
            if !options.is_empty() {
                spec.insert(key("values"), Value::Sequence(options));
            }
            if !field.default.is_empty() {
                spec.insert(key("default"), key(&field.default));
            }
            fields.insert(key(&field.name), Value::Mapping(spec));
        }
        let mut params = Mapping::new();
        params.insert(key("template"), key(&self.template));
        params.insert(key("fields"), Value::Mapping(fields));
        if let Some(date) = &self.date {
            let mut spec = Mapping::new();
            spec.insert(key("name"), key(&date.name));
            spec.extend(date.params.clone());
            params.insert(key("date"), Value::Mapping(spec));
        }
        VarEntry {
            name: VAR_NAME.to_string(),
            var_type: QUESTIONS.into(),
            params,
            inject_vars: None,
        }
    }

    /// Parse native data or the legacy wrapper. Never invoke an imported command.
    pub fn of(m: &SimpleMatch) -> Option<FormSpec> {
        let [var] = m.vars.as_slice() else {
            return None;
        };
        if var.inject_vars == Some(true)
            || m.replace.trim() != format!("{{{{{}}}}}", var.name)
        {
            return None;
        }
        if var.var_type == "script" {
            let args = var.params.get("args")?.as_sequence()?;
            if args.len() != 2 || args[0].as_str()? != HELPER_ARG {
                return None;
            }
        } else if var.var_type != QUESTIONS {
            return None;
        }
        // Only the keys this module writes, so nothing someone added by hand is lost on a save.
        let known = var.params.keys().all(|k| {
            matches!(k.as_str(), Some("args" | "trim" | "template" | "fields" | "date"))
        });
        if !known {
            return None;
        }
        let template = var.params.get("template")?.as_str()?.to_string();
        let date = match var.params.get("date") {
            None => None,
            Some(Value::Mapping(spec)) => {
                let mut params = spec.clone();
                let name = params.remove("name")?.as_str()?.to_string();
                let known = params.keys().all(|k| matches!(k.as_str(), Some("format" | "tz" | "locale")));
                if !known || params.get("format").and_then(Value::as_str).is_none() {
                    return None;
                }
                Some(VarEntry { name, var_type: "date".to_string(), params, inject_vars: None })
            }
            Some(_) => return None,
        };
        let declared = match var.params.get("fields") {
            Some(Value::Mapping(map)) => map.clone(),
            None | Some(Value::Null) => Mapping::new(),
            Some(_) => return None,
        };
        let mut fields = Vec::new();
        for name in names(&template) {
            let spec = declared.get(name.as_str());
            let str_of = |k: &str| spec.and_then(|s| s.get(k)).and_then(Value::as_str);
            let options: Vec<String> = spec
                .and_then(|s| s.get("values"))
                .and_then(Value::as_sequence)
                .map(|seq| seq.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let kind = match str_of("type") {
                Some("choice" | "list") => FieldKind::Choice,
                _ if spec.and_then(|s| s.get("multiline")).and_then(Value::as_bool) == Some(true) => {
                    FieldKind::Long
                }
                _ => FieldKind::Short,
            };
            fields.push(FormField {
                name,
                kind,
                default: str_of("default").unwrap_or("").to_string(),
                options,
            });
        }
        let spec = FormSpec { template, fields, date };
        let expected = if var.var_type == QUESTIONS {
            spec.questions()
        } else {
            // Folder renames can change the outer trigger before the next save.
            // Check the complete original wrapper, including nested field metadata.
            let original = decode_trigger(var.params.get("args")?.as_sequence()?.get(1)?.as_str()?)?;
            let mut legacy = spec.to_var(&original);
            legacy.inject_vars = var.inject_vars;
            legacy
        };
        if expected != *var {
            return None;
        }
        Some(spec)
    }

    /// The pieces of this form's text. See [`pieces`].
    pub fn pieces(&self) -> Vec<Piece<'_>> {
        pieces(&self.template, self.date.as_ref().map(|d| d.name.as_str()))
    }

    /// The date as it would be written right now; empty if the form has none.
    pub fn date_text(&self) -> String {
        self.date.as_ref().map(super::presets::sample_of).unwrap_or_default()
    }

    /// The text this form writes: each blank swapped for its answer, and the date put where it
    /// goes.
    pub fn filled(&self, answer: impl Fn(&str) -> String) -> String {
        let date = self.date_text();
        self.pieces()
            .into_iter()
            .map(|piece| match piece {
                Piece::Text(text) => text.to_string(),
                Piece::Blank(name, _) => answer(name),
                Piece::Date(_) => date.clone(),
            })
            .collect()
    }

    /// What each field holds when the form opens, in the order of [`FormSpec::fields`].
    pub fn initial_answers(&self) -> Vec<String> {
        self.fields.iter().map(FormField::initial).collect()
    }

    /// The text the form produces with these answers, one per field.
    pub fn answered(&self, answers: &[String]) -> String {
        self.filled(|name| self.answer_to(answers, name).to_string())
    }

    /// The same to be looked at, and what in it is not always the same: a question with no answer yet
    /// is there by its name.
    pub fn shown(&self, answers: &[String]) -> (String, Vec<Part>) {
        let (mut text, mut parts) = (String::new(), Vec::new());
        for piece in self.pieces() {
            let from = text.len();
            let (question, answered) = match piece {
                Piece::Text(fixed) => {
                    text.push_str(fixed);
                    continue;
                }
                Piece::Date(_) => {
                    text.push_str(&self.date_text());
                    (None, true)
                }
                Piece::Blank(name, _) => {
                    let answer = self.answer_to(answers, name);
                    text.push_str(&if answer.is_empty() { label(name) } else { answer.to_owned() });
                    (self.fields.iter().position(|field| field.name == name), !answer.is_empty())
                }
            };
            parts.push(Part { at: from..text.len(), question, answered });
        }
        (text, parts)
    }

    /// What was answered to the question called `name`.
    pub fn answer_to<'a>(&self, answers: &'a [String], name: &str) -> &'a str {
        self.fields
            .iter()
            .position(|f| f.name == name)
            .and_then(|i| answers.get(i))
            .map_or("", String::as_str)
    }
}

impl FormField {
    /// The option after `answer`, round to the first; `None` when there are none to pick.
    pub fn next_option(&self, answer: &str) -> Option<&String> {
        let now = self.options.iter().position(|o| o == answer);
        self.options.get(now.map_or(0, |i| (i + 1) % self.options.len()))
    }

    /// What the field holds when the window opens: its starting value, or a list's first option.
    pub fn initial(&self) -> String {
        match self.kind {
            FieldKind::Choice if !self.options.contains(&self.default) => {
                self.options.first().cloned().unwrap_or_default()
            }
            _ => self.default.clone(),
        }
    }
}

/// Rewrites every question written the 0.0.11 way as data, in place, and says how many. A
/// `script` that is not exactly Khipu's own wrapper is left as it is (and stays unsupported).
pub fn upgrade_questions(file: &mut super::model::MatchFile) -> usize {
    let mut upgraded = 0;
    for entry in &mut file.entries {
        if let super::model::MatchEntry::Simple(m) = entry
            && !m.is_native_form()
            && let Some(spec) = crate::native_insert::form(m)
        {
            m.vars = vec![spec.questions()];
            upgraded += 1;
        }
    }
    upgraded
}

impl SimpleMatch {
    /// Validate the legacy wrapper against the old trigger before changing it.
    /// The live index, exported document and saved library must agree immediately.
    pub fn rename(&mut self, trigger: &str) {
        if !self.is_native_form()
            && let Some(spec) = crate::native_insert::form(self)
        {
            self.vars = vec![spec.questions()];
        }
        self.trigger = trigger.to_owned();
    }

    pub fn is_native_form(&self) -> bool {
        matches!(self.vars.as_slice(), [var] if var.var_type == QUESTIONS)
    }

    /// The form this match carries, if it is one of ours. See [`FormSpec::of`].
    pub fn as_form(&self) -> Option<FormSpec> {
        FormSpec::of(self)
    }

    /// The match as it is written to disk: a form's argument re-derived from its trigger, so the
    /// two can never disagree. Everything else is written as it is.
    pub fn normalized(&self) -> SimpleMatch {
        if self.is_native_form() {
            return self.clone();
        }
        match self.as_form() {
            Some(spec) => SimpleMatch {
                vars: vec![spec.to_var(&self.trigger)],
                ..self.clone()
            },
            None => self.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::{MatchEntry, MatchFile};

    #[test]
    fn markers_are_found_in_order_and_each_name_once() {
        let text = "Hola [[ cliente ]], sobre [[asunto]]. Gracias, [[cliente]]. [[]] [[a\nb]] [x]";
        assert_eq!(names(text), ["cliente", "asunto"]);
        assert_eq!(
            FormSpec { template: text.into(), ..Default::default() }.filled(|n| n.to_uppercase()),
            "Hola CLIENTE, sobre ASUNTO. Gracias, CLIENTE. [[]] [[a\nb]] [x]"
        );
        assert_eq!(rename("[[a]] y [[ a ]] y [[b]]", "a", "c"), "[[c]] y [[c]] y [[b]]");
    }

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
        let mut answers = spec.initial_answers();
        assert_eq!(answers, ["", "Formal"]);
        answers[0] = "Ana".into();
        assert_eq!(spec.answered(&answers), "Hola Ana, Formal. Adiós, Ana.");
        assert_eq!(label("cliente"), "Cliente");
        assert_eq!(label("ñandú"), "Ñandú");
    }

    #[test]
    fn the_text_says_which_answers_are_there_and_which_are_not() {
        let named = |name: &str| FormField { name: name.into(), ..Default::default() };
        let spec = FormSpec { template: "¡[[ñu]] y [[b]], [[ñu]]!".into(), fields: vec![named("ñu"), named("b")], date: None };
        let (text, parts) = spec.shown(&["".into(), "té".into()]);
        assert_eq!(text, "¡Ñu y té, Ñu!");
        let parts: Vec<_> = parts.into_iter().map(|part| (&text[part.at], part.question, part.answered)).collect();
        assert_eq!(parts, [("Ñu", Some(0), false), ("té", Some(1), true), ("Ñu", Some(0), false)]);
    }

    #[test]
    fn an_option_gives_way_to_the_next_one_and_the_last_to_the_first() {
        let field = FormField { options: vec!["a".into(), "b".into()], ..Default::default() };
        let next = |answer| field.next_option(answer).map(String::as_str);
        assert_eq!((next("a"), next("b"), next("other")), (Some("b"), Some("a"), Some("a")));
        assert_eq!(FormField::default().next_option("a"), None);
    }

    #[test]
    fn the_trigger_survives_its_trip_through_hex() {
        for trigger in [":cliente", ":ñandú", "\"%&|<>^", ""] {
            assert_eq!(decode_trigger(&encode_trigger(trigger)).as_deref(), Some(trigger));
        }
        assert_eq!(decode_trigger("3"), None);
        assert_eq!(decode_trigger("zz"), None);
    }

    fn form_match(trigger: &str) -> SimpleMatch {
        let spec = FormSpec {
            template: "Hola [[cliente]],\n[[mensaje]]\n[[tono]]".to_string(),
            fields: vec![
                FormField { name: "cliente".into(), ..Default::default() },
                FormField {
                    name: "mensaje".into(),
                    kind: FieldKind::Long,
                    default: "Te escribo por".into(),
                    ..Default::default()
                },
                FormField {
                    name: "tono".into(),
                    kind: FieldKind::Choice,
                    default: "Cercano".into(),
                    options: vec!["Formal".into(), "Cercano".into()],
                },
            ],
            date: None,
        };
        SimpleMatch {
            trigger: trigger.to_string(),
            replace: format!("{{{{{VAR_NAME}}}}}"),
            vars: vec![spec.to_var(trigger)],
            label: Some("Correo".into()),
        }
    }

    #[test]
    fn native_questions_survive_rename_and_v1_exchange_without_losing_answers() {
        use crate::{native_insert, transfer};
        let mut entry = form_match(";original");
        let spec = entry.as_form().unwrap();
        entry.vars = vec![spec.questions()];
        entry.trigger = ";ñuevo".into();
        let mut file = MatchFile::default();
        file.entries.push(MatchEntry::Simple(entry));
        let raw = file.to_string_with_banner().unwrap();
        assert!(raw.contains("khipu.questions"));
        assert!(!raw.contains("script") && !raw.contains("args:") && !raw.contains(".cmd"));
        let back = MatchFile::from_str(&raw).unwrap();
        let MatchEntry::Simple(saved) = &back.entries[0] else { panic!() };
        assert_eq!(native_insert::form(saved).as_ref(), Some(&spec));
        let mut export = transfer::build_export(&back.entries, |_| None, |_| false, |_| true);
        assert_eq!(export.expansions[0].vars, vec![spec.to_var(";ñuevo")]);
        assert!(transfer::prepare_native(&[], &mut export).is_empty());
        let imported = transfer::merge(&[], export);
        let [MatchEntry::Simple(old)] = imported.added.as_slice() else { panic!() };
        assert_eq!(old.vars, vec![spec.questions()]);
        assert_eq!(native_insert::form(old), Some(spec));
    }

    #[test]
    fn unknown_nested_fields_and_lookalike_helpers_are_never_rewritten() {
        let mut entry = form_match(";sample");
        entry.vars[0].params.get_mut("args").unwrap().as_sequence_mut().unwrap()[0] =
            key("other-khipu-form.cmd");
        assert!(entry.as_form().is_none());
        let mut entry = form_match(";sample");
        entry.vars[0].params.get_mut("fields").unwrap().as_mapping_mut().unwrap()
            .insert(key("extra"), key("unknown"));
        assert!(entry.as_form().is_none());
        assert_eq!(entry.normalized(), entry);
    }

    /// Written, read back from the text of a file, and recognised as the same form.
    #[test]
    fn a_form_round_trips_through_the_file() {
        let m = form_match(":cliente");
        let mut file = MatchFile::default();
        file.entries.push(MatchEntry::Simple(m.clone()));
        let text = file.to_string_with_banner().unwrap();
        assert!(text.contains("khipu-form.cmd"), "{text}");
        assert!(text.contains("inject_vars: false"), "{text}");
        let back = MatchFile::from_str(&text).unwrap();
        let MatchEntry::Simple(read) = &back.entries[0] else {
            panic!("a form must load as an expansion the editor can open");
        };
        assert_eq!(read, &m);
        assert_eq!(read.as_form(), m.as_form());
        assert!(back.entries[0].is_safely_editable());
        let spec = read.as_form().unwrap();
        let initial: Vec<String> = spec.fields.iter().map(FormField::initial).collect();
        assert_eq!(initial, ["", "Te escribo por", "Cercano"]);
    }

    #[test]
    fn native_engine_reads_an_existing_library_and_an_older_export_without_recreation() {
        use crate::{native_insert, transfer};
        use crate::yaml::presets::DatePreset;
        let mut old = form_match(";questions");
        old.vars[0].inject_vars = None;
        let library = MatchFile { entries: vec![
            MatchEntry::Simple(SimpleMatch {
                trigger: ";text".into(), label: Some("Texto".into()),
                replace: "Línea uno\n\nLínea dos".into(), vars: vec![],
            }),
            MatchEntry::Simple(SimpleMatch {
                trigger: ";day".into(), label: None, replace: "{{day}}".into(),
                vars: vec![DatePreset::IsoDateOnly.build_var("day", crate::i18n::Lang::Es)],
            }),
            MatchEntry::Simple(old.clone()),
        ], ..MatchFile::default() };
        let export = transfer::build_export(&library.entries, |_| Some("Demo".into()),
            |t| t == ";day", |t| t == ";questions");
        let original = serde_norway::to_string(&export).unwrap();
        let imported = transfer::merge(&[], serde_norway::from_str(&original).unwrap());
        assert_eq!(imported.skipped, 0);
        assert_eq!(imported.off, [";day"]);
        assert_eq!(imported.favorites, [";questions"]);
        assert_eq!(imported.folders.len(), 3);
        assert!(imported.folders.iter().all(|(_, f)| f.as_deref() == Some("Demo")));
        let base = MatchFile::from_str(&library.to_string_with_banner().unwrap()).unwrap();
        for entries in [&base.entries, &imported.added] {
            let [MatchEntry::Simple(text), MatchEntry::Simple(day), MatchEntry::Simple(questions)] =
                entries.as_slice() else { panic!("lost a Khipu expansion") };
            assert_eq!(text.literal_text().as_deref(), Some("Línea uno\n\nLínea dos"));
            assert_eq!(day.literal_text().unwrap().len(), 10);
            assert_eq!(native_insert::form(questions).unwrap(), old.as_form().unwrap());
            assert_eq!(questions.label, old.label);
        }
        old.vars[0].inject_vars = Some(true);
        assert!(native_insert::form(&old).is_none());
    }

    /// The start-up rewrite: old questions become data with the same text, blanks and date; a
    /// lookalike script is left alone; and a second pass has nothing left to do.
    #[test]
    fn old_questions_are_rewritten_as_data_once_and_lookalikes_are_not() {
        let mut lookalike = form_match(";otro");
        lookalike.vars[0].params
            .insert(key("args"), Value::Sequence(vec![Value::String("other.cmd".into()), Value::String("00".into())]));
        let old = form_match(";pedido");
        let before = crate::native_insert::form(&old).unwrap();
        let mut file = MatchFile {
            entries: vec![MatchEntry::Simple(old), MatchEntry::Simple(lookalike.clone())],
            ..Default::default()
        };
        assert_eq!(upgrade_questions(&mut file), 1);
        let MatchEntry::Simple(new) = &file.entries[0] else { panic!() };
        assert!(new.is_native_form());
        assert_eq!(crate::native_insert::form(new), Some(before));
        let MatchEntry::Simple(kept) = &file.entries[1] else { panic!() };
        assert_eq!(kept, &lookalike);
        assert_eq!(upgrade_questions(&mut file), 0);
    }

    /// A form saved before `inject_vars` was written still opens as one, and a variable with a key
    /// Khipu does not know keeps the whole expansion out of the editor, and the key in the file.
    #[test]
    fn a_var_key_khipu_does_not_know_is_kept() {
        let mut old = form_match(":cliente");
        old.vars[0].inject_vars = None;
        assert!(old.as_form().is_some());

        let yaml = "matches:\n- trigger: ':x'\n  replace: '{{a}} {{b}}'\n  vars:\n  - name: a\n    type: clipboard\n  - name: b\n    type: echo\n    depends_on: [a]\n    params: {echo: hola}\n";
        let file = MatchFile::from_str(yaml).unwrap();
        assert!(matches!(file.entries[0], MatchEntry::Advanced(_)));
        assert!(file.to_string_with_banner().unwrap().contains("depends_on"));
    }

    /// Renaming a legacy question must keep it usable before and after a restart.
    #[test]
    fn the_argument_follows_the_trigger_when_written() {
        let mut m = form_match(":cliente");
        let spec = m.as_form().unwrap();
        m.rename("//cliente");
        assert!(m.is_native_form());
        assert_eq!(crate::native_insert::form(&m).as_ref(), Some(&spec));
        let mut file = MatchFile::default();
        file.entries.push(MatchEntry::Simple(m));
        let text = file.to_string_with_banner().unwrap();
        assert!(!text.contains("script") && !text.contains(".cmd"));
        assert!(!text.contains(&encode_trigger(":cliente")), "{text}");
        let back = MatchFile::from_str(&text).unwrap();
        let MatchEntry::Simple(saved) = &back.entries[0] else { panic!() };
        assert_eq!(crate::native_insert::form(saved), Some(spec));
    }

    /// Anything added by hand that this module does not write keeps the match out of the editor,
    /// which would otherwise drop it on the next save.
    #[test]
    fn a_hand_added_parameter_makes_it_something_else() {
        let mut m = form_match(":c");
        m.vars[0].params.insert(key("debug"), Value::Bool(true));
        assert_eq!(m.as_form(), None);
        assert!(!MatchEntry::Simple(m).is_safely_editable());
    }

    /// A variable marker is found with any spacing inside its braces, and only under its own name.
    #[test]
    fn a_variable_is_found_by_its_own_name() {
        assert_eq!(var_markers("{{a}}{{ a }}{{ab}}{{a", "a"), [0..5, 5..12]);
    }

    /// The date rides along in the form, is read back as the same variable, and is written where
    /// its marker is.
    #[test]
    fn the_date_is_put_in_where_its_marker_is() {
        let mut m = form_match(":c");
        let mut spec = m.as_form().unwrap();
        spec.template = "[[cliente]], {{fecha}}".into();
        spec.fields.truncate(1);
        spec.date = Some(super::super::presets::DatePreset::IsoDateOnly.build_var("fecha", crate::i18n::Lang::Es));
        m.vars = vec![spec.to_var(":c")];
        let back = m.as_form().unwrap();
        assert_eq!(back, spec);
        let today = crate::datefmt::sample("%Y-%m-%d", None, crate::i18n::Lang::Es);
        assert_eq!(back.filled(|n| n.to_uppercase()), format!("CLIENTE, {today}"));
    }
}
