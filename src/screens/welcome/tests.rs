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

//! The welcome in the studio: from the first step to the list with the keyboard, what the box answers,
//! that it all fits, and pictures and films of it.

use gpui::TestAppContext;
use khipu_kit::studio::{SCALES, Stage, put_on, save, themes};

use super::*;
use crate::app::sample;
use crate::i18n::Lang;
use crate::screens::main_window::MainWindow;
use crate::screens::shots::{WINDOW, open};

const LEAST: (f32, f32) = (620.0, 540.0);

fn welcome(name: &str, size: (f32, f32), scale: f32) -> (TestAppContext, Khipu, Stage<MainWindow>) {
    let mut state = sample(name, &[]);
    state.view = View::Onboarding;
    let (mut cx, khipu, stage) = open(state, size, scale, MainWindow::new);
    stage.play(&mut cx, Duration::from_millis(900));
    (cx, khipu, stage)
}

fn go(khipu: &Khipu, stage: &Stage<MainWindow>, cx: &mut TestAppContext, step: usize) {
    cx.update(|cx| {
        khipu.memory.welcome.update(cx, |memory, cx| {
            memory.step = step;
            cx.notify();
        })
    });
    stage.play(cx, Duration::from_millis(900));
}

fn step(khipu: &Khipu, cx: &TestAppContext) -> usize {
    khipu.memory.welcome.read_with(cx, |memory, _| memory.step)
}

#[test]
fn every_step_in_every_theme_scale_and_language() {
    let (mut cx, khipu, stage) = welcome("welcome-looks", WINDOW, 1.5);
    for (theme, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for at in 0..STEPS {
            go(&khipu, &stage, &mut cx, at);
            // With the text of the demonstration lit, and the icon on its way.
            stage.play(&mut cx, Duration::from_millis(1100));
            save(&stage.shoot(&mut cx), &format!("welcome-{}-{theme}", at + 1));
        }
    }
    cx.update(|cx| put_on(themes()[0].1, cx));
    for scale in SCALES {
        stage.rescale(&mut cx, scale);
        for at in 0..STEPS {
            go(&khipu, &stage, &mut cx, at);
            stage.play(&mut cx, Duration::from_millis(1100));
            save(&stage.shoot(&mut cx), &format!("welcome-{}-{scale}", at + 1));
        }
    }
}

/// In the smallest window there is, with animations off, and with them.
#[test]
fn every_step_fits_in_the_smallest_window() {
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        for still in [false, true] {
            let (mut cx, khipu, stage) = welcome("welcome-least", LEAST, 1.0);
            cx.update(|cx| {
                cx.set_reduce_motion(still);
                khipu.change(cx, |model| {
                    model.settings.lang = lang;
                    model.settings.prefix = "::".into();
                });
            });
            for at in 0..STEPS {
                go(&khipu, &stage, &mut cx, at);
                stage.play(&mut cx, Duration::from_millis(1100));
                save(&stage.shoot(&mut cx), &format!("least-{}-{lang:?}{}", at + 1, if still { "-still" } else { "" }));
                let t = lang.strings();
                let foot = stage.heard(&mut cx, if at == 3 { t.onboarding_start } else { t.onboarding_next });
                assert!(foot.and_then(|node| node.bounds()).is_some_and(|at| at.y1 <= f64::from(LEAST.1)));
            }
        }
    }
}

/// Enter alone gets to the box, and Tab from there to the end. Esc is no way out.
#[test]
fn with_the_keyboard_from_one_end_to_the_other() {
    for still in [false, true] {
        let (mut cx, khipu, stage) = welcome("welcome-keys", WINDOW, 1.0);
        cx.update(|cx| cx.set_reduce_motion(still));
        let wait = Duration::from_millis(600);
        assert_eq!(stage.focused_name(&mut cx), "Siguiente");
        stage.keys(&mut cx, "escape enter");
        stage.play(&mut cx, wait);
        assert_eq!((step(&khipu, &cx), stage.focused_name(&mut cx).as_str()), (1, "Siguiente"));
        stage.keys(&mut cx, "enter");
        stage.play(&mut cx, wait);
        assert_eq!((step(&khipu, &cx), stage.focused_name(&mut cx).as_str()), (2, "Pruébalo aquí"));
        stage.keys(&mut cx, "tab");
        assert_eq!(stage.focused_name(&mut cx), "Volver");
        // Back to the first, which has no such button: the keyboard is not lost with it.
        stage.keys(&mut cx, "enter");
        stage.play(&mut cx, wait);
        assert_eq!((step(&khipu, &cx), stage.focused_name(&mut cx).as_str()), (1, "Volver"));
        stage.keys(&mut cx, "enter");
        stage.play(&mut cx, wait);
        assert_eq!((step(&khipu, &cx), stage.focused_name(&mut cx).as_str()), (0, "Siguiente"));
        assert!(stage.heard(&mut cx, "Volver").is_none());
        for _ in 0..2 {
            stage.keys(&mut cx, "enter");
            stage.play(&mut cx, wait);
        }
        stage.keys(&mut cx, "tab tab enter");
        stage.play(&mut cx, wait);
        assert_eq!((step(&khipu, &cx), stage.focused_name(&mut cx).as_str()), (3, "Empezar"));
        stage.keys(&mut cx, "enter");
        stage.play(&mut cx, wait);
        assert!(khipu.model.read_with(&cx, |model, _| model.settings.onboarding_done && matches!(model.view, View::List)));
    }
}

#[test]
fn the_box_says_what_happened() {
    let worked = Lang::Es.strings().onboarding_try_ok;
    let astray = "¿No cambió? Borra todo y vuelve a escribir ;khipu de corrido.";
    let (mut cx, khipu, stage) = welcome("welcome-box", WINDOW, 1.5);
    go(&khipu, &stage, &mut cx, TRYING);
    stage.write(&mut cx, ";khi");
    stage.play(&mut cx, Duration::from_secs(3));
    assert!(stage.heard(&mut cx, astray).is_none(), "somebody still typing");
    stage.write(&mut cx, "z");
    stage.play(&mut cx, Duration::from_millis(1300));
    assert!(stage.heard(&mut cx, astray).is_none(), "they may be about to correct it");
    stage.play(&mut cx, Duration::from_millis(700));
    assert!(stage.heard(&mut cx, astray).is_some());
    save(&stage.shoot(&mut cx), "box-astray");
    stage.keys(&mut cx, "backspace backspace backspace backspace backspace");
    stage.write(&mut cx, ";khip");
    stage.play(&mut cx, Duration::from_millis(400));
    assert!(stage.heard(&mut cx, astray).is_none());
    stage.write(&mut cx, "u");
    save(&stage.film(&mut cx, [140.0, 200.0, 620.0, 260.0], 12, 3), "film-worked");
    stage.settle(&mut cx);
    assert!(stage.heard(&mut cx, worked).is_some());
    save(&stage.shoot(&mut cx), "box-worked");
    // It stays said, whatever is typed next.
    stage.write(&mut cx, " mas");
    stage.play(&mut cx, Duration::from_secs(2));
    assert!(stage.heard(&mut cx, worked).is_some() && stage.heard(&mut cx, astray).is_none());
}

/// The first step and the third ask for nothing once they are there, nor does any behind another
/// window.
#[test]
fn nothing_is_drawn_that_nobody_would_see() {
    let (mut cx, khipu, stage) = welcome("welcome-rest", WINDOW, 1.0);
    stage.settle(&mut cx);
    go(&khipu, &stage, &mut cx, TRYING);
    stage.settle(&mut cx);
    for playing in [1, 3] {
        go(&khipu, &stage, &mut cx, playing);
        stage.deactivate(&mut cx);
        stage.settle(&mut cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        stage.settle(&mut cx);
        cx.update(|cx| cx.set_reduce_motion(false));
    }
}

#[test]
fn the_steps_frame_by_frame() {
    for (theme, palette) in themes().into_iter().take(2) {
        let (mut cx, khipu, stage) = welcome("welcome-films", WINDOW, 1.0);
        cx.update(|cx| put_on(palette, cx));
        let all = [0.0, 40.0, WINDOW.0, WINDOW.1 - 40.0];
        stage.keys(&mut cx, "enter");
        save(&stage.film(&mut cx, all, 20, 5), &format!("film-forward-{theme}"));
        // A change of mind on the way, and then back.
        go(&khipu, &stage, &mut cx, TRYING);
        stage.keys(&mut cx, "tab enter");
        save(&stage.film(&mut cx, all, 20, 5), &format!("film-back-{theme}"));
    }
}

/// One in five frames of each round: what is played, at the size it is played.
#[test]
fn what_is_played_frame_by_frame() {
    for (theme, palette) in themes().into_iter().take(2) {
        for (name, at) in [("demo", 1), ("gesture", 3)] {
            let (mut cx, khipu, stage) = welcome("welcome-played", WINDOW, 1.0);
            cx.update(|cx| put_on(palette, cx));
            cx.update(|cx| {
                khipu.memory.welcome.update(cx, |memory, cx| {
                    memory.step = at;
                    cx.notify();
                })
            });
            stage.play(&mut cx, Duration::from_millis(500));
            let mut sheet = image::RgbaImage::new(3 * 460, 14 * 200);
            for i in 0..42 {
                let shot = stage.shoot(&mut cx);
                let part = image::imageops::crop_imm(&shot, (shot.width() - 460) / 2, if at == 1 { 170 } else { 270 }, 460, 200).to_image();
                image::imageops::replace(&mut sheet, &part, i64::from(i % 3) * 460, i64::from(i / 3) * 200);
                stage.play(&mut cx, Duration::from_millis(120));
            }
            save(&sheet, &format!("sheet-{name}-{theme}"));
        }
    }
}

/// In a window as it opens: the picture of the taskbar has room to be larger, and the third example,
/// the only one of several lines, fills its page to the foot.
#[test]
fn in_a_window_with_room() {
    let (mut cx, khipu, stage) = welcome("welcome-room", (1240.0, 840.0), 1.0);
    go(&khipu, &stage, &mut cx, 1);
    for (name, more) in [("typed", 9000), ("turned", 750), ("lit", 400)] {
        stage.play(&mut cx, Duration::from_millis(more));
        save(&stage.shoot(&mut cx), &format!("room-{name}"));
    }
    go(&khipu, &stage, &mut cx, 3);
    stage.play(&mut cx, Duration::from_millis(1700));
    save(&stage.shoot(&mut cx), "room-tray");
}
