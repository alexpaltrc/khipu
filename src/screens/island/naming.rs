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

//! The name of a new folder, written in the pill that was let go on. Enter files in it what was held;
//! with nothing written, with Esc or from anywhere else, everything stays where it was.
//!
//! **Not here:** what a name can be, which `crate::folders` says.

use std::time::Duration;

use gpui::{AnyElement, App, Context, Entity, FocusHandle, Focusable, SharedString, Subscription, Window, div, prelude::*, px};
use khipu_kit::keys::Dismiss;
use khipu_kit::metrics::grown;
use khipu_kit::motion::Cascade;
use khipu_kit::{Editor, Face, FieldEvent, Icon, Ink, TextField, glyph};

use super::Island;
use super::mark::Sign;
use super::pill::{pill, taller};
use super::slot::{Content, Ground, Room};
use crate::app::words;
use crate::folders;

const START: f32 = 16.0;
const ICON: gpui::Pixels = px(16.0);
const AFTER: f32 = 10.0;
const END: f32 = 20.0;
const SHORTEST: f32 = 140.0;
/// For the caret after the last letter.
const CARET: f32 = 2.0;
const OPENS: Duration = Duration::from_millis(150);

/// What waits for a name.
pub struct Naming {
    held: Vec<String>,
    name: Entity<Editor>,
    /// Where the keyboard was.
    before: Option<FocusHandle>,
    _told: [Subscription; 2],
}

pub struct Name {
    name: Entity<Editor>,
    hint: SharedString,
    width: f32,
    shown: Cascade,
}

impl Naming {
    pub fn new(held: Vec<String>, window: &mut Window, cx: &mut Context<Island>) -> Self {
        let name = cx.new(|cx| Editor::line(window, cx));
        let told = [
            cx.subscribe_in(&name, window, |island, _, event: &FieldEvent, window, cx| match event {
                FieldEvent::Enter { .. } => island.name_folder(true, window, cx),
                _ => cx.notify(),
            }),
            cx.on_blur(&name.focus_handle(cx), window, |_, window, cx| {
                // Behind another window it waits.
                if window.is_window_active() {
                    cx.defer_in(window, |island, window, cx| island.name_folder(false, window, cx));
                }
            }),
        ];
        let before = window.focused(cx);
        name.update(cx, |name, cx| name.focus(window, cx));
        Self { held, name, before, _told: told }
    }

    pub fn content(&self, hint: &'static str) -> Name {
        let mut shown = Cascade::new(Duration::from_millis(40));
        shown.show(OPENS);
        Name { name: self.name.clone(), hint: hint.into(), width: SHORTEST, shown }
    }
}

impl Island {
    /// Files what was held in the folder that was written, if it `is_wanted` and has a name.
    pub(super) fn name_folder(&mut self, is_wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.take() else {
            return;
        };
        let typed = naming.name.read(cx).text().trim().to_owned();
        if naming.name.focus_handle(cx).is_focused(window) {
            match &naming.before {
                Some(before) => window.focus(before, cx),
                None => window.blur(cx),
            }
        }
        if is_wanted && !typed.is_empty() {
            self.khipu.change(cx, |model| {
                let folder = folders::named(&model.settings.all_folder_names(), &typed);
                model.assign_folder_to_triggers(&naming.held, Some(folder));
            });
        }
        self.follow(window, cx);
    }
}

pub fn hint(model: &crate::app::AppState) -> &'static str {
    words::in_lang(model.settings.lang, "Nombre de la carpeta", "Folder name", "Pangalan ng folder", "फ़ोल्डर का नाम")
}

/// Where the name starts, after the folder.
fn name_starts(cx: &App) -> f32 {
    START + taller(cx) / 2.0 + f32::from(grown(ICON, cx)) + AFTER
}

impl Content for Name {
    fn sign(&self) -> Sign {
        Sign::Nothing
    }

    fn room(&mut self, most: f32, window: &mut Window, cx: &mut App) -> Room {
        let written = SharedString::from(self.name.read(cx).text().to_owned());
        let start = name_starts(cx);
        let width = Face::BODY.measure(written, gpui::Pixels::MAX, window, cx).width;
        self.width = (f32::from(width) + CARET).max(SHORTEST).min(most - start - END);
        Room { width: start + self.width + END, height: pill(cx), swell: 0.0, calm: true }
    }

    fn leave(&mut self, _: bool) {
        self.shown.hide();
    }

    fn lasts(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn draw(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Island>) -> AnyElement {
        let shown = self.shown.frame(2, window, cx);
        let icon = div().absolute().left(px(START + taller(cx) / 2.0)).top_0().h_full().flex().items_center().opacity(shown[0]);
        let field = div().absolute().left(px(name_starts(cx))).right(px(END)).top(px(6.0)).opacity(shown[1]);
        div()
            .absolute()
            .inset_0()
            .child(icon.child(Icon::new(glyph::FOLDER).ink(Ink::Secondary)))
            .child(field.child(TextField::new(&self.name, self.hint.clone()).placeholder(self.hint.clone()).bare()))
            .when(!ground.leaving, |el| {
                el.key_context("Popup").on_action(cx.listener(|island, _: &Dismiss, window, cx| island.name_folder(false, window, cx)))
            })
            .into_any_element()
    }
}
