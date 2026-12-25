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

//! The island over a real list, as it is used: see `crate::screens::shots`.

use std::time::Duration;

use gpui::{Role, TestAppContext};
use image::RgbaImage;
use khipu_kit::Palette;
use khipu_kit::studio::{FRAME, SCALES, Stage, put_on, save, themes};

use super::Island;
use crate::app::{AppState, View, sample};
use crate::i18n::Lang;
use crate::screens::Khipu;
use crate::screens::main_window::MainWindow;
use crate::screens::shots::{WINDOW, open};

/// The foot of the window, where all of it happens.
const BAND: [f32; 4] = [200.0, 450.0, 500.0, 118.0];
/// Where the «+» is, and the «+» beside a pill can be anywhere to the right of it.
const PLUS: (f32, f32) = (450.0, 542.0);
/// The chips for something in no folder.
const CLIENTS: (f32, f32) = (345.0, 546.0);
const MEETINGS: (f32, f32) = (455.0, 546.0);
const NEW: (f32, f32) = (560.0, 546.0);

fn library(name: &str) -> AppState {
    let mut state = sample(name, &[";hola", ";gracias", ";firma", ";correo", ";tel", ";envio"]);
    state.settings.grid_view = false;
    for (trigger, folder) in [(";gracias", "Clientes"), (";firma", "Clientes"), (";tel", "Reuniones")] {
        state.settings.folder_by_trigger.insert(trigger.into(), folder.into());
    }
    state
}

type Step = fn(&mut AppState);

struct Desk {
    cx: TestAppContext,
    khipu: Khipu,
    stage: Stage<MainWindow>,
}

impl Desk {
    /// At rest, with the «+» in its place.
    fn new(state: AppState, scale: f32) -> Self {
        let (mut cx, khipu, stage) = open(state, WINDOW, scale, MainWindow::new);
        stage.settle(&mut cx);
        Self { cx, khipu, stage }
    }

    fn change(&mut self, change: impl FnOnce(&mut AppState)) {
        self.cx.update(|cx| self.khipu.change(cx, change));
        self.stage.draw(&mut self.cx);
    }

    fn ask<R>(&self, ask: impl FnOnce(&AppState) -> R) -> R {
        self.khipu.model.read_with(&self.cx, |model, _| ask(model))
    }

    fn settle(&mut self) -> RgbaImage {
        self.stage.settle(&mut self.cx);
        self.stage.shoot(&mut self.cx)
    }

    /// Keeps a picture of it at rest.
    fn save(&mut self, name: &str) {
        let shot = self.settle();
        save(&shot, name);
    }

    /// At rest, with nobody pointing at it or going through it with Tab.
    fn alone(&mut self) -> RgbaImage {
        self.stage.point_at(&mut self.cx, 880.0, 40.0);
        self.stage.with(&mut self.cx, |window, cx| window.blur(cx));
        self.settle()
    }

    fn film(&mut self, name: &str) {
        let film = self.stage.film(&mut self.cx, BAND, 27, 3);
        save(&film, &format!("film-{name}"));
    }

    fn play(&mut self, time: u64) {
        self.stage.play(&mut self.cx, Duration::from_millis(time));
    }

    /// Picks up the row at `place` and brings it to the foot of the window.
    fn carry(&mut self, place: u8, (x, y): (f32, f32)) {
        let row = 190.0 + 68.0 * f32::from(place);
        self.stage.press(&mut self.cx, 300.0, row);
        self.stage.drag(&mut self.cx, 320.0, row + 20.0);
        self.play(500);
        self.stage.drag(&mut self.cx, x, y);
        self.play(200);
    }

    fn let_go(&mut self, (x, y): (f32, f32)) {
        self.stage.let_go(&mut self.cx, x, y);
        self.stage.draw(&mut self.cx);
    }

    fn folder_of(&self, trigger: &str) -> Option<String> {
        self.ask(|model| model.settings.folder_of(trigger).map(str::to_owned))
    }

    /// Whether Narrator can hear a control of that name.
    fn has(&mut self, name: &str) -> bool {
        self.stage.heard(&mut self.cx, name).is_some()
    }

    /// What the island says to Narrator.
    fn says(&mut self) -> String {
        let told = self.stage.told(&mut self.cx).nodes;
        let said = told.into_iter().map(|(_, node)| node).filter(|node| matches!(node.role(), Role::Status | Role::Alert));
        said.filter_map(|node| node.label().map(str::to_owned)).collect()
    }
}

fn desk(name: &str) -> Desk {
    Desk::new(library(name), 1.0)
}

#[test]
fn a_row_let_go_on_a_folder_goes_in_it_and_can_be_taken_back() {
    let mut desk = desk("island-files");
    let quiet = desk.alone();
    desk.carry(0, CLIENTS);
    assert_eq!(desk.ask(|model| model.dragging.clone()), Some(vec![";hola".to_owned()]));
    desk.save("over-a-folder");
    // Once the bar of the list has gone too.
    desk.play(3000);
    let list = desk.stage.shoot(&mut desk.cx);
    desk.play(300);
    assert!(desk.stage.shoot(&mut desk.cx) == list, "the list does not go by behind the folders");
    desk.let_go(CLIENTS);
    let film = desk.stage.film(&mut desk.cx, [0.0, 140.0, 900.0, 428.0], 18, 3);
    save(&film, "film-files");
    assert_eq!(desk.folder_of(";hola").as_deref(), Some("Clientes"));
    assert_eq!(desk.ask(|model| model.dragging.clone()), None);
    assert!(desk.says().contains("Clientes"), "it says where it went");

    let (undo, undone) = desk.ask(|model| (model.t().undo, model.t().undone));
    desk.stage.tab_to(&mut desk.cx, undo);
    desk.stage.keys(&mut desk.cx, "enter");
    desk.film("undoes");
    assert_eq!(desk.folder_of(";hola"), None);
    assert_eq!(desk.says(), undone);
    assert_eq!(desk.stage.focused_name(&mut desk.cx), desk.ask(|model| model.t().new_expansion), "the keyboard goes to the «+»");
    desk.play(800);
    desk.film("closes");
    desk.play(500);
    assert_eq!(desk.says(), "");
    assert!(desk.alone() == quiet, "and all is as it was");
}

#[test]
fn time_waits_for_the_pointer_and_for_the_keyboard() {
    let mut desk = desk("island-waits");
    // Its time is that of the clock, not the one the captures play.
    let runs = |desk: &Desk| {
        let left = |desk: &Desk| desk.ask(|model| model.note(false).and_then(|note| note.left));
        let before = left(desk);
        std::thread::sleep(Duration::from_millis(30));
        left(desk) != before
    };
    desk.change(|model| {
        model.assign_folder_to_triggers(&[";hola".into()], Some("Clientes".into()));
    });
    desk.settle();
    assert!(runs(&desk));
    desk.alone();
    desk.stage.point_at(&mut desk.cx, 400.0, 546.0);
    assert!(!runs(&desk), "with the pointer on it");
    desk.save("held");
    desk.stage.point_at(&mut desk.cx, 400.0, 300.0);
    assert!(runs(&desk), "and goes on when the pointer leaves");

    let undo = desk.ask(|model| model.t().undo);
    desk.stage.tab_to(&mut desk.cx, undo);
    desk.stage.draw(&mut desk.cx);
    assert!(!runs(&desk), "with the keyboard on its button");
    desk.save("held-keyed");
    desk.stage.with(&mut desk.cx, |window, cx| window.blur(cx));
    desk.stage.draw(&mut desk.cx);
    assert!(runs(&desk));
}

#[test]
fn a_row_let_go_on_nothing_stays() {
    let mut desk = desk("island-nothing");
    let quiet = desk.alone();
    // Over the list where no row takes it, on the folder it is in already, and between two folders.
    for (row, at) in [(0, (300.0, 135.0)), (1, (290.0, 546.0)), (0, (402.0, 526.0))] {
        desk.carry(row, at);
        desk.let_go(at);
        assert_eq!(desk.ask(|model| model.dragging.clone()), None);
        assert!(desk.alone() == quiet, "let go at {at:?}");
    }
    assert_eq!((desk.folder_of(";hola"), desk.folder_of(";gracias").as_deref()), (None, Some("Clientes")));
}

#[test]
fn a_new_folder_is_named_where_it_was_let_go() {
    let mut desk = desk("island-new");
    let hint = "Nombre de la carpeta";
    let name = |desk: &mut Desk| {
        desk.carry(0, NEW);
        desk.let_go(NEW);
        desk.settle();
        assert_eq!(desk.stage.focused_name(&mut desk.cx), hint, "it can be written at once");
        assert_eq!(desk.folder_of(";hola"), None, "nothing is done yet");
    };
    // Nothing written, or thought better of.
    name(&mut desk);
    desk.stage.keys(&mut desk.cx, "enter");
    desk.settle();
    assert!(!desk.has(hint));
    name(&mut desk);
    desk.stage.write(&mut desk.cx, "Viajes");
    desk.stage.keys(&mut desk.cx, "escape");
    desk.settle();
    assert!(!desk.has(hint));
    name(&mut desk);
    desk.stage.write(&mut desk.cx, "Viajes");
    desk.stage.click(&mut desk.cx, 450.0, 60.0);
    assert!(!desk.has(hint));
    assert_eq!(desk.folder_of(";hola"), None);

    desk.carry(0, NEW);
    desk.let_go(NEW);
    desk.film("names");
    desk.save("naming");
    desk.stage.write(&mut desk.cx, "Presupuestos del año que viene");
    desk.save("naming-long");
    desk.stage.keys(&mut desk.cx, "enter");
    desk.film("named");
    assert_eq!(desk.folder_of(";hola").as_deref(), Some("Presupuestos del año que viene"));

    // One that is there already, however it is written.
    let mut desk = self::desk("island-known");
    name(&mut desk);
    desk.stage.write(&mut desk.cx, " clientes ");
    desk.stage.keys(&mut desk.cx, "enter");
    assert_eq!(desk.folder_of(";hola").as_deref(), Some("Clientes"));
}

#[test]
fn more_folders_than_fit_are_asked_for() {
    let mut state = library("island-more");
    for i in 0..14 {
        state.settings.folder_by_trigger.insert(format!(";x{i}"), format!("Proyecto {i}"));
    }
    state.settings.folder_by_trigger.insert(";y".into(), "Condiciones generales del servicio".into());
    state.recent_folders = vec!["Reuniones".into()];
    let mut desk = Desk::new(state, 1.0);
    desk.carry(1, (450.0, 546.0));
    desk.film("many");
    desk.save("many");
    let more = (560.0, 546.0);
    desk.stage.drag(&mut desk.cx, more.0, more.1);
    desk.save("many-over");
    desk.let_go(more);
    assert_eq!(desk.ask(|model| (model.moving.clone(), model.dragging.clone())), (Some(vec![";gracias".to_owned()]), None));
}

#[test]
fn everything_ticked_is_done_from_the_pill() {
    let mut desk = desk("island-picks");
    desk.change(|model| model.start_picking());
    desk.film("picks");
    desk.save("picking-none");
    let press = |desk: &mut Desk, name: &str| {
        desk.stage.tab_to(&mut desk.cx, name);
        desk.stage.keys(&mut desk.cx, "enter");
    };
    assert!(desk.stage.heard(&mut desk.cx, "Mover a carpeta").is_some_and(|node| node.is_disabled()), "with nothing ticked");
    press(&mut desk, "Seleccionar todas");
    desk.save("picking-all");
    assert_eq!(desk.ask(|model| model.selected.len()), 6);
    assert!(desk.has("6 expansiones seleccionadas"));
    press(&mut desk, "Quitar selección");
    assert_eq!(desk.ask(|model| (model.selected.len(), model.picking)), (0, true));

    desk.change(|model| model.toggle_selected(";hola"));
    press(&mut desk, "Apagar");
    assert!(desk.ask(|model| model.match_file.is_off(";hola")));
    desk.save("message-over-picking");
    press(&mut desk, "Encender");
    assert!(!desk.ask(|model| model.match_file.is_off(";hola")));
    press(&mut desk, "Mover a carpeta");
    assert_eq!(desk.ask(|model| model.moving.clone()), Some(vec![";hola".to_owned()]));
    desk.change(AppState::cancel_moving);
    desk.settle();
    let delete = desk.ask(|model| model.t().delete_selected);
    press(&mut desk, delete);
    assert_eq!(desk.ask(|model| (model.match_file.entries.len(), model.picking)), (5, true));
    desk.settle();

    // What is said above stays there, and what is said next is said at the foot.
    press(&mut desk, "Terminar selección");
    desk.film("picked");
    desk.save("message-above");
    assert!(!desk.ask(|model| model.picking));
    desk.change(|model| model.undo(true));
    desk.film("falls");
    desk.settle();
    assert_eq!((desk.says().as_str(), desk.ask(|model| model.match_file.entries.len())), ("", 6), "it was all taken back");
}

/// A message that is being said goes up when its place is wanted, and one half way anywhere turns
/// round: it all ends the same.
#[test]
fn whatever_is_stopped_half_way_arrives() {
    let mut desk = desk("island-half-way");
    let quiet = desk.alone();
    desk.change(|model| model.set_info_banner("Se copió la carpeta."));
    desk.film("says");
    desk.change(AppState::start_picking);
    desk.film("goes-up");
    desk.change(|model| {
        model.stop_picking();
        model.close_note(false);
    });
    assert!(desk.alone() == quiet);

    let steps: [Step; 7] = [
        |model| model.set_info_banner("Se guardó."),
        |model| model.start_picking(),
        |model| model.set_error_banner("No se pudo guardar el archivo."),
        |model| model.grab(";hola"),
        |model| model.let_go(),
        |model| model.stop_picking(),
        |model| model.close_note(false),
    ];
    for pause in [0, 16, 40, 70, 110, 160, 260] {
        for (i, step) in steps.into_iter().enumerate() {
            desk.change(step);
            if pause == 70 {
                let strip = desk.stage.shoot(&mut desk.cx);
                save(&strip, &format!("half-{i}"));
            }
            desk.play(pause);
        }
        assert!(desk.alone() == quiet, "with {pause} ms between one and the next");
    }
    // Nothing moves, and nothing asks to.
    assert!(desk.stage.settle(&mut desk.cx) <= FRAME);
}

#[test]
fn an_error_waits_to_be_closed_and_long_words_take_more_lines() {
    let mut desk = desk("island-error");
    let quiet = desk.alone();
    desk.change(|model| {
        model.set_error_banner("No se pudo guardar el archivo porque otro programa lo tiene abierto. Ciérralo y vuelve a intentarlo: mientras tanto, lo que has escrito sigue aquí y no se pierde nada.")
    });
    desk.film("error");
    desk.save("error");
    let close = desk.ask(|model| model.t().banner_close_tip);
    assert_eq!(desk.stage.heard(&mut desk.cx, "").map(|_| ()), None);
    desk.stage.tab_to(&mut desk.cx, "Nueva expansión");
    let mut names = Vec::new();
    for _ in 0..12 {
        names.push(desk.stage.focused_name(&mut desk.cx));
        desk.stage.keys(&mut desk.cx, "tab");
    }
    assert!(names.iter().any(|name| name == close), "the cross is reached: {names:?}");
    desk.change(|model| model.close_note(false));
    assert!(desk.alone() == quiet);
}

#[test]
fn the_plus_begins_an_expansion_with_the_pointer_and_the_keyboard() {
    let mut desk = desk("island-plus");
    let is_editing = |desk: &Desk| desk.ask(|model| matches!(model.view, View::Edit(_)));
    desk.stage.point_at(&mut desk.cx, PLUS.0, PLUS.1);
    desk.save("plus-over");
    desk.stage.press(&mut desk.cx, PLUS.0, PLUS.1);
    desk.film("plus-pressed");
    desk.stage.let_go(&mut desk.cx, PLUS.0, PLUS.1);
    desk.settle();
    assert!(is_editing(&desk));
    // Away from the list there is no «+», but what can be taken back is said here.
    let plus = desk.stage.heard(&mut desk.cx, "Nueva expansión").filter(|node| node.role() == Role::Button);
    assert!(plus.is_none());

    desk.change(|model| model.view = View::List);
    desk.film("enters");
    let name = desk.ask(|model| model.t().new_expansion);
    desk.stage.tab_to(&mut desk.cx, name);
    desk.save("plus-keyed");
    desk.stage.keys(&mut desk.cx, "enter");
    desk.settle();
    assert!(is_editing(&desk));

    // Beside a message too.
    desk.change(|model| {
        model.view = View::List;
        model.set_info_banner("Se guardó.");
    });
    desk.film("comes-back");
    desk.stage.tab_to(&mut desk.cx, name);
    desk.save("bud-keyed");
    desk.stage.keys(&mut desk.cx, "space");
    desk.settle();
    assert!(is_editing(&desk));
}

#[test]
fn without_animations_everything_is_in_its_place_at_once() {
    let mut desk = desk("island-still");
    let quiet = desk.alone();
    desk.cx.update(|cx| cx.set_reduce_motion(true));
    let steps: [(&str, Step); 5] = [
        ("says", |model| model.set_info_banner("Se guardó.")),
        ("picks", AppState::start_picking),
        ("holds", |model| model.grab(";hola")),
        ("lets go", |model| {
            model.let_go();
            model.stop_picking();
        }),
        ("ends", |model| model.close_note(false)),
    ];
    for (name, step) in steps {
        desk.change(step);
        desk.play(48);
        let shot = desk.stage.shoot(&mut desk.cx);
        assert!(shot == desk.settle(), "{name}");
    }
    assert!(desk.alone() == quiet);
}

#[test]
fn in_every_theme_scale_and_language() {
    for scale in SCALES {
        let mut desk = Desk::new(library("island-looks"), scale);
        for (theme, palette) in themes() {
            if scale != 1.5 && theme != "light" {
                continue;
            }
            desk.cx.update(|cx| put_on(palette, cx));
            let name = |what: &str| format!("{what}-{theme}-{scale}");
            desk.save(&name("plus"));
            desk.change(|model| model.delete(0));
            desk.save(&name("message"));
            desk.change(|model| {
                model.undo(true);
                model.start_picking();
                model.toggle_selected(";firma");
                model.set_error_banner("No se pudo guardar el archivo.");
            });
            desk.save(&name("picking"));
            desk.carry(2, CLIENTS);
            desk.stage.drag(&mut desk.cx, MEETINGS.0, MEETINGS.1);
            desk.save(&name("dropping"));
            desk.let_go((300.0, 135.0));
            desk.change(|model| {
                model.close_note(false);
                model.stop_picking();
            });
        }
    }
    for lang in [Lang::En, Lang::Fil, Lang::Hi] {
        let mut state = library("island-langs");
        state.settings.lang = lang;
        let mut desk = Desk::new(state, 1.5);
        desk.cx.update(|cx| put_on(Palette::khipu(), cx));
        desk.change(|model| model.delete(3));
        desk.save(&format!("message-{lang:?}"));
        desk.change(|model| model.grab(";firma"));
        desk.save(&format!("dropping-{lang:?}"));
        desk.change(AppState::let_go);
    }
}

/// Inside Ajustes: only its own message, over the foot of what it is in.
#[test]
fn a_dialog_says_its_own() {
    let (mut cx, khipu, stage) = open(library("island-dialog"), (400.0, 200.0), 1.5, Island::in_settings);
    stage.settle(&mut cx);
    let empty = stage.shoot(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.set_info_banner("De la ventana.")));
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == empty, "that is the window's");
    cx.update(|cx| {
        khipu.change(cx, |model| {
            model.open_settings();
            model.set_info_banner("Se guardaron los ajustes de los programas en los que no se expande.");
        })
    });
    save(&stage.film(&mut cx, [0.0, 0.0, 400.0, 200.0], 18, 3), "film-dialog");
    assert!(stage.shoot(&mut cx) != empty);
    cx.update(|cx| khipu.change(cx, |model| model.close_note(true)));
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == empty);
}

/// Taking something back closes what is open: over a form it is not offered, and what is being written
/// is not lost to any other way of asking for it.
#[test]
fn nothing_is_taken_back_over_a_form() {
    let mut desk = desk("island-form");
    desk.change(|model| {
        model.assign_folder_to_triggers(&[";hola".into()], Some("Clientes".into()));
    });
    desk.settle();
    let undo = desk.ask(|model| model.t().undo);
    assert!(desk.has(undo));
    desk.change(|model| model.start_from_trigger(None, ";nueva"));
    desk.settle();
    assert!(!desk.has(undo));
    desk.change(|model| model.undo(false));
    assert!(desk.ask(|model| matches!(model.view, View::Edit(_)) && model.can_undo()), "it is still there to be taken back later");
}
