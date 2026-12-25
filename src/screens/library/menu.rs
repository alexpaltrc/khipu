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

//! What a right click on a row offers, and the same from the keyboard.

use gpui::{Bounds, Context, Pixels, Point, Window, prelude::*};
use khipu_kit::{Icon, Ink, Item, Place, glyph};

use super::Library;
use super::dialogs::Naming;
use super::header::MENU;
use crate::app::words;
use crate::screens::keys;

impl Library {
    /// Right click. While several are being chosen, what can be done is at the foot.
    pub(super) fn ask_row(&mut self, trigger: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_busy() && !self.khipu.model.read(cx).picking {
            self.menu_of = Some(trigger.to_owned());
            self.menu.open_at(at, window, cx);
            // Or the list would take the keyboard from it.
            window.prevent_default();
        }
    }

    /// The menu key, under the row it is on.
    pub(super) fn open_menu(&mut self, _: &keys::Menu, window: &mut Window, cx: &mut Context<Self>) {
        let on = if self.list.is_focused(window) { self.lead(cx) } else { self.current(cx).and_then(|trigger| self.shown.place_of(&trigger)) };
        let area = self.area.get();
        if let Some(place) = on.filter(|_| !self.is_busy() && !self.khipu.model.read(cx).picking) {
            let row = self.plan.place(place);
            self.menu_of = Some(self.shown.entry(place).trigger.clone());
            self.menu.beside(Bounds::new(row.origin + area.origin, row.size).intersect(&area.view), cx);
            self.menu.open(window, cx);
        }
    }

    pub(super) fn row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let trigger = self.menu_of.clone()?;
        let place = self.shown.place_of(&trigger)?;
        let row = self.shown.entry(place);
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let text = |es: &'static str, en: &'static str, fil: &'static str, hi: &'static str| words::in_lang(model.settings.lang, es, en, fil, hi);
        let favorite = text("Favorita", "Favorite", "Paborito", "पसंदीदा");
        let (star, star_tip) = if row.favorite {
            (Icon::new(glyph::STAR_FILLED).ink(Ink::Accent), text("Quitar de favoritos", "Remove from favorites", "Alisin sa mga paborito", "पसंदीदा से हटाएँ"))
        } else {
            (Icon::new(glyph::STAR), text("Añadir a favoritos", "Add to favorites", "Idagdag sa mga paborito", "पसंदीदा में जोड़ें"))
        };
        let (go, go_tip) = (text("Mover", "Move", "Ilipat", "ले जाएँ"), text("Mover a carpeta", "Move to folder", "Ilipat sa folder", "फ़ोल्डर में ले जाएँ"));
        let change = text("Cambiar activador", "Change trigger", "Palitan ang trigger", "ट्रिगर बदलें");
        let power = if row.off { text("Encender", "Turn on", "Buksan", "चालू करें") } else { text("Apagar", "Turn off", "Patayin", "बंद करें") };
        let name = row.name.clone().unwrap_or_else(|| trigger.clone());

        let on_star = cx.listener({
            let (trigger, on) = (trigger.clone(), !row.favorite);
            move |library, _: &(), _, cx| library.khipu.change(cx, |model| model.set_favorite(&trigger, on))
        });
        let on_move = cx.listener({
            let trigger = trigger.clone();
            move |library, _: &(), _, cx| library.khipu.change(cx, |model| model.start_moving(vec![trigger.clone()]))
        });
        let on_change = cx.listener({
            let trigger = trigger.clone();
            move |library, _: &(), window, cx| library.ask_name(Naming::Trigger(trigger.clone()), window, cx)
        });
        let on_power = cx.listener({
            let (trigger, off) = (trigger.clone(), !row.off);
            move |library, _: &(), _, cx| library.khipu.change(cx, |model| model.set_off(std::slice::from_ref(&trigger), off))
        });
        let on_delete = cx.listener(move |library, _: &(), _, cx| library.delete_one(&trigger, cx));
        let shortcut = khipu_kit::keys::shortcut(&keys::Delete, cx).unwrap_or_default();
        self.menu.menu(Place::below().width(MENU), window, cx, move |menu, _, _| {
            menu.named(name)
                .pair(Item::new(favorite).drawn(star).tip(star_tip).on_pick(on_star), Item::new(go).icon(glyph::MOVE_TO_FOLDER).tip(go_tip).on_pick(on_move))
                .separator()
                .item(Item::new(change).icon(glyph::TAG).on_pick(on_change))
                .item(Item::new(power).icon(glyph::POWER).on_pick(on_power))
                .separator()
                .item(Item::new(t.delete).icon(glyph::DELETE).danger().detail(shortcut).on_pick(on_delete))
        })
    }
}
