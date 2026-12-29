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

//! What can be done with everything that is ticked: how many there are, beside the box that the «+»
//! folds into, and a button for each thing. It reads the model while it is there, and leaves with the
//! number it had.
//!
//! **Not here:** ticking a row, and the keys that do the same ([`crate::screens::library`]).

use std::time::Duration;

use gpui::{AnyElement, App, Context, Role, Window, div, prelude::*, px};
use khipu_kit::metrics::control_height;
use khipu_kit::motion::Cascade;
use khipu_kit::{Button, Count, Face, Theme, glyph};

use super::Island;
use super::mark::Sign;
use super::pill::{pill, taller};
use super::slot::{Content, Ground, Room};
use crate::app::{AppState, words};
use crate::screens::{Khipu, keys};

const NUMBER: f32 = 40.0;
/// From the number to the first rule, and on each side of a rule.
const AFTER: f32 = 12.0;
const SIDE: f32 = 6.0;
const BUTTONS: f32 = 4.0;
const OPENS: Duration = Duration::from_millis(150);
const STEP: Duration = Duration::from_millis(35);
/// The number, the rules and the buttons.
const PARTS: usize = 8;

#[derive(Clone, Copy, Default)]
struct Ticked {
    count: usize,
    /// Everything that can be seen is.
    all: bool,
    all_off: bool,
    /// Nothing can be seen that could be.
    none_shown: bool,
}

pub struct Selection {
    khipu: Khipu,
    ticked: Ticked,
    parts: Cascade,
}

impl Selection {
    pub fn new(khipu: &Khipu) -> Self {
        let mut parts = Cascade::new(STEP);
        parts.show(OPENS);
        Self { khipu: khipu.clone(), ticked: Ticked::default(), parts }
    }

    fn look(&mut self, cx: &mut App) {
        let list = self.khipu.list(cx);
        let model = self.khipu.model.read(cx);
        let shown = list.triggers(&list.shown(model.folder.as_deref(), model.kind, model.favorites_only));
        self.ticked = Ticked {
            count: model.selected.len(),
            all: !shown.is_empty() && shown.iter().all(|trigger| model.selected.contains(trigger)),
            all_off: model.selected.iter().all(|trigger| model.match_file.is_off(trigger)),
            none_shown: shown.is_empty(),
        };
    }
}

impl Content for Selection {
    fn sign(&self) -> Sign {
        Sign::Box(self.ticked.count > 0)
    }

    fn room(&mut self, _: f32, window: &mut Window, cx: &mut App) -> Room {
        if self.parts.is_shown() {
            self.look(cx);
        }
        let number = Face::STRONG.measure(self.ticked.count.to_string(), gpui::Pixels::MAX, window, cx).width;
        // From the first rule to the right end.
        let button = f32::from(control_height(cx));
        let actions = 1.0 + SIDE + button * BUTTONS + SIDE + 1.0 + SIDE + button + SIDE;
        Room { width: NUMBER + taller(cx) / 2.0 + f32::from(number) + AFTER + actions, height: pill(cx), swell: 0.0, calm: false }
    }

    fn leave(&mut self, _: bool) {
        self.parts.hide();
    }

    fn lasts(&self) -> Duration {
        Duration::from_millis(100)
    }

    fn draw(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Island>) -> AnyElement {
        let p = Theme::of(cx).palette;
        let Ticked { count, all, all_off, none_shown } = self.ticked;
        let parts = self.parts.frame(PARTS, window, cx);
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let said = words::plural(
            count,
            text("{n} expansión seleccionada", "{n} expansion selected", "{n} expansion ang napili", "{n} विस्तार चयनित"),
            text("{n} expansiones seleccionadas", "{n} expansions selected", "{n} expansion ang napili", "{n} विस्तार चयनित"),
        )
        .replace("{n}", &count.to_string());

        let act = |act: fn(&Khipu, &mut App)| {
            let khipu = self.khipu.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| act(&khipu, cx)
        };
        let (every, glyph) = if all {
            (text("Quitar selección", "Clear selection", "Alisin ang pinili", "चयन हटाएँ"), glyph::CLEAR_SELECTION)
        } else {
            (text("Seleccionar todas", "Select all", "Piliin lahat", "सभी चुनें"), glyph::SELECT_ALL)
        };
        let power = if all_off { text("Encender", "Turn on", "Buksan", "चालू करें") } else { text("Apagar", "Turn off", "Patayin", "बंद करें") };
        let id = |name: &'static str| (name, ground.id);
        let buttons = [
            Button::icon(id("every"), glyph, every).action(keys::SelectAll).disabled(none_shown).on_click(act(tick_every)),
            Button::icon(id("move"), glyph::MOVE_TO_FOLDER, text("Mover a carpeta", "Move to folder", "Ilipat sa folder", "फ़ोल्डर में ले जाएँ"))
                .disabled(count == 0)
                .on_click(act(|khipu, cx| khipu.change(cx, |model| model.start_moving(ticked(model))))),
            Button::icon(id("power"), glyph::POWER, power).disabled(count == 0).on_click(act(|khipu, cx| {
                khipu.change(cx, |model| {
                    let ticked = ticked(model);
                    let off = ticked.iter().all(|trigger| model.match_file.is_off(trigger));
                    model.set_off(&ticked, !off);
                })
            })),
            Button::icon(id("delete"), glyph::DELETE, t.delete_selected)
                .erases()
                .action(keys::Delete)
                .disabled(count == 0)
                .on_click(act(|khipu, cx| khipu.change(cx, AppState::delete_selected))),
        ];
        let stop = Button::icon(id("stop"), glyph::CLOSE, text("Terminar selección", "Stop selecting", "Tapusin ang pagpili", "चयन समाप्त करें"))
            .action(keys::Back)
            .on_click(act(|khipu, cx| khipu.change(cx, AppState::stop_picking)));

        let line = f32::from(Face::STRONG.line_height(cx));
        let number = div()
            .id("number")
            .role(Role::Label)
            .aria_label(said)
            .absolute()
            .left(px(NUMBER + taller(cx) / 2.0))
            .top(px((pill(cx) - line) / 2.0))
            .opacity(parts[0] * if ground.leaving { ground.open } else { 1.0 })
            .child(Count::new(id("count"), count).face(Face::STRONG));
        let part = |i: usize, el: AnyElement| div().opacity(parts[i] * ground.open).child(el);
        let rule = |i: usize| part(i, div().w(px(1.0)).h(px(18.0)).bg(p.text.opacity(if p.contrast { 1.0 } else { 0.2 })).into_any_element());
        let actions = div().absolute().right_0().top(px(SIDE)).pr(px(SIDE)).flex().items_center();
        let actions = actions
            .child(rule(1).mr(px(SIDE)))
            .children(buttons.into_iter().enumerate().map(|(i, button)| part(2 + i, button.round().into_any_element())))
            .child(rule(6).mx(px(SIDE)))
            .child(part(7, stop.round().into_any_element()));
        div().absolute().inset_0().child(number).child(actions).into_any_element()
    }
}

fn ticked(model: &AppState) -> Vec<String> {
    model.selected.iter().cloned().collect()
}

/// Ticks all that can be seen, or lets go of everything if it is already.
fn tick_every(khipu: &Khipu, cx: &mut App) {
    let list = khipu.list(cx);
    khipu.change(cx, |model| {
        let shown = list.shown(model.folder.as_deref(), model.kind, model.favorites_only);
        if list.triggers(&shown).iter().all(|trigger| model.selected.contains(trigger)) {
            model.clear_selection();
        } else {
            model.select_all(&list, &shown);
        }
    });
}
