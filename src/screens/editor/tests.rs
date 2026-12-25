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

//! The page as it is used: what blocks saving, where the keyboard goes, and what each bubble does to
//! the draft. Every picture that is saved is one worth looking at (`SHOTS`).

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::TestAppContext;
use khipu_kit::studio::{FRAME, SCALES, Stage, put_on, save, themes};

use super::*;
use crate::app::sample;
use crate::screens::main_window::MainWindow;
use crate::screens::shots;
use crate::yaml::form::FormField;

const DEFAULT: (f32, f32) = (1240.0, 840.0);
const TEXT: &str = "Hola, [[nombre]]:\n\nTu cita es el [[día]] a las [[hora]]. Hoy es {{fecha}}.\n\nGracias por escribir. Si necesitas cambiarla, responde a este mensaje y buscamos otro momento.";

/// The window on a draft with a bit of everything, and the page in it.
struct Open {
    cx: TestAppContext,
    khipu: Khipu,
    stage: Stage<MainWindow>,
}

fn open(size: (f32, f32), scale: f32, start: impl FnOnce(&mut AppState)) -> Open {
    static OPENED: AtomicUsize = AtomicUsize::new(0);
    let mut state = sample(&format!("editor-{}", OPENED.fetch_add(1, Ordering::Relaxed)), &[";hola", ";gracias"]);
    state.settings.lang = Lang::Es;
    start(&mut state);
    let (mut cx, khipu, stage) = shots::open(state, size, scale, MainWindow::new);
    stage.settle(&mut cx);
    Open { cx, khipu, stage }
}

fn full(state: &mut AppState) {
    state.start_creating(None);
    let View::Edit(draft) = &mut state.view else { panic!("no form") };
    draft.prefix = ";".into();
    draft.word = "cita".into();
    draft.date.name = "fecha".into();
    draft.replace = TEXT.into();
    draft.fields = vec![
        FormField { name: "día".into(), kind: crate::yaml::form::FieldKind::Choice, default: String::new(), options: ["lunes", "martes", "miércoles"].map(String::from).into() },
        FormField { name: "hora".into(), default: "10:30".into(), ..Default::default() },
    ];
}

impl Open {
    fn draft(&self) -> EditState {
        self.khipu.model.read_with(&self.cx, |model, _| match &model.view {
            View::Edit(draft) => draft.clone(),
            _ => panic!("the form is not in front"),
        })
    }

    fn is_open(&self) -> bool {
        self.khipu.model.read_with(&self.cx, |model, _| matches!(model.view, View::Edit(_)))
    }

    fn change(&mut self, change: impl FnOnce(&mut AppState)) {
        let khipu = self.khipu.clone();
        self.cx.update(|cx| khipu.change(cx, change));
        self.stage.settle(&mut self.cx);
    }

    fn keys(&mut self, keys: &str) {
        self.stage.keys(&mut self.cx, keys);
        self.stage.settle(&mut self.cx);
    }

    fn write(&mut self, text: &str) {
        self.stage.write(&mut self.cx, text);
        self.stage.settle(&mut self.cx);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.stage.click(&mut self.cx, x, y);
        self.stage.settle(&mut self.cx);
    }

    fn shoot(&mut self, name: &str) -> image::RgbaImage {
        let shot = self.stage.shoot(&mut self.cx);
        save(&shot, &format!("editor-{name}"));
        shot
    }

    fn focused(&mut self) -> String {
        self.stage.focused_name(&mut self.cx)
    }
}

/// How the window opens the first time is how most people will always see it.
#[test]
fn the_default_window_has_room_for_the_preview_beside_the_form() {
    let width = crate::display::DEFAULT_SIZE.width;
    let (form, beside) = columns(width - page_margin(width) * 2.0);
    assert!(beside && form >= FORM_LEAST);
    assert!(!columns(crate::display::MIN_SIZE.width).1, "the smallest has none");
}

#[test]
fn the_page_in_every_theme_and_language() {
    let mut page = open(DEFAULT, 1.0, full);
    for (name, palette) in themes() {
        page.cx.update(|cx| put_on(palette, cx));
        page.stage.settle(&mut page.cx);
        page.shoot(name);
    }
}
