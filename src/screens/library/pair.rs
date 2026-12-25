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

//! Letting an expansion go on another puts the two in a folder: the row it fell on turns into the box
//! where the folder is named. Its words go before the box comes, so they are never read through each
//! other. A name that a folder already has means that folder.

use gpui::{AnyElement, Context, Entity, Focusable, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{CARD_X, WIDE};
use khipu_kit::motion::{ARRIVE, LEAVE, Spring, span};
use khipu_kit::{Editor, FieldEvent, Icon, Ink, Label, TextField, glyph};

use super::face::{self, Dress};
use super::{Entry, Library};
use crate::app::words;
use crate::folders;

pub struct Pairing {
    target: String,
    /// What fell on it.
    carried: Vec<String>,
    name: Entity<Editor>,
    /// 0 while it is a row, 1 when it is a box.
    open: Spring,
    _told: [Subscription; 2],
}

impl Pairing {
    pub fn is_on(&self, trigger: &str) -> bool {
        self.target == trigger
    }
}

impl Library {
    pub(super) fn start_pairing(&mut self, target: String, carried: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| Editor::line(window, cx));
        name.update(cx, |name, cx| name.focus(window, cx));
        let told = [
            cx.subscribe_in(&name, window, |library, _, event: &FieldEvent, window, cx| {
                if matches!(event, FieldEvent::Enter { .. }) {
                    library.pair(window, cx);
                }
            }),
            // A click anywhere else.
            cx.on_focus_out(&name.focus_handle(cx), window, |_, _, window, cx| cx.defer_in(window, Self::stop_pairing)),
        ];
        let mut open = Spring::phase(0.0);
        open.to(1.0, ARRIVE);
        self.pairing = Some(Pairing { target, carried, name, open, _told: told });
        cx.notify();
    }

    /// Both go to the folder of that name. Without one, nothing does.
    fn pair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pairing) = &self.pairing else {
            return;
        };
        let typed = pairing.name.read(cx).text().trim().to_owned();
        let mut triggers = pairing.carried.clone();
        triggers.push(pairing.target.clone());
        self.stop_pairing(window, cx);
        if !typed.is_empty() {
            let folder = folders::named(&self.shown.list.folder_names, &typed);
            self.khipu.change(cx, |model| model.assign_folder_to_triggers(&triggers, Some(folder)));
        }
    }

    /// It is a row again.
    pub(super) fn stop_pairing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pairing) = self.pairing.as_mut().filter(|pairing| pairing.open.target() == 1.0) {
            pairing.open.to(0.0, LEAVE);
            if pairing.name.focus_handle(cx).is_focused(window) {
                window.focus(&self.root, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn pairing_row(&mut self, row: &Entry, dress: &Dress, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let whole = div().absolute().inset_0();
        let Some(pairing) = &mut self.pairing else {
            return whole.into_any_element();
        };
        let open = pairing.open.frame(window, cx).clamp(0.0, 1.0);
        if open == 0.0 && pairing.open.at_rest() {
            self.pairing = None;
            window.request_animation_frame();
            return whole.child(face::face(row, dress, cx)).into_any_element();
        }
        let model = self.khipu.model.read(cx);
        let hint = words::text(model, "Nombre de la carpeta", "Folder name", "Pangalan ng folder", "फ़ोल्डर का नाम");
        let count = words::count_label(model, pairing.carried.len() + 1);
        let field = TextField::new(&pairing.name, hint).placeholder(hint).quiet();
        let naming = div()
            .absolute()
            .inset_0()
            .px(CARD_X)
            .flex()
            .items_center()
            .gap(WIDE)
            .opacity(span(open, 0.5, 1.0))
            .child(Icon::new(glyph::FOLDER).size(px(16.0)).ink(Ink::Accent))
            .child(div().flex_1().min_w_0().child(field))
            .child(Label::new(count).ink(Ink::Secondary));
        let words = 1.0 - span(open, 0.0, 0.5);
        whole
            .child(face::surface(open, cx))
            .children((words > 0.0).then(|| div().absolute().inset_0().opacity(words).child(face::face(row, dress, cx))))
            // There from the start, or it could not have the keyboard.
            .child(naming)
            .into_any_element()
    }
}
