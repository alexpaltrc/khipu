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

//! The bar at the top: what can be done with the list, and a warning if Khipu stopped.

use gpui::{Context, Pixels, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, TIGHT, control_height, grown, page_margin};
use khipu_kit::{Badge, Button, Face, Flyout, Ink, Item, Label, Place, Tipped, glyph};

use super::Library;
use super::plan::Look;
use crate::app::{AppState, View, words};
use crate::screens::keys;

pub const MENU: Pixels = px(240.0);

/// The dot of the status, and what is between it and its word.
const DOT: Pixels = px(16.0);

fn not_responding(model: &AppState) -> &'static str {
    words::text(model, "Sin respuesta", "Not responding", "Hindi tumutugon", "जवाब नहीं")
}

/// The page between its margins.
fn page_width(window: &Window) -> Pixels {
    let whole = window.viewport_size().width;
    whole - page_margin(whole) * 2.0
}

impl Library {
    pub(super) fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let model = self.khipu.model.read(cx);
        let title = words::text(model, "Expansiones", "Expansions", "Mga expansion", "विस्तार");
        // With large letters in a small window, what can be pressed stays and the title goes.
        let stopped = model.watch.failed.then(|| grown(DOT, cx) + Face::BODY.width(not_responding(model), window, cx));
        // The title is centred, so the wider side counts twice.
        let sides = stopped.unwrap_or_default().max((control_height(cx) + TIGHT) * 2.0);
        let fits = Face::TITLE.width(title, window, cx) + (sides + GAP) * 2.0 <= page_width(window);
        let side = || div().flex_1().flex().items_center().gap(TIGHT);
        div()
            .flex_none()
            .min_h(control_height(cx))
            .flex()
            .items_center()
            .child(side().when(stopped.is_some(), |el| el.child(self.stopped(cx))))
            .when(fits, |el| el.child(Label::title(title).spoken("title")))
            .child(side().justify_end().child(self.look_button(cx)).child(self.more_button(cx)))
    }

    /// Said only when expansions stopped working; being paused is something the user chose.
    fn stopped(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let model = self.khipu.model.read(cx);
        let word = Label::new(not_responding(model)).ink(Ink::Secondary).spoken("status");
        let row = div().flex().items_center().gap(GAP).child(Badge::dot(Ink::Danger)).child(word);
        let why = words::text(
            model,
            "Las expansiones al escribir se detuvieron. Cierra Khipu desde la bandeja y vuelve a abrirlo.",
            "Expansions stopped working as you type. Quit Khipu from the system tray and open it again.",
            "Huminto ang mga expansion habang nagta-type. Isara ang Khipu mula sa system tray at buksan itong muli.",
            "टाइप करते समय विस्तार काम नहीं कर रहे हैं। सिस्टम ट्रे से Khipu बंद करके दोबारा खोलें।",
        );
        Tipped::new("why", why).child(row)
    }

    fn look_button(&self, cx: &mut Context<Self>) -> Button {
        let model = self.khipu.model.read(cx);
        let (t, look) = (model.t(), Look::of(&model.settings));
        let name = |look| match look {
            Look::Comfortable => t.view_comfortable,
            Look::Compact => t.view_compact,
            Look::Grid => t.view_grid,
        };
        let icon = match look {
            Look::Comfortable => glyph::VIEW_COMFORTABLE,
            Look::Compact => glyph::VIEW_COMPACT,
            Look::Grid => glyph::VIEW_GRID,
        };
        let next = look.next();
        Button::icon("look", icon, format!("{} · {} → {}", t.view_label, name(look), name(next))).on_click(cx.listener(move |library, _, _, cx| {
            library.khipu.change(cx, |model| model.set_list_view(next == Look::Compact, next == Look::Grid));
        }))
    }

    fn more_button(&self, cx: &mut Context<Self>) -> Flyout {
        let model = self.khipu.model.read(cx);
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi).to_owned();
        let (t, picking) = (model.t(), model.picking);
        let (can_undo, can_redo) = (model.can_undo(), model.can_redo());
        let news = text("Novedades", "What's new", "Mga bago", "नया क्या है");
        let pick = if picking {
            text("Terminar selección", "Stop selecting", "Tapusin ang pagpili", "चयन समाप्त करें")
        } else {
            text("Seleccionar varias", "Select several", "Pumili ng ilan", "कई चुनें")
        };
        let more = text("Más opciones", "More options", "Iba pang opsyon", "और विकल्प");
        let toggle = cx.listener(move |library: &mut Self, _: &(), _, cx| {
            library.set_current(None, cx);
            library.khipu.change(cx, |model| if picking { model.stop_picking() } else { model.start_picking() });
        });
        let (pause, pause_icon) = if model.paused { (t.tray_resume, glyph::PLAY) } else { (t.tray_pause, glyph::PAUSE) };
        let khipu = [self.khipu.clone(), self.khipu.clone(), self.khipu.clone(), self.khipu.clone()];
        Flyout::new(Button::icon("more", glyph::MORE, more)).place(Place::below().end().width(MENU)).menu(move |menu, _, _| {
            let [paused, tips, whats_new, settings] = khipu;
            menu.item(Item::new(t.undo).icon(glyph::UNDO).action(keys::Undo).disabled(!can_undo))
                .item(Item::new(t.redo).icon(glyph::REDO).action(keys::Redo).disabled(!can_redo))
                .separator()
                .item(Item::new(pick).icon(glyph::MULTI_SELECT).on_pick(toggle))
                .item(Item::new(pause).icon(pause_icon).on_pick(move |_, _, cx| paused.change(cx, |model| model.toggle_pause())))
                .separator()
                .item(Item::new(t.tips_button_tip).icon(glyph::HELP).on_pick(move |_, _, cx| tips.change(cx, |model| model.view = View::Tips)))
                .item(Item::new(news).icon(glyph::NEWS).on_pick(move |_, _, cx| whats_new.change(cx, |model| model.whats_new_open = true)))
                .item(Item::new(t.settings_button).icon(glyph::SETTINGS).on_pick(move |_, _, cx| settings.change(cx, |model| model.open_settings())))
        })
    }
}
