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

//! What narrows a search, as it stands in a field ahead of what is typed: in the one over the list and
//! in the launcher's.
//!
//! **Not here:** what is offered and when it is taken, which each of them does its own way, and what a
//! search leaves in (`crate::app::search`).

use gpui::{App, Div, Pixels, Window, div, prelude::*, px};
use khipu_kit::metrics::TIGHT;
use khipu_kit::{Button, Icon, glyph};

use crate::app::Kind;
use crate::app::search::Narrow;
use crate::app::words::in_lang;
use crate::i18n::{Lang, fill};

/// The least that is seen of the name of a folder.
const NAME: Pixels = px(48.0);

pub fn icon(narrow: &Narrow) -> &'static str {
    match narrow {
        Narrow::Folder(_) => glyph::FOLDER,
        Narrow::Kind(Kind::Dates) => glyph::CALENDAR,
        Narrow::Kind(Kind::Questions) => glyph::RENAME,
        Narrow::Kind(Kind::Plain) => glyph::TEXT,
        Narrow::Favorites => glyph::STAR,
    }
}

/// The hint of a field with tokens in it.
pub fn hint(lang: Lang) -> &'static str {
    in_lang(lang, "Buscar aquí", "Search here", "Maghanap dito", "यहाँ खोजें")
}

/// A token with as much of its name as `most`, or only its icon.
pub fn token(narrow: &Narrow, most: Pixels, lang: Lang) -> Button {
    let id = match narrow {
        Narrow::Folder(_) => "token folder",
        Narrow::Kind(_) => "token kind",
        Narrow::Favorites => "token favorites",
    };
    let icon = if *narrow == Narrow::Favorites { glyph::STAR_FILLED } else { icon(narrow) };
    let name = narrow.name(lang);
    let let_go = in_lang(lang, "Dejar de filtrar por {name}", "Stop filtering by {name}", "Ihinto ang pag-filter sa {name}", "{name} से फ़िल्टर हटाएँ");
    Button::new(id, name.to_owned())
        .token()
        .leading(Icon::new(icon))
        .words(if most > px(0.0) { 1.0 } else { 0.0 }, most)
        .tip(fill(let_go, &[("name", name)]))
}

/// The place of a token that is this much there, with the gap after it.
pub fn place(most: Pixels, share: f32, window: &Window, cx: &App) -> Div {
    let wide = Button::token_width(most, cx);
    div().relative().flex_none().when(share < 1.0, |el| el.w(window.pixel_snap(wide * share)).overflow_x_hidden()).mr(TIGHT * share)
}

/// How wide a token is without its name, with the gap after it.
pub fn bare(cx: &App) -> Pixels {
    Button::token_width(px(0.0), cx) + TIGHT
}

/// What there is of each name, from the room there is: the folder keeps its own the longest.
pub fn share_room(room: Pixels, bare: Pixels, names: [Option<Pixels>; 3]) -> [Pixels; 3] {
    let mut names = names.map(|name| name.map(|name| (name, bare + name)));
    let whole = |names: &[Option<(Pixels, Pixels)>; 3]| names.iter().flatten().fold(px(0.0), |sum, (_, wide)| sum + *wide);
    // The star first, then the kind: their icons say it too.
    for last in [2, 1] {
        if whole(&names) > room
            && let Some(name) = &mut names[last]
        {
            *name = (px(0.0), bare);
        }
    }
    let over = (whole(&names) - room).max(px(0.0));
    if let Some((name, _)) = &mut names[0] {
        *name = (*name - over).max(NAME.min(*name));
    }
    names.map(|name| name.map_or(px(0.0), |(name, _)| name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The star gives its name up first, then the kind, and the folder only what is still missing.
    #[test]
    fn the_folder_keeps_its_name_the_longest() {
        let names = [Some(px(200.0)), Some(px(100.0)), Some(px(60.0))];
        let shared = |room: f32| share_room(px(room), px(50.0), names).map(f32::from);
        assert_eq!(shared(510.0), [200.0, 100.0, 60.0]);
        assert_eq!(shared(509.0), [200.0, 100.0, 0.0]);
        assert_eq!(shared(449.0), [200.0, 0.0, 0.0]);
        assert_eq!(shared(300.0), [150.0, 0.0, 0.0]);
        assert_eq!(shared(10.0), [48.0, 0.0, 0.0]);
        assert_eq!(share_room(px(300.0), px(50.0), [None, None, Some(px(60.0))]).map(f32::from), [0.0, 0.0, 60.0]);
    }
}
