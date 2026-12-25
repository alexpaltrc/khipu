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

//! Trying a trigger inside Khipu: what the box in Ajustes and the one of the welcome do with what is
//! typed in them, with the same matcher as typing anywhere else.
//!
//! Only text typed and committed reaches the matcher: a paste, a caret that moved or a box that was
//! left starts the trigger over. The greeting is never published to other applications or written to
//! the library.
//!
//! **Not here:** the box itself.

use crate::i18n::Lang;
use crate::yaml::model::{MatchEntry, MatchFile};
use khipu_typing::{Run, Triggers};
use std::time::Duration;

/// What the trial expansion produces. The trigger is the app's own name, so the first expansion
/// anybody sees says whose it is; the text is a greeting in the language Khipu speaks, so the first
/// thing it types for somebody is in their own words.
pub const PROBE_TRIGGER: &str = ";khipu";

#[cfg_attr(not(test), expect(dead_code, reason = "for the trial screen"))]
pub fn probe_reply(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "¡Hola!",
        Lang::En => "Hi there!",
        Lang::Fil => "Kumusta!",
        Lang::Hi => "नमस्ते!",
    }
}

#[derive(Default)]
pub struct Trial {
    /// What the box holds.
    pub text: String,
    caret: Option<usize>,
    run: Run,
    index: Option<Triggers>,
}

/// What a trial expands.
#[derive(Clone, Copy)]
#[cfg_attr(not(test), expect(dead_code, reason = "for the trial screen"))]
pub enum Source<'a> {
    Library(&'a MatchFile),
    Welcome(Lang),
}

/// What just happened to the box.
#[cfg_attr(not(test), expect(dead_code, reason = "for the trial screen"))]
pub struct Edit<'a> {
    /// What was typed, if typing is all that happened, the box has the keyboard and Khipu is not
    /// paused; empty when nothing was. Typing is a letter from the keyboard or text an input method
    /// commits. `None` for all else that can happen to a box: pasting, cutting or dropping text,
    /// composing not yet committed, pressing the pointer in it, its window losing the keyboard, and
    /// any key [`restarts`] names.
    pub typed: Option<&'a str>,
    /// Where the caret is now, in chars; `None` with something selected.
    pub caret: Option<usize>,
    /// The box took the keyboard just now.
    pub entered: bool,
    /// Its text is not what it was.
    pub changed: bool,
}

/// Whether a key, named as GPUI names them, starts the trigger over in the box, as it does typing
/// anywhere else: the ones that move the caret or erase, and anything held with Ctrl.
#[cfg_attr(not(test), expect(dead_code, reason = "for the trial screen"))]
pub fn restarts(key: &str, ctrl: bool) -> bool {
    const KEYS: [&str; 12] =
        ["left", "right", "up", "down", "home", "end", "pageup", "pagedown", "backspace", "delete", "tab", "enter"];
    ctrl || KEYS.contains(&key)
}

/// Whether the box of the welcome holds something no longer on its way to the trigger, `unchanged`
/// for long enough that whoever typed it has stopped to wait.
///
/// A strict beginning of the trigger is somebody still typing, however long it sits. Anything else
/// is another word, or the whole trigger left standing: it is replaced on its last letter, so one
/// still in sight was not recognised.
#[cfg_attr(not(test), expect(dead_code, reason = "for the trial screen"))]
pub fn went_astray(probe: &str, expanded: bool, unchanged: Duration) -> bool {
    let typed = probe.trim();
    let on_its_way = PROBE_TRIGGER.starts_with(typed) && typed != PROBE_TRIGGER;
    !expanded && !on_its_way && unchanged >= PATIENCE
}

pub const PATIENCE: Duration = Duration::from_millis(1500);

impl Trial {
    pub fn invalidate(&mut self) {
        self.index = None;
        self.run.reset();
    }

    /// Expands what `edit` completed, in [`Self::text`]. Returns where the caret goes, in chars, when
    /// it expanded anything.
    #[cfg_attr(not(test), expect(dead_code, reason = "for the trial screen"))]
    pub fn read(&mut self, edit: Edit<'_>, source: Source<'_>) -> Option<usize> {
        let previous = std::mem::replace(&mut self.caret, edit.caret);
        let (Some(typed), Some(caret)) = (edit.typed, edit.caret) else {
            self.run.reset();
            return None;
        };
        if previous != caret.checked_sub(typed.chars().count()) || edit.entered {
            self.run.reset();
        }
        if typed.is_empty() || !edit.changed {
            return None;
        }
        let end = self.text.char_indices().nth(caret).map_or(self.text.len(), |(at, _)| at);
        let Some(before) = self.text[..end].strip_suffix(typed) else {
            self.run.reset();
            return None;
        };
        let mut at = before.len();
        let index = self.index.get_or_insert_with(|| match source {
            Source::Welcome(_) => Triggers::new([(0, PROBE_TRIGGER)]),
            Source::Library(file) => Triggers::new(file.entries.iter().enumerate().filter_map(
                |(i, e)| match e {
                    MatchEntry::Simple(m)
                        if !file.is_off(&m.trigger) && m.literal_text().is_some() =>
                    {
                        Some((i, m.trigger.as_str()))
                    }
                    _ => None,
                },
            )),
        });
        let mut changed = false;
        for c in typed.chars() {
            at += c.len_utf8();
            let Some(hit) = self.run.push(c, index) else {
                continue;
            };
            let value = match source {
                Source::Welcome(lang) => probe_reply(lang).to_owned(),
                Source::Library(file) => {
                    let Some(MatchEntry::Simple(m)) = file.entries.get(hit.rule) else {
                        continue;
                    };
                    let Some(text) = m.literal_text() else {
                        continue;
                    };
                    text
                }
            };
            let value = crate::native_insert::expansion_lines(&value);
            if value.is_empty() {
                continue;
            }
            let stop = at - hit.separator_bytes;
            let Some(prefix) = self.text[..stop].strip_suffix(&hit.original) else {
                continue;
            };
            let start = prefix.len();
            self.text.replace_range(start..stop, &value);
            at = start + value.len() + hit.separator_bytes;
            changed = true;
        }
        if changed {
            self.caret = Some(self.text[..at].chars().count());
        }
        self.caret.filter(|_| changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts `typed` at the end of the box, as typing it would.
    fn write(trial: &mut Trial, typed: &str, counts: bool) -> Option<usize> {
        write_in(trial, typed, counts, Source::Welcome(Lang::En))
    }

    fn write_in(trial: &mut Trial, typed: &str, counts: bool, source: Source<'_>) -> Option<usize> {
        trial.text.push_str(typed);
        let caret = Some(trial.text.chars().count());
        let edit = Edit { typed: counts.then_some(typed), caret, entered: false, changed: true };
        trial.read(edit, source)
    }

    #[test]
    fn welcome_expands_only_committed_input_in_each_language() {
        for lang in Lang::ALL {
            let mut trial = Trial { caret: Some(0), ..Default::default() };
            let mut write = |typed, counts| write_in(&mut trial, typed, counts, Source::Welcome(lang)).is_some();
            assert!(!write(PROBE_TRIGGER, false), "pasted");
            assert!(!write(PROBE_TRIGGER, false), "typed while paused");
            assert!(!write(";khi", true));
            assert!(write("pu", true));
            assert_eq!(trial.text, format!("{PROBE_TRIGGER}{PROBE_TRIGGER}{}", probe_reply(lang)));
        }
    }

    #[test]
    fn committed_text_expands_once_and_paste_and_pause_leave_it_alone() {
        let simple = |trigger: &str, replace: &str| {
            MatchEntry::Simple(crate::yaml::model::SimpleMatch {
                trigger: trigger.into(),
                replace: replace.into(),
                vars: vec![],
                label: None,
            })
        };
        // It starts with its own trigger: that one was never typed.
        let replacement = format!(";x\n{}", "á🦜".repeat(1500));
        let mut asks = crate::yaml::model::SimpleMatch { trigger: ";q".into(), replace: String::new(), vars: vec![], label: None };
        let spec = crate::yaml::form::FormSpec { template: "[[a]]".into(), fields: vec![Default::default()], date: None };
        asks.vars = vec![spec.questions()];
        let file = MatchFile {
            entries: vec![simple(";x", &replacement), simple(";off", "no"), MatchEntry::Simple(asks)],
            off: std::iter::once(";off".to_owned()).collect(),
            ..Default::default()
        };
        let mut trial = Trial { caret: Some(0), ..Default::default() };
        let mut write = |typed, counts| {
            write_in(&mut trial, typed, counts, Source::Library(&file));
            trial.text.clone()
        };
        assert_eq!(write(";x", false), ";x", "pasted");
        assert_eq!(write(";x", false), ";x;x", "typed while paused");
        assert_eq!(write(";", true), ";x;x;");
        assert_eq!(write("x!", true), format!(";x;x{replacement}!"));
        for left_alone in [";off", ";q"] {
            assert!(write(left_alone, true).ends_with(left_alone));
        }
    }

    #[test]
    fn moving_erasing_and_shortcuts_start_the_trigger_over() {
        assert!(restarts("left", false) && restarts("backspace", false) && restarts("v", true));
        assert!(!restarts("v", false) && !restarts("space", false));
    }

    #[test]
    fn a_word_on_its_way_is_left_alone_however_long_it_sits() {
        let long = PATIENCE * 10;
        for probe in ["", " ", ";", ";khip"] {
            assert!(!went_astray(probe, false, long), "{probe}");
        }
        assert!(went_astray(PROBE_TRIGGER, false, PATIENCE), "it stands, so it was not recognised");
        assert!(went_astray("hola", false, PATIENCE));
        assert!(!went_astray("hola", false, PATIENCE / 2));
        assert!(!went_astray("¡Hola!", true, long));
    }

    #[test]
    fn a_trigger_typed_in_pieces_expands_and_leaves_the_caret_after_its_text() {
        let mut trial = Trial { caret: Some(0), ..Default::default() };
        assert_eq!(write(&mut trial, ";khi", true), None);
        assert_eq!(write(&mut trial, "pu", true), Some("Hi there!".chars().count()));
        assert_eq!(trial.text, "Hi there!");
    }

    #[test]
    fn what_was_not_typed_in_one_go_does_not_expand() {
        let mut trial = Trial::default();
        assert_eq!(write(&mut trial, PROBE_TRIGGER, false), None, "pasted, or typed while paused");
        assert_eq!(write(&mut trial, ";khi", true), None);
        // The caret went to the start and came back.
        for caret in [0, trial.text.chars().count()] {
            let edit = Edit { typed: Some(""), caret: Some(caret), entered: false, changed: false };
            assert_eq!(trial.read(edit, Source::Welcome(Lang::En)), None);
        }
        assert_eq!(write(&mut trial, "pu", true), None);
        assert_eq!(trial.text, format!("{PROBE_TRIGGER}{PROBE_TRIGGER}"));
    }
}
