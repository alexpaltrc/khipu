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
//! What «Novedades» says: the few things worth trying after an update, and which release they are of.
//!
//! Not the changelog: a handful at most, each a line on where to start. **Not here:** drawing the
//! card, and whether this install is owed it ([`super::AppState`]).

use crate::app::words::in_lang;
use crate::i18n::Lang;
use khipu_kit::glyph;

/// The release the card is for. Changing it is what shows the card again, to everyone.
pub const RELEASE: &str = "0.0.13";

/// One new thing: its icon, what it is called, where to start, and, when the place is a few clicks
/// deep, the way there, with the very icons the person will be looking for.
pub struct Item {
    pub icon: &'static str,
    pub title: &'static str,
    pub line: &'static str,
    pub path: Vec<(Option<&'static str>, &'static str)>,
}

pub fn items(lang: Lang) -> Vec<Item> {
    let s = |es, en, fil, hi| in_lang(lang, es, en, fil, hi);
    vec![
        Item {
            icon: glyph::VIEW,
            title: s("Más pulido que nunca", "More polished than ever", "Mas pulido kaysa dati", "पहले से ज़्यादा निखरा"),
            line: s(
                "Khipu es nuevo por dentro: textos más nítidos, animaciones más fluidas y cada cosa en su sitio.",
                "Khipu is new on the inside: sharper text, smoother animations, and everything in its place.",
                "Bago ang loob ng Khipu: mas malinaw na text, mas swabeng animation, at nasa tamang puwesto ang lahat.",
                "Khipu अंदर से नया है: ज़्यादा साफ़ टेक्स्ट, ज़्यादा सहज एनिमेशन, और हर चीज़ अपनी जगह पर।",
            ),
            path: vec![],
        },
        Item {
            icon: glyph::SPARKLE,
            title: s("Solo Khipu", "Only Khipu", "Khipu lang", "सिर्फ़ Khipu"),
            line: s(
                "Khipu ya no depende de programas de otros: todo lo hace por sí mismo.",
                "Khipu no longer relies on anyone else's software: it does everything itself.",
                "Hindi na umaasa ang Khipu sa software ng iba: ito na ang gumagawa ng lahat.",
                "Khipu अब किसी दूसरे के सॉफ़्टवेयर पर निर्भर नहीं: सब कुछ खुद करता है।",
            ),
            path: vec![],
        },
        Item {
            icon: glyph::UNDO,
            title: s("Ctrl+Z, de una vez", "Ctrl+Z, in one go", "Ctrl+Z, isang beses lang", "Ctrl+Z, एक बार में"),
            line: s(
                "Ctrl+Z deshace una expansión en un solo paso, y lo que tenías copiado sigue ahí.",
                "Ctrl+Z undoes an expansion in one step, and what you had copied is still there.",
                "Isang Ctrl+Z lang para bawiin ang expansion, at nandoon pa rin ang kinopya mo.",
                "Ctrl+Z एक ही बार में विस्तार हटा देता है, और आपका कॉपी किया हुआ वहीं रहता है।",
            ),
            path: vec![],
        },
        Item {
            icon: glyph::LOCK,
            title: s("Nunca en contraseñas", "Never in passwords", "Hindi kailanman sa password", "पासवर्ड में कभी नहीं"),
            line: s(
                "No se activan al escribir una contraseña, ni en los programas que elijas.",
                "Expansions stay off in password fields and in the programs you choose.",
                "Hindi gumagana ang mga expansion sa password at sa mga program na pinili mo.",
                "पासवर्ड में और आपके चुने प्रोग्रामों में विस्तार नहीं चलते।",
            ),
            path: vec![(Some(glyph::SETTINGS), lang.strings().settings_title)],
        },
        Item {
            icon: glyph::REFRESH,
            title: s("Actualiza sin notarlo", "Updates you don't notice", "Tahimik na update", "बिना पता चले अपडेट"),
            line: s(
                "Tras una actualización, Khipu vuelve solo a la bandeja.",
                "After an update, Khipu comes back to the tray by itself.",
                "Pagkatapos ng update, kusang bumabalik ang Khipu sa tray.",
                "अपडेट के बाद Khipu अपने आप ट्रे में लौट आता है।",
            ),
            path: vec![],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release goes out with its own card. The commit that drops `-dev` from the version fails
    /// here until [`RELEASE`] and the [`items`] are this release's: a card left on the last one
    /// tells everyone who updates that nobody looked.
    #[test]
    fn a_release_carries_its_own_card() {
        let version = env!("CARGO_PKG_VERSION");
        if !version.contains('-') {
            assert_eq!(RELEASE, version, "renew «Novedades» for {version} before releasing it");
        }
    }
}
