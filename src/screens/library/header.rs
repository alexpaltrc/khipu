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

//! The bars at the top: whether Khipu is working and what can be done with the list, and under them
//! the search, the folder and the star.

use gpui::{AnyElement, Context, MouseButton, Pixels, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, TIGHT, control_height, grown, page_margin};
use khipu_kit::motion::{ARRIVE, LEAVE};
use khipu_kit::{Badge, Button, Face, Flyout, Icon, Ink, Item, Label, Place, TextField, Tipped, glyph};

use super::Library;
use super::plan::Look;
use crate::app::{Status, View, truncate, words};
use crate::screens::keys;

pub const MENU: Pixels = px(240.0);
const SEARCH: (f32, f32) = (180.0, 340.0);
/// How much of the name of a folder is shown, on its button and in the menu.
const NAME: usize = 28;
const NAME_IN_MENU: usize = 32;
/// The button of the folder without its name, the star, and what is between them.
const ROUND_NAME: Pixels = px(100.0);
/// The dot of the status, and what is between it and its word.
const DOT: Pixels = px(16.0);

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
        let status = grown(DOT, cx) + Face::BODY.width(model.status().word(model.settings.lang), window, cx);
        let buttons = (control_height(cx) + TIGHT) * 3.0;
        let fits = status + Face::TITLE.width(title, window, cx) + buttons + GAP * 2.0 <= page_width(window);
        let side = || div().flex_1().flex().items_center().gap(TIGHT);
        div()
            .flex_none()
            .min_h(control_height(cx))
            .flex()
            .items_center()
            .child(side().child(self.status(cx)))
            .when(fits, |el| el.child(Label::title(title).spoken("title")))
            .child(side().justify_end().child(self.look_button(cx)).child(self.pause_button(cx)).child(self.more_button(cx)))
    }

    fn status(&self, cx: &Context<Self>) -> AnyElement {
        let model = self.khipu.model.read(cx);
        let status = model.status();
        let dot = match status {
            Status::Active => Badge::dot(Ink::Success),
            Status::Paused => Badge::dot(Ink::Caution).hollow(),
            Status::Failed => Badge::dot(Ink::Danger),
        };
        let word = Label::new(status.word(model.settings.lang)).ink(Ink::Secondary).spoken("status");
        let row = div().flex().items_center().gap(GAP).child(dot).child(word);
        if status != Status::Failed {
            return row.into_any_element();
        }
        let why = words::text(
            model,
            "Las expansiones al escribir se detuvieron. Cierra Khipu desde la bandeja y vuelve a abrirlo.",
            "Expansions stopped working as you type. Quit Khipu from the system tray and open it again.",
            "Huminto ang mga expansion habang nagta-type. Isara ang Khipu mula sa system tray at buksan itong muli.",
            "टाइप करते समय विस्तार काम नहीं कर रहे हैं। सिस्टम ट्रे से Khipu बंद करके दोबारा खोलें।",
        );
        Tipped::new("why", why).child(row).into_any_element()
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

    fn pause_button(&self, cx: &mut Context<Self>) -> Button {
        let model = self.khipu.model.read(cx);
        let (icon, name) = if model.paused { (glyph::PLAY, model.t().tray_resume) } else { (glyph::PAUSE, model.t().tray_pause) };
        Button::icon("pause", icon, name).on_click(cx.listener(|library, _, _, cx| library.khipu.change(cx, |model| model.toggle_pause())))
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
        let khipu = [self.khipu.clone(), self.khipu.clone(), self.khipu.clone()];
        Flyout::new(Button::icon("more", glyph::MORE, more)).place(Place::below().end().width(MENU)).menu(move |menu, _, _| {
            let [tips, whats_new, settings] = khipu;
            menu.item(Item::new(t.undo).icon(glyph::UNDO).action(keys::Undo).disabled(!can_undo))
                .item(Item::new(t.redo).icon(glyph::REDO).action(keys::Redo).disabled(!can_redo))
                .separator()
                .item(Item::new(pick).icon(glyph::MULTI_SELECT).on_pick(toggle))
                .separator()
                .item(Item::new(t.tips_button_tip).icon(glyph::HELP).on_pick(move |_, _, cx| tips.change(cx, |model| model.view = View::Tips)))
                .item(Item::new(news).icon(glyph::NEWS).on_pick(move |_, _, cx| whats_new.change(cx, |model| model.whats_new_open = true)))
                .item(Item::new(t.settings_button).icon(glyph::SETTINGS).on_pick(move |_, _, cx| settings.change(cx, |model| model.open_settings())))
        })
    }

    /// Empties the search and leaves the keyboard in it, ready for another.
    pub(super) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| model.search_for(""));
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    pub(super) fn clear_name(&self, cx: &Context<Self>) -> &'static str {
        words::text(self.khipu.model.read(cx), "Borrar búsqueda", "Clear search", "I-clear ang paghahanap", "खोज साफ़ करें")
    }

    /// The cross at the end of the field, there while something is written in it.
    fn cross(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let written = !self.search.read(cx).text().is_empty();
        self.crossed.to(f32::from(written), if written { ARRIVE } else { LEAVE });
        let share = self.crossed.frame(window, cx).clamp(0.0, 1.0);
        let cross = Button::icon("clear", glyph::CLOSE, self.clear_name(cx))
            .disabled(!written)
            .on_click(cx.listener(|library, _, window, cx| library.clear_search(window, cx)));
        // Its press is not one on the letters.
        (share > 0.0).then(|| div().flex_none().opacity(share).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(cross))
    }

    pub(super) fn search_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cross = self.cross(window, cx);
        let empty = self.search.read(cx).text().is_empty();
        let model = self.khipu.model.read(cx);
        let hint = words::text(model, "Buscar", "Search", "Maghanap", "खोजें");
        let tip = khipu_kit::keys::shortcut(&keys::Find, cx).map_or(model.t().search_label.to_owned(), |keys| format!("{} ({keys})", model.t().search_label));
        let glass = Icon::new(glyph::SEARCH).size(px(14.0)).ink(Ink::Secondary);
        let field = TextField::new(&self.search, model.t().search_label).placeholder(hint).leading(glass);
        let field = match cross {
            Some(cross) => field.trailing(cross),
            None => field,
        };
        // As wide as it would be for the longest name it could show, so that the search stays where it
        // is whatever the folder.
        let names = self.shown.list.folder_names.iter().map(|name| truncate(name, NAME)).chain([None, Some("")].map(|folder| self.folder_name(folder, cx)));
        let under = grown(ROUND_NAME, cx);
        let room = self.room_for_name(window, cx);
        let widest = names.map(move |name| div().h_0().max_w(under + room).overflow_hidden().pl(under).child(Label::new(name).silent()));
        let most = grown(px(SEARCH.1), cx);
        div().flex_none().flex().justify_center().gap(GAP).child(
            Tipped::new("find", tip).only(move || empty).flex_1().min_w(px(SEARCH.0)).max_w(most).child(field),
        ).child(
            div().flex_none().flex().flex_col().child(div().flex().gap(TIGHT).child(self.folder_button(window, cx)).child(self.star_button(cx))).children(widest),
        )
    }

    /// How wide the name of the folder may be for the search to keep its least.
    fn room_for_name(&self, window: &Window, cx: &Context<Self>) -> Pixels {
        (page_width(window) - px(SEARCH.0) - GAP - grown(ROUND_NAME, cx)).max(px(0.0))
    }

    /// As its button says it: every folder, the expansions in none, or one.
    fn folder_name(&self, folder: Option<&str>, cx: &Context<Self>) -> String {
        let model = self.khipu.model.read(cx);
        match folder {
            None => words::text(model, "Todas las carpetas", "All folders", "Lahat ng folder", "सभी फ़ोल्डर").to_owned(),
            Some("") => model.t().no_folder.to_owned(),
            Some(name) => truncate(name, NAME),
        }
    }

    fn folder_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Flyout {
        let shown = &self.shown;
        let model = self.khipu.model.read(cx);
        let options = words::text(model, "Opciones de carpeta", "Folder options", "Mga opsyon ng folder", "फ़ोल्डर विकल्प");
        let new_folder = model.t().new_folder;
        let count = |name: &str| shown.list.grouped.iter().find(|(folder, _)| folder == name).map_or(0, |(_, rows)| rows.len());
        // While something is being looked for, how many were found in each.
        let mut folders = vec![(None, self.folder_name(None, cx), shown.list.all.len())];
        folders.extend(shown.list.folder_names.iter().map(|name| (Some(name.clone()), truncate(name, NAME_IN_MENU), count(name))));
        if !shown.list.ungrouped.is_empty() || shown.folder.as_deref() == Some("") {
            folders.push((Some(String::new()), self.folder_name(Some(""), cx), shown.list.ungrouped.len()));
        }
        let chosen = shown.folder.clone();
        let is_real = chosen.as_ref().is_some_and(|folder| !folder.is_empty());
        let khipu = self.khipu.clone();
        let create = cx.listener(|library, _: &(), window, cx| library.ask_name(super::dialogs::Naming::Folder, window, cx));
        let room = (window.viewport_size().height - px(300.0)).clamp(px(96.0), px(320.0));
        let (name, most) = (self.folder_name(chosen.as_deref(), cx), self.room_for_name(window, cx));
        let tight = Face::BODY.width(&name, window, cx) > most;
        let button = Button::new("folder", name).subtle().when(tight, |button| button.words(1.0, most));
        let button = button.leading(Icon::new(glyph::FOLDER)).trailing(Icon::new(glyph::CHEVRON_DOWN).size(px(12.0)));
        Flyout::new(button).place(Place::below().width(MENU)).menu(move |menu, _, _| {
            let folders = folders.into_iter().map(|(folder, name, count)| {
                let khipu = khipu.clone();
                let item = Item::new(name).checked(folder == chosen).detail(count.to_string());
                item.on_pick(move |_, _, cx| khipu.change(cx, |model| model.show_folder(folder.clone())))
            });
            menu.items(folders)
                .scrolling(room)
                .separator()
                .item(Item::new(new_folder).icon(glyph::ADD).on_pick(create))
                .item(Item::new(options).icon(glyph::RENAME).action(keys::Rename).disabled(!is_real))
        })
    }

    fn star_button(&self, cx: &mut Context<Self>) -> Button {
        let model = self.khipu.model.read(cx);
        let on = model.favorites_only;
        let name = if on {
            words::text(model, "Mostrar todas", "Show all", "Ipakita lahat", "सभी दिखाएँ")
        } else {
            words::text(model, "Mostrar solo favoritos", "Show favorites only", "Mga paborito lang", "केवल पसंदीदा दिखाएँ")
        };
        let icon = if on { glyph::STAR_FILLED } else { glyph::STAR };
        Button::icon("favorites", icon, name)
            .toggled(on)
            .on_click(cx.listener(move |library, _, _, cx| library.khipu.change(cx, |model| model.show_favorites(!on))))
    }
}
