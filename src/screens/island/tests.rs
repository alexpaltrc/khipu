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

use gpui::TestAppContext;
use khipu_kit::studio::{SCALES, Stage, put_on, save, themes};

use crate::app::{AppState, sample};
use crate::screens::Khipu;
use crate::screens::main_window::MainWindow;
use crate::screens::shots::{WINDOW, open};

/// The foot of the window, where all of it happens.
const BAND: [f32; 4] = [200.0, 450.0, 500.0, 150.0];

fn library(name: &str) -> AppState {
    sample(name, &[";hola", ";gracias", ";firma", ";correo", ";tel", ";envio"])
}

fn window(name: &str, scale: f32) -> (TestAppContext, Khipu, Stage<MainWindow>) {
    open(library(name), WINDOW, scale, MainWindow::new)
}

fn film(cx: &mut TestAppContext, stage: &Stage<MainWindow>, name: &str) {
    save(&stage.film(cx, BAND, 30, 3), &format!("film-{name}"));
}

#[test]
fn filmed() {
    let (mut cx, khipu, stage) = window("films", 1.0);
    film(&mut cx, &stage, "enters");
    stage.settle(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.delete(0)));
    film(&mut cx, &stage, "says");
    stage.settle(&mut cx);
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("message-{name}"));
    }
    for scale in SCALES {
        stage.rescale(&mut cx, scale);
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("message-{scale}"));
    }
    stage.play(&mut cx, Duration::from_millis(10));
}
