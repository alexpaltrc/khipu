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

//! The screens over a model of their own, in the studio of the kit (`khipu_kit::studio`), which says
//! what can be done to them: no window opens on the desktop. With the variable `SHOTS` set to a
//! folder, each picture that is saved stays there to be looked at.

use std::time::Duration;

use gpui::{Context, Render, TestAppContext, Window};
use khipu_kit::studio::{self, FRAME, SCALES, Stage, put_on, save, themes};

use super::{Khipu, keys, main_window::MainWindow};
use crate::app::{AppState, View, sample};
use crate::i18n::Lang;

pub const WINDOW: (f32, f32) = (900.0, 600.0);

/// A screen in a window of its own, in the light theme. What it is over is changed with
/// `cx.update(|cx| khipu.change(cx, ..))`.
pub fn open<V: Render>(
    state: AppState,
    size: (f32, f32),
    scale: f32,
    build: impl FnOnce(&Khipu, &mut Window, &mut Context<V>) -> V + 'static,
) -> (TestAppContext, Khipu, Stage<V>) {
    let mut cx = studio::app();
    let khipu = cx.update(|cx| {
        keys::bind(cx);
        keys::speak(state.settings.lang, cx);
        Khipu::new(state, cx)
    });
    let own = khipu.clone();
    let stage = Stage::open(&mut cx, size, scale, move |window, cx| build(&own, window, cx));
    (cx, khipu, stage)
}

/// A message on any screen but the list comes down at the top and pushes the page; on the list it
/// is the island's, and nothing is said twice.
#[test]
fn a_message_is_said_at_the_top_only_away_from_the_list() {
    for scale in SCALES {
        let (mut cx, khipu, stage) = open(sample("bar", &[";a"]), WINDOW, scale, MainWindow::new);
        // Once the list has come in.
        stage.settle(&mut cx);
        let quiet = stage.shoot(&mut cx);
        cx.update(|cx| khipu.change(cx, |model| model.set_info_banner("Se copió la carpeta.")));
        stage.settle(&mut cx);
        let said = stage.shoot(&mut cx);
        // All but its foot, where the island is.
        let page = |shot: &image::RgbaImage| image::imageops::crop_imm(shot, 0, 0, shot.width(), shot.height() * 3 / 4).to_image();
        assert!(said != quiet, "the island says it");
        assert!(page(&said) == page(&quiet), "and nothing else does");
        cx.update(|cx| khipu.change(cx, |model| model.view = View::Tips));
        assert!(stage.settle(&mut cx) > FRAME, "it comes down");
        let said = stage.shoot(&mut cx);
        save(&said, &format!("window-message-{scale}"));
        assert!(said != quiet);
    }
}

#[test]
fn the_window_draws_in_every_theme_and_language() {
    let (mut cx, khipu, stage) = open(sample("themes", &[";a"]), WINDOW, 1.0, MainWindow::new);
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.draw(&mut cx);
        let shot = stage.shoot(&mut cx);
        save(&shot, &format!("window-{name}"));
        // The icon and the name are there, on a bar of one colour.
        let bar = shot.get_pixel(450, 4);
        assert!((0..200).any(|x| shot.get_pixel(x, 16) != bar), "{name}");
    }
    let mut said = Vec::new();
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        cx.update(|cx| {
            khipu.change(cx, |model| {
                model.settings.lang = lang;
                model.view = View::Tips;
                model.set_info_banner(lang.strings().expansion_saved);
            })
        });
        stage.settle(&mut cx);
        let shot = stage.shoot(&mut cx);
        save(&shot, &format!("window-{lang:?}"));
        assert!(!said.contains(&shot), "{lang:?} looks like another language");
        said.push(shot);
    }
}

/// Wherever the keyboard is: on nothing, on the message at the top, on the page. Under a dialog, and
/// with one open, a page hears nothing.
#[test]
fn a_shortcut_is_the_pages_from_anywhere_in_the_window() {
    let (mut cx, khipu, stage) = open(sample("shortcuts", &[";a"]), WINDOW, 1.0, MainWindow::new);
    let in_front = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| std::mem::discriminant(&model.view));
    let list = std::mem::discriminant(&View::List);

    stage.keys(&mut cx, "ctrl-n");
    assert_ne!(in_front(&cx), list, "with the keyboard on nothing");

    // From the cross of the message, over a page that never had the keyboard.
    cx.update(|cx| {
        khipu.change(cx, |model| {
            model.view = View::Tips;
            model.set_error_banner("No se pudo leer el archivo.");
        })
    });
    stage.settle(&mut cx);
    let close = khipu.model.read_with(&cx, |model, _| model.t().banner_close_tip);
    stage.tab_to(&mut cx, close);
    stage.keys(&mut cx, "escape");
    assert_eq!(in_front(&cx), list);

    // A click on the page puts the keyboard in it.
    stage.click(&mut cx, 450.0, 400.0);
    cx.update(|cx| khipu.change(cx, |model| model.open_settings()));
    stage.play(&mut cx, Duration::from_millis(400));
    stage.with(&mut cx, |window, cx| window.blur(cx));
    stage.keys(&mut cx, "ctrl-n");
    assert_eq!(in_front(&cx), list, "Ajustes is over it");
    cx.update(|cx| khipu.change(cx, |model| model.close_settings()));
    stage.settle(&mut cx);
    stage.click(&mut cx, 450.0, 400.0);
    stage.keys(&mut cx, "ctrl-n");
    assert_ne!(in_front(&cx), list, "with the keyboard on the page");
}

/// Even with the keyboard on it: whatever covers it is what is being used.
#[test]
fn no_page_hears_a_shortcut_while_something_covers_it() {
    let (mut cx, khipu, stage) = open(sample("covered", &[";a", ";b"]), WINDOW, 1.0, MainWindow::new);
    let pages: [fn(&mut AppState); 4] = [
        |model| model.show_folder(None),
        |model| model.start_creating(None),
        |model| model.view = View::Tips,
        |model| {
            model.settings.folder_by_trigger.insert(";b".into(), "Clientes".into());
            model.view = View::FolderOptions("Clientes".into());
        },
    ];
    for page in pages {
        cx.update(|cx| khipu.change(cx, page));
        stage.settle(&mut cx);
        let before = khipu.model.read_with(&cx, |model, _| (std::mem::discriminant(&model.view), model.match_file.entries.len()));
        cx.update(|cx| khipu.change(cx, |model| model.open_settings()));
        stage.settle(&mut cx);
        stage.change(&mut cx, |main, window, cx| main.enter_page(window, cx));
        stage.keys(&mut cx, "ctrl-n ctrl-a delete ctrl-s escape");
        let after = khipu.model.read_with(&cx, |model, _| (std::mem::discriminant(&model.view), model.match_file.entries.len()));
        assert_eq!(before, after);
        cx.update(|cx| khipu.change(cx, |model| model.close_settings()));
        stage.settle(&mut cx);
    }
}
