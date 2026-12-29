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

//! What keeps an expansion from being saved, and the pair of triggers worth a warning.
//!
//! [`shadowing_pair`] warns about one relation only — one trigger being a prefix of another — and
//! deliberately does not warn about the pair the prefix box itself produces. Read its own comment
//! before adding a case to it; the matcher (`crates/typing`) makes most pairs that look dangerous safe.

use super::EditState;
use crate::app::{AppState, words};
use crate::i18n::{Strings, fill};
use crate::yaml::form::FieldKind;
use crate::yaml::model::MatchEntry;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::date_blocks::Block;
    use crate::yaml::model::SimpleMatch;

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
