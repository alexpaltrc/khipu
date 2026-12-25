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

//! One person's whole way through Khipu, in the real window: from the welcome to a first expansion,
//! which is found, starred, filed, deleted and taken back, to Ajustes, and out of the window and in
//! again. What each screen does alone is in its own tests; here it is what goes from one to the next.

use std::time::Duration;

use gpui::{MouseButton, TestAppContext, accesskit::Node};
use khipu_kit::studio::{Stage, save};

use super::main_window::MainWindow;
use super::shots::open;
use super::Khipu;
use crate::app::{AppState, View, sample};

const SIZE: (f32, f32) = (900.0, 640.0);
const TEXT: &str = "Nos vemos el lunes a las diez";

struct Walk {
    cx: TestAppContext,
    khipu: Khipu,
    stage: Stage<MainWindow>,
    shots: usize,
}

impl Walk {
    fn ask<R>(&self, ask: impl FnOnce(&AppState) -> R) -> R {
        self.khipu.model.read_with(&self.cx, |model, _| ask(model))
    }

    /// Lets everything arrive, and keeps a picture of it.
    fn rest(&mut self) {
        self.stage.settle(&mut self.cx);
        self.shots += 1;
        save(&self.stage.shoot(&mut self.cx), &format!("journey-{:02}", self.shots));
    }

    fn keys(&mut self, keys: &str) {
        self.stage.keys(&mut self.cx, keys);
        self.rest();
    }

    fn write(&mut self, text: &str) {
        self.stage.write(&mut self.cx, text);
        self.rest();
    }

    /// What Narrator calls something that begins so.
    fn find(&mut self, name: &str) -> Option<Node> {
        let told = self.stage.told(&mut self.cx).nodes;
        told.into_iter().map(|(_, node)| node).find(|node| node.bounds().is_some() && node.label().is_some_and(|label| label.starts_with(name)))
    }

    fn middle_of(&mut self, name: &str) -> (f32, f32) {
        let scale = self.stage.with(&mut self.cx, |window, _| f64::from(window.scale_factor()));
        let Some(at) = self.find(name).and_then(|node| node.bounds()) else { panic!("nothing is called «{name}»") };
        (((at.x0 + at.x1) / 2.0 / scale) as f32, ((at.y0 + at.y1) / 2.0 / scale) as f32)
    }

    fn press(&mut self, name: &str) {
        let (x, y) = self.middle_of(name);
        self.stage.click(&mut self.cx, x, y);
        self.rest();
    }

    /// Asks for the menu of a row, and picks from it.
    fn pick(&mut self, row: &str, item: &str) {
        let at = self.middle_of(row);
        self.stage.press_with(&mut self.cx, MouseButton::Right, at, 1, Default::default());
        self.stage.let_go_of(&mut self.cx, MouseButton::Right, at.0, at.1);
        self.rest();
        self.press(item);
    }

    /// The triggers there are, in their order.
    fn triggers(&self) -> Vec<String> {
        self.ask(|model| model.match_file.entries.iter().map(|entry| entry.trigger_label()).collect())
    }
}

#[test]
fn from_the_welcome_to_the_window_opened_again() {
    let mut state = sample("journey", &[";gracias", ";firma"]);
    state.settings.onboarding_done = false;
    state.settings.folder_by_trigger.insert(";firma".into(), "Clientes".into());
    state.view = View::Onboarding;
    let (cx, khipu, stage) = open(state, SIZE, 1.5, MainWindow::new);
    let mut walk = Walk { cx, khipu, stage, shots: 0 };

    // Two of its steps move for as long as they are looked at, and never settle.
    for name in ["Siguiente", "Siguiente", "Siguiente", "Empezar"] {
        walk.stage.play(&mut walk.cx, Duration::from_millis(900));
        walk.stage.tab_to(&mut walk.cx, name);
        walk.stage.keys(&mut walk.cx, "enter");
    }
    walk.rest();
    assert!(walk.ask(|model| model.settings.onboarding_done && matches!(model.view, View::List)));

    // A first expansion, that asks for the day.
    walk.keys("ctrl-n");
    walk.write("cita");
    walk.keys("enter");
    walk.write(TEXT);
    let day = TEXT.find("lunes").unwrap_or_default();
    walk.keys(&["left"; 11].join(" "));
    walk.keys("ctrl-shift-left");
    walk.press("Preguntar esto");
    walk.write("día");
    walk.press("Guardar");
    let made = walk.ask(|model| model.match_file.entries.iter().find(|entry| entry.trigger_label().ends_with("cita")).cloned());
    let made = made.unwrap_or_else(|| panic!("nothing was saved"));
    let trigger = made.trigger_label();
    let (from, to) = (&TEXT[..day], &TEXT[day + "lunes".len()..]);
    let asks = match &made {
        crate::yaml::model::MatchEntry::Simple(one) => one.as_form(),
        _ => None,
    };
    assert_eq!(asks.map(|form| (form.template, form.fields[0].default.clone())), Some((format!("{from}[[día]]{to}"), "lunes".to_owned())));

    // Found by a word of its text, and starred.
    walk.keys("ctrl-l");
    walk.write("diez");
    assert!(walk.find(&trigger).is_some() && walk.find(";gracias").is_none());
    walk.pick(&trigger, "Añadir a favoritos");
    assert!(walk.ask(|model| model.settings.is_favorite(&trigger)));
    walk.keys("ctrl-l ctrl-a backspace");
    assert!(walk.find(";gracias").is_some());

    // Into a folder: carried from its row to the island, both the real ones.
    let (x, y) = walk.middle_of(&trigger);
    walk.stage.press(&mut walk.cx, x, y);
    walk.stage.drag(&mut walk.cx, x + 20.0, y + 20.0);
    walk.stage.play(&mut walk.cx, Duration::from_millis(500));
    // The folders are only there while something is held, for the pointer alone.
    let folder = (394.0, 581.0);
    walk.stage.drag(&mut walk.cx, folder.0, folder.1);
    walk.rest();
    walk.stage.let_go(&mut walk.cx, folder.0, folder.1);
    walk.rest();
    assert_eq!(walk.ask(|model| model.settings.folder_of(&trigger).map(str::to_owned)).as_deref(), Some("Clientes"));

    // Deleted, and taken back to where it was and as it was.
    let before = walk.triggers();
    walk.pick(&trigger, "Eliminar");
    assert!(!walk.triggers().contains(&trigger));
    walk.press("Deshacer");
    assert_eq!(walk.triggers(), before);
    assert!(walk.ask(|model| model.settings.is_favorite(&trigger) && model.settings.folder_of(&trigger) == Some("Clientes")));

    // To Ajustes from a folder, and back to it.
    walk.cx.update(|cx| walk.khipu.change(cx, |model| model.show_folder(Some("Clientes".into()))));
    walk.rest();
    walk.press("Más");
    walk.press("Ajustes");
    assert!(walk.ask(|model| model.settings_open));
    walk.keys("escape");
    assert!(walk.ask(|model| !model.settings_open && model.folder.as_deref() == Some("Clientes")));

    // The window is closed, and the next one is where that one was.
    walk.stage.with(&mut walk.cx, |window, cx| window.blur(cx));
    walk.stage.point_at(&mut walk.cx, 880.0, 60.0);
    walk.stage.play(&mut walk.cx, Duration::from_secs(12));
    walk.stage.settle(&mut walk.cx);
    let left = walk.stage.shoot(&mut walk.cx);
    walk.stage.with(&mut walk.cx, |window, _| window.remove_window());
    walk.cx.run_until_parked();
    let khipu = walk.khipu.clone();
    walk.stage = Stage::open(&mut walk.cx, SIZE, 1.5, move |window, cx| MainWindow::new(&khipu, window, cx));
    walk.stage.point_at(&mut walk.cx, 880.0, 60.0);
    walk.rest();
    assert!(walk.stage.shoot(&mut walk.cx) == left);
}
