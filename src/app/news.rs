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

use crate::app::AppState;
use crate::app::words::text;
use crate::i18n::fill;
use khipu_kit::glyph;

/// The release the card is for. Changing it is what shows the card again, to everyone.
pub const RELEASE: &str = "0.0.15";

/// One new thing: its icon, what it is called, where to start, and, when the place is a few clicks
/// deep, the way there, with the very icons the person will be looking for.
pub struct Item {
    pub icon: &'static str,
    pub title: &'static str,
    pub line: String,
    pub path: Vec<(Option<&'static str>, &'static str)>,
}

pub fn items(model: &AppState) -> Vec<Item> {
    let s = |es, en, fil, hi| text(model, es, en, fil, hi);
    // The one that opens it here, which may not be the usual one.
    let keys = model.search_shortcut.label(model.settings.lang);
    vec![
        Item {
            icon: glyph::SEARCH,
            title: s("Barra rápida", "Quick bar", "Quick bar", "क्विक बार"),
            line: fill(
                s(
                    "Presiona {keys} en cualquier programa. Las palabras que recuerdes bastan, en cualquier orden.",
                    "Press {keys} in any program. Any words you remember will do, in any order.",
                    "Pindutin ang {keys} sa kahit anong program. Sapat na ang mga salitang naaalala mo, sa kahit anong ayos.",
                    "किसी भी प्रोग्राम में {keys} दबाएँ। जो शब्द याद हों वही काफ़ी हैं, किसी भी क्रम में।",
                ),
                &[("keys", &keys)],
            ),
            path: vec![],
        },
        Item {
            icon: glyph::ADD,
            title: s("¿No existe? Créala ahí mismo", "Not there? Create it on the spot", "Wala pa? Gawin mo agad", "नहीं मिला? वहीं बना लें"),
            line: s(
                "Si la barra rápida no encuentra nada, presiona Entrar: lo que escribiste será una expansión nueva.",
                "If the quick bar finds nothing, press Enter: what you typed becomes a new expansion.",
                "Kapag walang nahanap ang quick bar, pindutin ang Enter: magiging bagong expansion ang isinulat mo.",
                "क्विक बार में कुछ न मिले तो Enter दबाएँ: आपका लिखा हुआ नया विस्तार बन जाएगा।",
            ).into(),
            path: vec![],
        },
        Item {
            icon: glyph::FOLDER,
            title: s("Tus carpetas, en el buscador", "Your folders, in the search box", "Mga folder mo, nasa search box", "आपके फ़ोल्डर, खोज बॉक्स में"),
            line: s(
                "Haz clic en el buscador de la lista y elige una. Pasa el puntero por ella para cambiarle el nombre, apagarla o eliminarla.",
                "Click the list's search box and choose one. Point at it to rename it, turn it off or delete it.",
                "I-click ang search box ng listahan at pumili ng isa. Itapat dito ang pointer para palitan ang pangalan nito, patayin o tanggalin ito.",
                "सूची के खोज बॉक्स पर क्लिक करें और एक चुनें। नाम बदलने, बंद करने या हटाने के लिए उस पर पॉइंटर ले जाएँ।",
            ).into(),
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
            ).into(),
            path: vec![(Some(glyph::MORE), s("Más opciones", "More options", "Iba pang opsyon", "और विकल्प")), (Some(glyph::PAUSE), model.t().tray_pause)],
        },
        Item {
            icon: glyph::TEXT,
            title: s("Letra a tu medida", "Text at your size", "Text na sakto sa iyo", "आपके नाप का टेक्स्ट"),
            line: s(
                "Khipu sigue el tamaño de texto que elijas en Windows.",
                "Khipu follows the text size you choose in Windows.",
                "Sinusunod ng Khipu ang laki ng text na pinili mo sa Windows.",
                "Khipu वही टेक्स्ट आकार अपनाता है जो आप Windows में चुनते हैं।",
            ).into(),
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
