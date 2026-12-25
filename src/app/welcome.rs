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
//! What the welcome demonstrates: three things somebody might type, and what each becomes.
//!
//! **Not here:** drawing or timing the demonstration, and the box to try the first expansion in
//! ([`super::trial`]).

use super::words::in_lang;
use crate::i18n::Lang;

pub struct Example {
    /// What is already on the page before the trigger is typed.
    #[expect(dead_code, reason = "for the welcome screen")]
    pub before: &'static str,
    #[expect(dead_code, reason = "for the welcome screen")]
    pub trigger: String,
    #[expect(dead_code, reason = "for the welcome screen")]
    pub result: String,
}

/// Typed with the user's own prefix, so the demonstration shows what they will really type.
#[expect(dead_code, reason = "for the welcome screen")]
pub fn examples(lang: Lang, prefix: &str) -> [Example; 3] {
    let text = |es, en, fil, hi| in_lang(lang, es, en, fil, hi);
    let trigger = |es, en, fil, hi| format!("{}{}", prefix.trim(), text(es, en, fil, hi));
    // Today, with the month spelled out, as a person writes it.
    let mut date = crate::datefmt::format("%B %d, %Y", crate::datefmt::Now::local(), lang);
    if let Some(first) = date.chars().next() {
        date = first.to_uppercase().chain(date.chars().skip(1)).collect();
    }
    [
        Example {
            before: "",
            trigger: trigger("hola", "hi", "kumusta", "namaste"),
            result: text("¡Hola! ¿Cómo estás?", "Hi! How are you?", "Kumusta! Ano'ng balita?", "नमस्ते! आप कैसे हैं?").to_owned(),
        },
        Example {
            before: text("Fecha de entrega: ", "Delivery date: ", "Petsa ng paghahatid: ", "डिलीवरी की तारीख़: "),
            trigger: trigger("fecha", "date", "petsa", "tarikh"),
            result: date,
        },
        // Two blank lines before the signature: its caption takes the second.
        Example {
            before: text(
                "Gracias por tu ayuda con el informe.\n\n\n",
                "Thanks for your help with the report.\n\n\n",
                "Salamat sa tulong mo sa ulat.\n\n\n",
                "रिपोर्ट में मदद के लिए धन्यवाद।\n\n\n",
            ),
            trigger: trigger("firma", "sig", "pirma", "sign"),
            result: text(
                "Un saludo,\nAna Torres\nEquipo de Ventas",
                "Best regards,\nAna Torres\nSales team",
                "Lubos na gumagalang,\nAna Torres\nSales team",
                "सादर,\nअना टोरेस\nबिक्री टीम",
            )
            .to_owned(),
        },
    ]
}
