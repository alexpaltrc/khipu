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

//! What a text says about itself: a word to type it with, and the question a piece of it answers.
//! Pure text in, a suggestion out; nothing here draws.

use crate::i18n::Lang;
use crate::ui::studio;

/// A word to type a pasted text with: its first telling word, plain and short. Greetings and the
/// small words every sentence has say nothing about which text it is, so they are passed over;
/// accents come off because a trigger is typed fast. If the word is already some trigger, a
/// number goes after it. Empty when nothing in the text will do, and the person writes one.
pub fn suggest_word(text: &str, prefix: &str, taken: &[String]) -> String {
    const PLAIN: &[&str] = &[
        "hola", "buenos", "buenas", "para", "pero", "como", "este", "esta", "estos", "estas", "esto",
        "favor", "gracias", "saludos", "estimado", "estimada", "querido", "querida", "sobre", "desde",
        "hello", "dear", "thanks", "thank", "that", "this", "these", "those", "with", "from", "your",
        "have", "will", "would", "please", "regards", "there", "here", "what", "when", "where",
    ];
    let plain = |c: char| match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    };
    let Some(word) = text
        .split(|c: char| !c.is_alphanumeric())
        .map(|w| w.chars().flat_map(char::to_lowercase).map(plain).collect::<String>())
        .find(|w| w.len() >= 4 && w.chars().all(|c| c.is_ascii_lowercase()) && !PLAIN.contains(&w.as_str()))
    else {
        return String::new();
    };
    let word: String = word.chars().take(10).collect();
    let free = |w: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(&format!("{prefix}{w}")));
    if free(&word) {
        return word;
    }
    (2..).map(|n| format!("{word}{n}")).find(|w| free(w)).unwrap_or(word)
}

/// The question a selection most likely answers, when it plainly says: a weekday asks «¿Qué
/// día?», an hour «¿A qué hora?», an address «¿Qué correo?». Every option of a list has to agree.
/// `None` when it does not plainly say, and the selection names the question itself, as before.
pub(super) fn guessed_question(picked: &[&str], lang: Lang) -> Option<&'static str> {
    let kinds: Vec<Option<Guess>> = picked.iter().map(|p| guess_of(p)).collect();
    let first = kinds.first().copied().flatten()?;
    if !kinds.iter().all(|k| *k == Some(first)) {
        return None;
    }
    let ask = |es, en, fil, hi| studio::in_lang(lang, es, en, fil, hi);
    Some(match first {
        Guess::Day => ask("¿Qué día?", "Which day?", "Anong araw?", "कौन-सा दिन?"),
        Guess::Month => ask("¿Qué mes?", "Which month?", "Anong buwan?", "कौन-सा महीना?"),
        Guess::Date => ask("¿Qué fecha?", "Which date?", "Anong petsa?", "कौन-सी तारीख़?"),
        Guess::Time => ask("¿A qué hora?", "What time?", "Anong oras?", "किस समय?"),
        Guess::Email => ask("¿Qué correo?", "Which email?", "Anong email?", "कौन-सा ईमेल?"),
        Guess::Link => ask("¿Qué enlace?", "Which link?", "Anong link?", "कौन-सा लिंक?"),
        Guess::Phone => ask("¿Qué teléfono?", "Which phone number?", "Anong numero ng telepono?", "कौन-सा फ़ोन नंबर?"),
        Guess::Money => ask("¿Cuánto?", "How much?", "Magkano?", "कितना?"),
        Guess::Count => ask("¿Cuántos?", "How many?", "Ilan?", "कितने?"),
        Guess::Greeting => ask("¿Qué saludo?", "Which greeting?", "Anong pagbati?", "कौन-सा अभिवादन?"),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Guess {
    Day,
    Month,
    Date,
    Time,
    Email,
    Link,
    Phone,
    Money,
    Count,
    Greeting,
}

/// What kind of thing one piece of text is, in any of the four languages, if it is plainly one.
fn guess_of(text: &str) -> Option<Guess> {
    const DAYS: &[&str] = &[
        "lunes", "martes", "miércoles", "miercoles", "jueves", "viernes", "sábado", "sabado", "domingo",
        "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
        "miyerkules", "huwebes", "biyernes", "linggo",
        "सोमवार", "मंगलवार", "बुधवार", "गुरुवार", "शुक्रवार", "शनिवार", "रविवार",
        "hoy", "mañana", "manana", "today", "tomorrow", "ngayon", "bukas", "आज", "कल",
    ];
    const MONTHS: &[&str] = &[
        "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre",
        "setiembre", "octubre", "noviembre", "diciembre", "january", "february", "march", "april",
        "may", "june", "july", "august", "september", "october", "november", "december",
        "pebrero", "marso", "hunyo", "hulyo", "setyembre", "oktubre", "nobyembre", "disyembre", "जनवरी", "फ़रवरी", "फरवरी", "मार्च", "अप्रैल", "मई", "जून", "जुलाई",
        "अगस्त", "सितंबर", "अक्टूबर", "नवंबर", "दिसंबर",
    ];
    const GREETINGS: &[&str] = &[
        "buenos días", "buenos dias", "buenas tardes", "buenas noches", "hola", "good morning",
        "good afternoon", "good evening", "hello", "hi", "magandang umaga", "magandang hapon",
        "magandang gabi", "नमस्ते", "सुप्रभात", "शुभ संध्या",
    ];
    let t = text.trim().trim_end_matches(['.', ',', '!', '¡', ';', ':']).trim_start_matches('¡').trim();
    let lower = t.to_lowercase();
    if lower.is_empty() || lower.contains('\n') {
        return None;
    }
    if DAYS.contains(&lower.as_str()) {
        return Some(Guess::Day);
    }
    if MONTHS.contains(&lower.as_str()) {
        return Some(Guess::Month);
    }
    if GREETINGS.contains(&lower.as_str()) {
        return Some(Guess::Greeting);
    }
    if lower.contains(char::is_whitespace) {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("www.") {
        return Some(Guess::Link);
    }
    if let Some((user, host)) = lower.split_once('@') {
        return (!user.is_empty() && host.contains('.') && !host.starts_with('.')).then_some(Guess::Email);
    }
    let digits = lower.chars().filter(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let only = |allowed: &str| lower.chars().all(|c| c.is_ascii_digit() || allowed.contains(c));
    let parts = |sep: char| lower.split(sep).count();
    if only(":") && parts(':') == 2 || only(":apm.") && lower.contains(':') && (lower.ends_with("am") || lower.ends_with("pm")) {
        return Some(Guess::Time);
    }
    if (only("/") && parts('/') == 3) || (only("-") && parts('-') == 3 && digits <= 8) {
        return Some(Guess::Date);
    }
    if lower.starts_with(['$', '€', '£', '₱', '₹']) && only("$€£₱₹.,") {
        return Some(Guess::Money);
    }
    if only("+-().") && digits >= 7 {
        return Some(Guess::Phone);
    }
    if only("") && digits <= 4 {
        return Some(Guess::Count);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pasted text is typed with its first telling word: the greeting is skipped, the accent
    /// comes off, and a word some trigger already uses gets a number.
    #[test]
    fn a_pasted_text_suggests_its_first_telling_word() {
        let none: Vec<String> = Vec::new();
        assert_eq!(suggest_word("Hola Ana, tu pedido ya salió", ":", &none), "pedido");
        assert_eq!(suggest_word("Dirección: Av. Reforma 222", ":", &none), "direccion");
        assert_eq!(suggest_word("Thank you for your patience", ":", &none), "patience");
        assert_eq!(suggest_word("Atentamente, el equipo", ":", &none), "atentament");
        assert_eq!(suggest_word("123 456", ":", &none), "");
        let taken = vec![":pedido".to_owned(), ":PEDIDO2".to_owned()];
        assert_eq!(suggest_word("Tu pedido", ":", &taken), "pedido3");
    }

    #[test]
    fn a_selection_that_plainly_answers_a_question_is_named_after_it() {
        let es = |p: &[&str]| guessed_question(p, Lang::Es);
        assert_eq!(es(&["lunes"]), Some("¿Qué día?"));
        assert_eq!(es(&["Friday."]), Some("¿Qué día?"));
        assert_eq!(es(&["lunes", "martes", "viernes"]), Some("¿Qué día?"));
        assert_eq!(es(&["Marzo"]), Some("¿Qué mes?"));
        assert_eq!(es(&["10:30"]), Some("¿A qué hora?"));
        assert_eq!(es(&["14/11/2026"]), Some("¿Qué fecha?"));
        assert_eq!(es(&["ana@correo.com"]), Some("¿Qué correo?"));
        assert_eq!(es(&["https://khipu.app"]), Some("¿Qué enlace?"));
        assert_eq!(es(&["+52-55-1234-5678"]), Some("¿Qué teléfono?"));
        assert_eq!(es(&["$250.00"]), Some("¿Cuánto?"));
        assert_eq!(es(&["3"]), Some("¿Cuántos?"));
        assert_eq!(es(&["Buenos días", "Buenas tardes"]), Some("¿Qué saludo?"));
        assert_eq!(guessed_question(&["lunes"], Lang::En), Some("Which day?"));
        // Not plainly anything: the selection keeps naming itself.
        assert_eq!(es(&["Juan"]), None);
        assert_eq!(es(&["la reunión del lunes"]), None);
        assert_eq!(es(&["lunes", "Juan"]), None);
        assert_eq!(es(&["12345"]), None);
    }
}
