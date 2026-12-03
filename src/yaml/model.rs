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

//! The shape of `base.yml`, and the promise printed at the top of it.
//!
//! That banner says Khipu preserves any match it cannot show in its interface, and this
//! module is where that is kept or broken. Two mechanisms hold it:
//!
//! - `MatchEntry::Advanced` carries anything the form cannot represent — shell commands, regex
//!   triggers, per-app rules — as its original `Value`, untouched, and writes it back out
//!   unchanged. `is_safely_editable` is what the interface asks before offering to edit a row.
//! - `MatchFile::extra_top_level` does the same for keys beside `matches:` that we know nothing
//!   about, such as `global_vars`.
//! - `MatchFile::off_kept` and `off_top_level` do both for `_disabled.yml`, the file of expansions
//!   switched off, which gets the same promise in a banner of its own.
//!
//! Which is why a `matches:` that is neither a list nor absent is a hard error rather than an empty
//! file: taking it for "no expansions" and saving over it would delete everything the user had,
//! under a banner promising the opposite. An absent or null `matches:` is genuinely empty and
//! loads fine.

use crate::i18n::Strings;
use serde::{Deserialize, Serialize};
use serde_norway::{Mapping, Value};
use std::collections::BTreeSet;

/// A `vars:` entry inside a match, e.g. the "current date" variable.
///
/// Any other key (`depends_on`, ...) makes the whole match fail to read as simple, so it is kept
/// as `Advanced` rather than losing that key on the next save.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VarEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub var_type: String,
    #[serde(default, skip_serializing_if = "Mapping::is_empty")]
    pub params: Mapping,
    /// Whether espanso puts the values of other variables into `{{...}}` found in `params`. It does
    /// unless told not to, and fails the whole expansion when a name is not a variable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inject_vars: Option<bool>,
}

impl VarEntry {
    pub fn param_str(&self, key: &str) -> Option<&str> {
        self.params.get(key)?.as_str()
    }
}

/// A match the GUI fully understands and can edit with a simple form.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimpleMatch {
    pub trigger: String,
    pub replace: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<VarEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl SimpleMatch {
    /// If this match is a text the editor shows as it is — with, at most, the date in it, one
    /// variable named in the text — returns `Some` of that date, or `Some(None)` for a plain text.
    /// `None` for anything else in `vars`.
    ///
    /// The date is a `date` variable with only the parameters the editor writes. It stays
    /// espanso's to fill in, which is why a text with no blanks is saved this way rather than as a
    /// form.
    pub fn text_vars(&self) -> Option<Option<&VarEntry>> {
        match self.vars.as_slice() {
            [] => Some(None),
            [var] if is_editor_date(var) && var.inject_vars.is_none() && self.names(var) => Some(Some(var)),
            _ => None,
        }
    }

    /// The date this text holds, if it holds one. See [`text_vars`](Self::text_vars).
    pub fn as_date_var(&self) -> Option<&VarEntry> {
        self.text_vars()?
    }

    /// Whether the text has `var`'s `{{name}}` in it.
    fn names(&self, var: &VarEntry) -> bool {
        !super::form::var_markers(&self.replace, &var.name).is_empty()
    }

    /// This match without what was last copied, if Khipu wrote it with that: the same text, with
    /// the marker turned into a question of the same name, so it becomes a form. `None` for every
    /// other match. See [`super::form`] for why espanso's `clipboard` variable had to go.
    ///
    /// Only the shapes Khipu itself wrote — a text with what was copied and, at most, the date — are
    /// rewritten. A form with it is read as one already without it, and is rewritten whenever the
    /// file is.
    pub fn without_copied(&self) -> Option<SimpleMatch> {
        let (mut copied, mut date) = (None, None);
        for var in &self.vars {
            let slot = match var.var_type.as_str() {
                "clipboard" if var.params.is_empty() => &mut copied,
                _ if is_editor_date(var) => &mut date,
                _ => return None,
            };
            if !self.names(var) || var.inject_vars.is_some() || slot.is_some() {
                return None;
            }
            *slot = Some(var);
        }
        let copied = copied?;
        if date.is_some_and(|d| d.name == copied.name) {
            return None;
        }
        let template = super::form::copied_to_blank(&self.replace, &copied.name);
        let spec = super::form::FormSpec {
            fields: super::form::names(&template)
                .into_iter()
                .map(|name| super::form::FormField { name, ..Default::default() })
                .collect(),
            template,
            date: date.cloned(),
        };
        Some(SimpleMatch {
            vars: vec![spec.to_var(&self.trigger)],
            replace: format!("{{{{{}}}}}", super::form::VAR_NAME),
            ..self.clone()
        })
    }

    /// Whether the whole of this text is the date, the way date expansions were made before a date
    /// could sit inside a text.
    pub fn is_only_date(&self) -> bool {
        self.as_date_var()
            .is_some_and(|var| self.replace.trim() == format!("{{{{{}}}}}", var.name))
    }

    /// The text espanso would insert for this match, when it can be known for certain without
    /// asking espanso: plain text, or one date we format letter for letter the way espanso does.
    ///
    /// `None` for everything else, which the launcher hands to espanso instead: other kinds of
    /// `vars`, a `{{...}}` that could name a global var, the `$|$` cursor mark, a date code, time
    /// zone, language or parameter that [`crate::datefmt`] does not reproduce.
    pub fn literal_text(&self) -> Option<String> {
        if self.vars.is_empty() {
            let plain = !self.replace.contains("{{") && !self.replace.contains("$|$");
            return plain.then(|| self.replace.clone());
        }
        let var = self.text_vars()??;
        let format = var.param_str("format")?;
        let tz = var.param_str("tz");
        let locale = var.param_str("locale");
        let known_params = var.params.keys().all(|key| {
            matches!(key.as_str(), Some("format" | "tz" | "locale"))
        });
        let known_locale = locale.is_none_or(|tag| {
            crate::datefmt::locale_tag(crate::datefmt::lang_from_locale_tag(Some(tag))) == tag
        });
        if !known_params
            || !known_locale
            || !tz.is_none_or(|tz| tz.eq_ignore_ascii_case("UTC"))
            || !crate::datefmt::understands(format)
        {
            return None;
        }
        let date = crate::datefmt::sample(format, tz, crate::datefmt::lang_from_locale_tag(locale));
        let mut text = self.replace.clone();
        for range in super::form::var_markers(&self.replace, &var.name).into_iter().rev() {
            text.replace_range(range, "\u{0}");
        }
        let plain = !text.contains("{{") && !text.contains("$|$");
        plain.then(|| text.replace('\u{0}', &date))
    }
}

/// One entry of `matches:`. Anything the GUI doesn't fully understand (plural `triggers:`,
/// `regex:`, per-app conditionals, unknown extra fields, ...) is kept as an opaque, untouched
/// value so editing OTHER matches can never corrupt it.
#[derive(Debug, Clone)]
pub enum MatchEntry {
    Simple(SimpleMatch),
    Advanced(Value),
}

impl MatchEntry {
    /// Identity used for bookkeeping (folder assignment, selection, lookups). Never translated, so
    /// switching languages can't silently detach an expansion from its folder.
    ///
    /// Borrowed rather than cloned: the list re-derives itself from these on every rebuild, and at
    /// a few thousand expansions an allocation per entry per pass is real work for no gain.
    pub fn trigger_str(&self) -> &str {
        match self {
            MatchEntry::Simple(m) => m.trigger.as_str(),
            MatchEntry::Advanced(v) => v.get("trigger").and_then(Value::as_str).unwrap_or(""),
        }
    }

    /// The name the user gave it, kept in espanso's own `label` key. `None` for one without a name,
    /// and for a name that is only spaces: shown, that would be a gap where the text should start.
    pub fn name(&self) -> Option<&str> {
        let label = match self {
            MatchEntry::Simple(m) => m.label.as_deref(),
            MatchEntry::Advanced(v) => v.get("label").and_then(Value::as_str),
        };
        label.map(str::trim).filter(|name| !name.is_empty())
    }

    /// Owned form of [`trigger_str`], for the places that need to keep it past the borrow.
    pub fn trigger_label(&self) -> String {
        self.trigger_str().to_string()
    }

    /// Whether this is a date expansion, whose [`preview`](Self::preview) is what it writes right
    /// now and so changes as the clock does.
    pub fn is_live(&self) -> bool {
        matches!(self, MatchEntry::Simple(m) if m.is_only_date())
    }

    pub fn preview(&self, t: &'static Strings) -> String {
        match self {
            MatchEntry::Simple(m) => {
                if let Some(var) = m.as_date_var().filter(|_| m.is_only_date()) {
                    // What it writes right now ("22/11/2026") rather than the strftime pattern
                    // that produces it, which means nothing to the people this list is for. The
                    // screens draw it as a pill led by a clock; see [`Self::is_live`].
                    super::presets::sample_of(var)
                } else if let Some(form) = m.as_form() {
                    // The text with its blanks showing, so a form reads as the message it writes.
                    form.template.chars().map(|c| if c == '\n' { ' ' } else { c }).collect()
                } else if m.text_vars().is_none() {
                    t.preview_advanced_vars.to_string()
                } else {
                    m.replace
                        .chars()
                        .map(|c| if c == '\n' { ' ' } else { c })
                        .collect()
                }
            }
            MatchEntry::Advanced(_) => t.preview_advanced.to_string(),
        }
    }

    /// Whether the simple form can safely rewrite this match's `replace`/`vars` without losing
    /// anything. A text with, at most, the date in it qualifies, and so
    /// does one of our own forms (see [`super::form`]); a match with other kinds of `vars` (shell
    /// commands, espanso's own forms, ...) round-trips fine when left untouched, but our form
    /// doesn't model those, so it must not be allowed to silently drop them on save.
    pub fn is_safely_editable(&self) -> bool {
        match self {
            MatchEntry::Simple(m) => m.text_vars().is_some() || m.as_form().is_some(),
            MatchEntry::Advanced(_) => false,
        }
    }
}

/// Internal shape used only to classify+round-trip a `matches:` entry. `extra` catches any field
/// the GUI doesn't model; if it's non-empty after parsing, the entry is treated as Advanced.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SimpleMatchRaw {
    trigger: String,
    replace: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    vars: Vec<VarEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(flatten)]
    extra: Mapping,
}

fn classify(value: &Value) -> MatchEntry {
    if let Ok(raw) = serde_norway::from_value::<SimpleMatchRaw>(value.clone()) {
        if raw.extra.is_empty() {
            return MatchEntry::Simple(SimpleMatch {
                trigger: raw.trigger,
                replace: raw.replace.replace("\r\n", "\n"),
                vars: raw.vars,
                label: raw.label,
            });
        }
    }
    MatchEntry::Advanced(value.clone())
}

/// A `date` variable as the editor writes one: a format, and at most a time zone and a language.
fn is_editor_date(var: &VarEntry) -> bool {
    var.var_type == "date"
        && var.param_str("format").is_some()
        && var.params.keys().all(|k| matches!(k.as_str(), Some("format" | "tz" | "locale")))
}

/// The text with Windows line endings, the way espanso has to receive it. When it pastes, it puts
/// the text on the clipboard byte for byte, and a lone LF shows as nothing in plain Win32 edit
/// boxes, gluing paragraphs together; when it types, it splits on CRLF just the same. Khipu reads
/// the file back with plain LF, which is what its editor and the launcher work with.
///
/// A line break at the very end goes: it would leave the caret on a new line below the text
/// instead of right after its last word. Trailing spaces stay; those are the user's to choose.
pub fn windows_lines(text: &str) -> String {
    text.trim_end_matches(['\r', '\n']).replace("\r\n", "\n").replace('\n', "\r\n")
}

fn to_value(entry: &MatchEntry) -> Value {
    match entry {
        MatchEntry::Simple(m) => {
            // A form's argument is re-derived from its trigger here, the one door every match
            // leaves by. See [`super::form`].
            let m = m.normalized();
            let raw = SimpleMatchRaw {
                trigger: m.trigger,
                replace: windows_lines(&m.replace),
                vars: m.vars,
                label: m.label,
                extra: Mapping::new(),
            };
            serde_norway::to_value(&raw).expect("SimpleMatchRaw always serializes")
        }
        MatchEntry::Advanced(v) => v.clone(),
    }
}

/// A whole `*.yml` match file: our editable list of matches, plus any top-level keys we don't
/// touch (e.g. `global_vars:`, `imports:`) preserved exactly as read.
///
/// Read from disk it is the whole library, and that is two files: `base.yml` and the expansions
/// that are switched off, in [`OFF_FILE`] beside it. In memory they are one list — `entries` holds
/// both, and `off` says which are off — so that everything that looks a trigger up (the duplicate
/// check, folders, the editor, an import) sees an expansion that is off exactly as it sees one that
/// is on. Only [`split`](Self::split) tells them apart, on the way back to disk.
#[derive(Debug, Clone, Default)]
pub struct MatchFile {
    pub entries: Vec<MatchEntry>,
    pub extra_top_level: Mapping,
    /// Triggers of the expansions that are switched off. Only ever names a `Simple` entry.
    pub off: BTreeSet<String>,
    /// What the file of switched-off expansions holds that is not an expansion this app shows: a
    /// match the form cannot edit, or a second copy of a trigger `base.yml` already has. Written
    /// back to that file untouched, never shown and never switched on — the same promise
    /// `Advanced` keeps for `base.yml`.
    pub off_kept: Vec<Value>,
    /// Top-level keys of that file other than `matches:`, kept as read.
    pub off_top_level: Mapping,
}

/// Where the switched-off expansions live, beside `base.yml`.
///
/// Espanso loads every file in its `match` folder **except** the ones whose name starts with an
/// underscore — its documented way to keep a file it should not read. So these are still a match
/// file in espanso's own format, readable and movable by hand, and none of them fires.
pub const OFF_FILE: &str = "_disabled.yml";

/// Whether `text` has a character from the Devanagari block, which only the system's Devanagari
/// face can draw. See [`crate::fonts`].
pub fn has_devanagari(text: &str) -> bool {
    text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
}

impl MatchFile {
    /// Rewrites every expansion Khipu wrote with what was last copied, the marker turned into a
    /// question (see [`SimpleMatch::without_copied`]). Returns how many changed, so the caller
    /// knows whether the file needs writing.
    pub fn retire_copied(&mut self) -> usize {
        let mut changed = 0;
        for entry in &mut self.entries {
            let MatchEntry::Simple(m) = entry else { continue };
            let legacy_form = m.as_form().is_some() && m.vars[0].params.contains_key("copied");
            let new = if legacy_form { Some(m.normalized()) } else { m.without_copied() };
            if let Some(new) = new {
                *m = new;
                changed += 1;
            }
        }
        changed
    }

    /// Whether anything the list shows needs the Devanagari face: an expansion written in it, or a
    /// date that spells its month in Hindi. The face is otherwise loaded only for a Hindi interface,
    /// and without it these come out as rows of empty boxes.
    pub fn wants_devanagari(&self) -> bool {
        self.entries.iter().any(|entry| match entry {
            MatchEntry::Simple(m) => {
                has_devanagari(&m.trigger)
                    || has_devanagari(&m.replace)
                    || m.label.as_deref().is_some_and(has_devanagari)
                    // A form keeps its text in its variable, not in `replace`.
                    || m.as_form().is_some_and(|form| form.has_devanagari())
                    || m.vars.iter().any(|var| {
                        crate::datefmt::lang_from_locale_tag(var.param_str("locale"))
                            == crate::i18n::Lang::Hi
                            && var.param_str("locale").is_some()
                    })
            }
            MatchEntry::Advanced(_) => {
                has_devanagari(entry.trigger_str()) || entry.name().is_some_and(has_devanagari)
            }
        })
    }

    pub fn from_str(contents: &str) -> Result<Self, serde_norway::Error> {
        let root: Value = serde_norway::from_str(contents)?;
        let mut top = match root {
            Value::Mapping(m) => m,
            Value::Null => Mapping::new(),
            other => {
                // Not a mapping at all: treat the whole thing as unparseable rather than guessing.
                use serde::de::Error as _;
                return Err(serde_norway::Error::custom(format!(
                    "unexpected top-level shape in match file: {other:?}"
                )));
            }
        };

        let matches_key = Value::String("matches".to_string());
        let entries = match top.remove(&matches_key) {
            Some(Value::Sequence(seq)) => seq.iter().map(classify).collect(),
            // `matches:` with nothing under it, or no key at all. An empty file is a fine file.
            Some(Value::Null) | None => Vec::new(),
            // Anything else is refused rather than read as "no matches", for the same reason the
            // root shape above is. `remove` has already taken the value out, so it would not
            // survive in `extra_top_level` either: the next save would write `matches: []` over
            // whatever was there. Forgetting the leading `-` on a hand-edited entry is all it takes
            //
            //     matches:
            //       trigger: ":hi"
            //       replace: hola
            //
            // to turn every expansion in the file into a mapping — and the banner this very module
            // writes promises that anything it cannot show is preserved.
            Some(other) => {
                use serde::de::Error as _;
                return Err(serde_norway::Error::custom(format!(
                    "`matches:` is not a list: {other:?}"
                )));
            }
        };

        Ok(MatchFile {
            entries,
            extra_top_level: top,
            ..Default::default()
        })
    }

    pub fn is_off(&self, trigger: &str) -> bool {
        self.off.contains(trigger)
    }

    /// Takes in the file of switched-off expansions, read on its own with [`from_str`].
    ///
    /// Each expansion this app shows joins `entries` and is marked off. Anything else stays in
    /// `off_kept`, including an expansion whose trigger `base.yml` already has: the one that fires
    /// wins, and the other is kept where it was rather than dropped, since it may not say the same.
    /// One that says exactly the same is dropped: that is what a save interrupted between its two
    /// files leaves behind (see [`save`](super::io::save)), and keeping it would carry a dead copy
    /// along for ever.
    ///
    /// [`from_str`]: Self::from_str
    pub fn take_off_file(&mut self, file: MatchFile) {
        for entry in file.entries {
            if let MatchEntry::Simple(m) = &entry {
                let same = |e: &MatchEntry| matches!(e, MatchEntry::Simple(b) if b == m);
                if self.entries.iter().any(same) {
                    continue;
                }
            }
            match entry {
                MatchEntry::Simple(m)
                    if !m.trigger.trim().is_empty()
                        && !self.entries.iter().any(|e| e.trigger_str() == m.trigger) =>
                {
                    self.off.insert(m.trigger.clone());
                    self.entries.push(MatchEntry::Simple(m));
                }
                other => self.off_kept.push(to_value(&other)),
            }
        }
        self.off_top_level = file.extra_top_level;
    }

    /// The two files this library is written to: what espanso loads, and what is switched off.
    pub fn split(&self) -> (MatchFile, MatchFile) {
        let (off, on): (Vec<&MatchEntry>, Vec<&MatchEntry>) = self
            .entries
            .iter()
            .partition(|e| matches!(e, MatchEntry::Simple(m) if self.off.contains(&m.trigger)));
        let base = MatchFile {
            entries: on.into_iter().cloned().collect(),
            extra_top_level: self.extra_top_level.clone(),
            ..Default::default()
        };
        let mut off_entries: Vec<MatchEntry> = off.into_iter().cloned().collect();
        off_entries.extend(self.off_kept.iter().cloned().map(MatchEntry::Advanced));
        let off_file = MatchFile {
            entries: off_entries,
            extra_top_level: self.off_top_level.clone(),
            ..Default::default()
        };
        (base, off_file)
    }

    /// Moves the off mark with a trigger that changes, the way the folder assignment moves.
    pub fn rename_trigger(&mut self, old: &str, new: &str) {
        self.rename_triggers([(old, new)]);
    }

    /// The same for many renames made at once. Every mark is lifted before any is set down, so a
    /// chain — `:a` becomes `:b` while `:b` becomes `:c` — moves each mark one step and no further.
    pub fn rename_triggers<'a>(&mut self, renames: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let moving: Vec<(&str, &str)> = renames
            .into_iter()
            .filter(|(old, new)| old != new && self.off.contains(*old))
            .collect();
        for (old, _) in &moving {
            self.off.remove(*old);
        }
        for (_, new) in moving {
            self.off.insert(new.to_string());
        }
    }

    /// Forgets the mark of every trigger that is no longer in the list, so an expansion made later
    /// with the same trigger is not born switched off.
    pub fn prune_off(&mut self) {
        let present: std::collections::HashSet<&str> =
            self.entries.iter().map(MatchEntry::trigger_str).collect();
        self.off.retain(|t| present.contains(t.as_str()));
    }

    /// The file of switched-off expansions as text, with a banner of its own saying why espanso
    /// leaves it alone.
    pub fn to_string_as_off_file(&self) -> Result<String, serde_norway::Error> {
        let body = self.body()?;
        Ok(format!(
            "# Expansions switched off in Khipu. Espanso does not load files whose name\n\
             # starts with an underscore, so none of these fire. Turn them back on in the app.\n\
             # https://espanso.org/docs/\n\n{body}"
        ))
    }

    fn body(&self) -> Result<String, serde_norway::Error> {
        let mut root = Mapping::new();
        let seq: Vec<Value> = self.entries.iter().map(to_value).collect();
        root.insert(Value::String("matches".to_string()), Value::Sequence(seq));
        for (k, v) in &self.extra_top_level {
            root.insert(k.clone(), v.clone());
        }
        serde_norway::to_string(&Value::Mapping(root))
    }

    pub fn to_string_with_banner(&self) -> Result<String, serde_norway::Error> {
        let body = self.body()?;
        Ok(format!(
            // Kept in English regardless of interface language: this is a comment inside a shared
            // config file that a colleague or a support engineer may open on any machine.
            "# Managed by Khipu — you can still edit this file by hand;\n\
             # Khipu preserves any match it cannot show in its interface.\n\
             # https://espanso.org/docs/\n\n{body}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn literal(yaml: &str) -> Option<String> {
        let mf = MatchFile::from_str(yaml).expect("loads");
        match &mf.entries[0] {
            MatchEntry::Simple(m) => m.literal_text(),
            MatchEntry::Advanced(_) => panic!("{yaml:?} should be simple"),
        }
    }

    /// What the launcher pastes itself, and what it has to leave to espanso because only espanso
    /// knows what it would come out as.
    #[test]
    fn the_launcher_pastes_only_what_it_can_write_exactly() {
        assert_eq!(
            literal("matches:\n  - trigger: \":sig\"\n    replace: |-\n      Saludos,\n      Alex\n"),
            Some("Saludos,\nAlex".to_string())
        );
        // A global var, and the cursor mark.
        assert_eq!(literal("matches:\n  - trigger: \":g\"\n    replace: \"{{nombre}}\"\n"), None);
        assert_eq!(literal("matches:\n  - trigger: \":c\"\n    replace: \"<b>$|$</b>\"\n"), None);

        let date = |params: &str| {
            literal(&format!(
                "matches:\n  - trigger: \":d\"\n    replace: \"{{{{d}}}}\"\n    vars:\n      - name: d\n        type: date\n        params:\n{params}"
            ))
        };
        let iso = date("          format: \"%Y-%m-%d\"\n").expect("our preset");
        assert_eq!(iso.len(), 10);
        assert_eq!(&iso[4..5], "-");
        assert!(date("          format: \"%B %-d, %Y\"\n          locale: es-ES\n").is_some());
        assert!(date("          format: \"%Y\"\n          tz: UTC\n").is_some());
        // A code we do not model, a zone we do not model, a language we do not have, a parameter
        // we do not know.
        assert_eq!(date("          format: \"%j\"\n"), None);
        assert_eq!(date("          format: \"%Y\"\n          tz: Europe/Madrid\n"), None);
        assert_eq!(date("          format: \"%B\"\n          locale: fr-FR\n"), None);
        assert_eq!(date("          format: \"%Y\"\n          offset: 86400\n"), None);
    }

    #[test]
    fn an_empty_matches_key_is_an_empty_file_and_nothing_worse() {
        for text in ["matches:\n", "matches: []\n", "# nothing here\n", ""] {
            let mf = MatchFile::from_str(text)
                .unwrap_or_else(|e| panic!("{text:?} should load: {e}"));
            assert!(mf.entries.is_empty());
        }
    }

    #[test]
    fn matches_that_is_not_a_list_is_refused_instead_of_emptied() {
        // The leading `-` forgotten while hand-editing. This used to load as zero matches without
        // a word, and the next save wrote `matches: []` over it.
        let text = "matches:\n  trigger: \":hi\"\n  replace: hola\n";
        assert!(MatchFile::from_str(text).is_err());
        // A scalar is refused the same way.
        assert!(MatchFile::from_str("matches: hola\n").is_err());
    }

    #[test]
    fn a_list_still_loads_and_keeps_the_other_top_level_keys() {
        let text = "imports:\n  - other.yml\nmatches:\n  - trigger: \":hi\"\n    replace: hola\n";
        let mf = MatchFile::from_str(text).unwrap();
        assert_eq!(mf.entries.len(), 1);
        assert_eq!(mf.entries[0].trigger_str(), ":hi");
        assert!(mf
            .extra_top_level
            .contains_key(Value::String("imports".to_string())));
    }

    /// Blank lines between paragraphs reach espanso as CRLF, which is what survives a paste into
    /// any Windows app, and come back to the editor as plain LF.
    #[test]
    fn paragraphs_go_out_with_windows_line_endings_and_come_back_plain() {
        let mut mf = MatchFile::default();
        mf.entries.push(MatchEntry::Simple(SimpleMatch {
            trigger: ":p".into(),
            replace: "Uno.\n\nDos.\r\nTres.\n\r\n".into(),
            vars: Vec::new(),
            label: None,
        }));
        let text = mf.to_string_with_banner().unwrap();
        let raw: Value = serde_norway::from_str(&text).unwrap();
        // The breaks at the end go, so the caret stays right after the last word.
        assert_eq!(raw["matches"][0]["replace"].as_str(), Some("Uno.\r\n\r\nDos.\r\nTres."));
        assert_eq!(windows_lines("Hola \n"), "Hola ");
        match &MatchFile::from_str(&text).unwrap().entries[0] {
            MatchEntry::Simple(m) => assert_eq!(m.replace, "Uno.\n\nDos.\nTres."),
            MatchEntry::Advanced(_) => panic!("should stay simple"),
        }
    }

    #[test]
    fn a_chain_of_renames_moves_each_off_mark_one_step() {
        let mut mf = MatchFile::default();
        mf.off.insert(":a".to_string());
        mf.rename_triggers([(":a", ":b"), (":b", ":c")]);
        assert_eq!(mf.off.iter().collect::<Vec<_>>(), [":b"]);
    }
}
