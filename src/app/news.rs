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
pub const RELEASE: &str = "0.0.14";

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
            icon: glyph::SEARCH,
            title: s("Busca como te acuerdes", "Search the way you remember", "Maghanap ayon sa naaalala mo", "जैसा याद हो, वैसे खोजें"),
            line: s(
                "Las palabras que recuerdes bastan, en cualquier orden y con o sin acentos.",
                "Any words you remember will do, in any order, with or without accents.",
                "Sapat na ang mga salitang naaalala mo, sa kahit anong ayos, may tuldik man o wala.",
                "जो शब्द याद हों वही काफ़ी हैं, किसी भी क्रम में।",
            ),
            path: vec![],
        },
        Item {
            icon: glyph::FOLDER,
            title: s("Carpetas y favoritas, al buscar", "Folders and favorites, as you search", "Mga folder at paborito, habang naghahanap", "फ़ोल्डर और पसंदीदा, खोजते हुए"),
            line: s(
                "Haz clic en el campo de búsqueda y elige qué ver. La tacha lo limpia todo.",
                "Click the search field and choose what to see. The cross clears it all.",
                "I-click ang search field at piliin ang gusto mong makita. Nililinis ng ekis ang lahat.",
                "खोज फ़ील्ड पर क्लिक करें और चुनें कि क्या देखना है। क्रॉस सब कुछ साफ़ कर देता है।",
            ),
            path: vec![],
        },
        Item {
            icon: glyph::ADD,
            title: s("¿No existe? Créala ahí mismo", "Not there? Create it on the spot", "Wala pa? Gawin mo agad", "नहीं मिला? वहीं बना लें"),
            line: s(
                "Si el buscador no encuentra nada, presiona Entrar: lo que escribiste será una expansión nueva.",
                "If the search box finds nothing, press Enter: what you typed becomes a new expansion.",
                "Kapag walang nahanap ang search box, pindutin ang Enter: magiging bagong expansion ang isinulat mo.",
                "खोज बॉक्स में कुछ न मिले तो Enter दबाएँ: आपका लिखा हुआ नया विस्तार बन जाएगा।",
            ),
            path: vec![],
        },
        Item {
            icon: glyph::PAUSE,
            title: s("Pausar cambió de lugar", "Pause has moved", "Lumipat ang pag-pause", "रोकना अब नई जगह पर"),
            line: s(
                "Ahora está con las demás opciones, y sigue en la bandeja.",
                "It is now with the other options, and still in the tray.",
                "Kasama na ito ng iba pang opsyon, at nasa tray pa rin.",
                "यह अब बाकी विकल्पों के साथ है, और ट्रे में भी है।",
            ),
            path: vec![(Some(glyph::MORE), s("Más opciones", "More options", "Iba pang opsyon", "और विकल्प")), (Some(glyph::PAUSE), lang.strings().tray_pause)],
        },
        Item {
            icon: glyph::TEXT,
            title: s("Letra a tu medida", "Text at your size", "Text na sakto sa iyo", "आपके नाप का टेक्स्ट"),
            line: s(
                "Khipu sigue el tamaño de texto que elijas en Windows.",
                "Khipu follows the text size you choose in Windows.",
                "Sinusunod ng Khipu ang laki ng text na pinili mo sa Windows.",
                "Khipu वही टेक्स्ट आकार अपनाता है जो आप Windows में चुनते हैं।",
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
