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

//! Picking a wording: by language, by number, and the sentences more than one screen says.
//!
//! For words that belong to a single place and are easier to read where they are used; what is said
//! in many lives in `crates/i18n`. Not here: which screen says what.

use super::{AppState, Kind};
use crate::folders::PrefixError;
use crate::i18n::{Lang, fill};

pub fn text<'a>(state: &AppState, es: &'a str, en: &'a str, fil: &'a str, hi: &'a str) -> &'a str {
    in_lang(state.settings.lang, es, en, fil, hi)
}

/// The fewest letters a name is looked for by.
const LETTERS: usize = 2;

/// Whether some word of `name` begins as what is `typed`, which may go on into the next ones.
pub fn begins(name: &str, typed: &str) -> bool {
    let (name, typed) = (folded(name), folded(typed.trim()));
    let mut inside = false;
    typed.chars().count() >= LETTERS
        && name.char_indices().any(|(at, c)| {
            let first = !std::mem::replace(&mut inside, c.is_alphanumeric());
            first && name[at..].starts_with(&typed)
        })
}

/// In small letters and without accents, so that two ways of typing the same word are one.
pub fn folded(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() { plain.push(c.to_ascii_lowercase()) } else { plain.extend(fold(c)) }
    }
    plain
}

/// One letter as [`folded`] leaves it: more than one, or none if it is an accent on its own, as some
/// programs write them. Only accents of these letters go: the signs of Hindi are part of the word.
pub fn fold(c: char) -> impl Iterator<Item = char> {
    let plain = |c: char| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        'ς' => 'σ',
        c => c,
    };
    c.to_lowercase().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(plain)
}

/// [`text`] for the one window that has no [`AppState`]: the launcher, with its questions.
pub fn in_lang<'a>(lang: Lang, es: &'a str, en: &'a str, fil: &'a str, hi: &'a str) -> &'a str {
    match lang {
        Lang::Es => es,
        Lang::En => en,
        Lang::Fil => fil,
        Lang::Hi => hi,
    }
}

pub fn kind_name(lang: Lang, kind: Kind) -> &'static str {
    match kind {
        Kind::Dates => in_lang(lang, "Con fecha u hora", "With date or time", "May petsa o oras", "तारीख या समय के साथ"),
        Kind::Questions => in_lang(lang, "Con preguntas", "With questions", "May mga tanong", "सवालों के साथ"),
        Kind::Plain => in_lang(lang, "Solo texto", "Text only", "Text lang", "केवल टेक्स्ट"),
    }
}

/// Picks between two already-translated wordings by count.
///
/// [`text`] settles the language; this settles the number, which Spanish and Hindi will not let a
/// single template get away with — "1 expansiones" is not a typo the reader forgives. Both forms
/// keep their `{n}` placeholder so the caller can go on filling them the same way.
pub fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 {
        one
    } else {
        many
    }
}

/// The library was damaged, and is the one of the backup `taken` then.
pub fn restored(lang: Lang, taken: std::time::SystemTime) -> String {
    let format = in_lang(lang, "%-d de %B de %Y, %H:%M", "%B %-d, %Y, %H:%M", "%B %-d, %Y, %H:%M", "%-d %B %Y, %H:%M");
    let date = crate::datefmt::Now::of(taken).map(|now| crate::datefmt::format(format, now, lang)).unwrap_or_default();
    fill(lang.strings().library_restored, &[("date", &date)])
}

/// A sentence as something else goes on after it.
pub fn without_stop(sentence: &str) -> &str {
    sentence.trim_end_matches(['.', '।'])
}

/// The button that writes the answers, in the launcher and in the preview of the editor.
pub fn insert_label(lang: Lang) -> &'static str {
    in_lang(lang, "Insertar", "Insert", "Ilagay", "डालें")
}

/// Over the text the answers make.
pub fn preview_label(lang: Lang) -> &'static str {
    in_lang(lang, "Así quedará", "How it will read", "Ganito ang lalabas", "ऐसा दिखेगा")
}

/// «3 expansiones».
pub fn count_label(state: &AppState, n: usize) -> String {
    let words = plural(
        n,
        text(state, "{n} expansión", "{n} expansion", "{n} expansion", "{n} विस्तार"),
        text(state, "{n} expansiones", "{n} expansions", "{n} expansion", "{n} विस्तार"),
    );
    fill(words, &[("n", &n.to_string())])
}

/// Why a prefix cannot be applied, in the user's language: said where the prefix of a folder is written, and by the
/// model as a banner when a prefix typed in Ajustes collides with an existing trigger.
pub fn prefix_error(state: &AppState, error: &PrefixError) -> String {
    match error {
        PrefixError::Invalid => text(state,
            "Usa de 1 a 8 símbolos, sin letras, números ni espacios. Por ejemplo: : o //.",
            "Use 1–8 symbols without letters, numbers or spaces. For example: : or //.",
            "Gumamit ng 1–8 simbolo, walang letra, numero o espasyo. Halimbawa: : o //.",
            "1–8 चिह्न लिखें, अक्षर, अंक या रिक्त स्थान नहीं। जैसे : या //।").into(),
        PrefixError::Collision(trigger) => fill(state.t().prefix_collision, &[("list", trigger)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_by_how_any_of_its_words_begins() {
        for typed in ["cl", "CLÍNICA", "clinica s", "sur", " nor", "norte 2"] {
            assert!(begins("Clínica Sur (Norte 2)", typed), "{typed}");
        }
        for typed in ["", "c", "linica", "rte", "sur norte", "2"] {
            assert!(!begins("Clínica Sur (Norte 2)", typed), "{typed}");
        }
        assert!(begins("तारीख या समय के साथ", "सम"));
    }

    #[test]
    fn a_restored_library_says_from_when_in_every_language() {
        // Noon of 15 January 2026 in UTC: the same day almost anywhere.
        let taken = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_768_478_400);
        for (lang, month) in [(Lang::Es, "enero"), (Lang::En, "January"), (Lang::Fil, "Enero"), (Lang::Hi, "जनवरी")] {
            let said = restored(lang, taken);
            assert!(said.contains(month) && said.contains("2026"), "{said}");
            assert!(!said.contains(['{', '%']), "{said}");
        }
    }
}
