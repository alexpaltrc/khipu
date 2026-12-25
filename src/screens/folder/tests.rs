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

//! The page of a folder in the studio: what each row does, what is kept of it, and how it looks.

use khipu_kit::studio::{SCALES, Stage, put_on, save, themes};

use super::*;
use crate::app::sample;
use crate::i18n::Lang;
use crate::screens::{main_window::MainWindow, shots};
use gpui::TestAppContext;

type Page = (TestAppContext, Khipu, Stage<MainWindow>);

const SMALLEST: (f32, f32) = (620.0, 540.0);

/// «Trabajo» with these in it, and its page open.
fn page(name: &str, triggers: &[&str], lang: Lang, size: (f32, f32), scale: f32) -> Page {
    let mut state = sample(name, &[&[":otra"], triggers].concat());
    state.settings.lang = lang;
    state.settings.prefix = ";".to_owned();
    state.settings.folders.insert("Trabajo".to_owned());
    state.settings.folders.insert("Casa".to_owned());
    for trigger in triggers {
        state.settings.folder_by_trigger.insert((*trigger).to_owned(), "Trabajo".to_owned());
    }
    state.view = View::FolderOptions("Trabajo".to_owned());
    let (mut cx, khipu, stage) = shots::open(state, size, scale, MainWindow::new);
    stage.settle(&mut cx);
    (cx, khipu, stage)
}

/// The folder whose page is open, or nothing on any other.
fn open(khipu: &Khipu, cx: &TestAppContext) -> Option<String> {
    khipu.model.read_with(cx, |model, _| folder_of(model))
}

fn triggers(khipu: &Khipu, cx: &TestAppContext) -> Vec<String> {
    khipu.model.read_with(cx, |model, _| model.match_file.entries.iter().map(|entry| entry.trigger_label()).collect())
}

const SEVERAL: [&str; 9] = [";hola", ":firma", "gracias", ";direccion", ";telefono", ";horario", ";despedida", ";un-activador-larguísimo-de-verdad", ";sede"];

#[test]
fn it_is_drawn_in_every_theme_scale_and_language() {
    for lang in Lang::ALL {
        let (mut cx, _khipu, stage) = page("folder-lang", &SEVERAL, lang, (900.0, 860.0), 1.0);
        save(&stage.shoot(&mut cx), &format!("carpeta-{lang:?}"));
        let (mut cx, _khipu, stage) = page("folder-small", &SEVERAL, lang, SMALLEST, 1.0);
        save(&stage.shoot(&mut cx), &format!("carpeta-{lang:?}-pequeña"));
        let (mut cx, _khipu, stage) = page("folder-empty", &[], lang, SMALLEST, 1.0);
        save(&stage.shoot(&mut cx), &format!("carpeta-{lang:?}-vacía"));
    }
    let (mut cx, _khipu, stage) = page("folder-theme", &SEVERAL, Lang::Es, (900.0, 860.0), 1.0);
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("carpeta-{name}"));
    }
    for scale in SCALES {
        let (mut cx, _khipu, stage) = page("folder-scale", &SEVERAL[..2], Lang::Es, (900.0, 720.0), scale);
        save(&stage.shoot(&mut cx), &format!("carpeta-{}", (scale * 100.0) as u32));
    }
}

/// The name is kept on leaving the field and on leaving the page; Esc in the field brings back the one
/// there was, and one that is taken is not kept.
#[test]
fn the_name_is_kept_on_leaving_it() {
    let (mut cx, khipu, stage) = page("folder-name", &[";hola"], Lang::Es, shots::WINDOW, 1.0);
    let rename = |cx: &mut TestAppContext, to: &str| {
        stage.tab_to(cx, "Nombre");
        stage.keys(cx, "ctrl-a");
        stage.write(cx, to);
    };
    rename(&mut cx, "Oficina");
    stage.keys(&mut cx, "tab");
    stage.settle(&mut cx);
    assert_eq!(open(&khipu, &cx).as_deref(), Some("Oficina"));

    rename(&mut cx, "Nada");
    stage.keys(&mut cx, "escape");
    assert_eq!(open(&khipu, &cx).as_deref(), Some("Oficina"), "Esc was the field's");
    rename(&mut cx, "Casa");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!(open(&khipu, &cx).as_deref(), Some("Oficina"), "it is another's");
    assert!(khipu.model.read_with(&cx, |model, _| model.renaming_folder.is_none()));

    rename(&mut cx, "Taller");
    let back = stage.heard(&mut cx, "Volver").is_some();
    assert!(back);
    cx.update(|cx| khipu.change(cx, |model| model.banner = None));
    stage.settle(&mut cx);
    stage.click(&mut cx, 60.0, 72.0);
    stage.settle(&mut cx);
    let (folder, there) = khipu.model.read_with(&cx, |model, _| (model.folder.clone(), open(&khipu, &cx).is_some()));
    assert_eq!((folder.as_deref(), there), (Some("Taller"), false));
}

/// It says what it would do as it is typed, does it when it is applied, and waits if it is not.
#[test]
fn a_new_prefix_is_applied_when_asked() {
    let (mut cx, khipu, stage) = page("folder-prefix", &[";hola", ";firma"], Lang::Es, (900.0, 760.0), 1.0);
    assert!(stage.heard(&mut cx, "Aplicar").is_none(), "nothing would change");
    stage.tab_to(&mut cx, "Prefijo");
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, "a");
    stage.settle(&mut cx);
    assert!(stage.heard(&mut cx, "Aplicar").is_some_and(|button| button.is_disabled()));
    save(&stage.shoot(&mut cx), "prefijo-error");
    stage.keys(&mut cx, "backspace");
    stage.write(&mut cx, "::");
    save(&stage.film(&mut cx, [140.0, 250.0, 620.0, 340.0], 12, 3), "film-corregir");
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, ";");
    save(&stage.film(&mut cx, [140.0, 250.0, 620.0, 340.0], 12, 3), "film-como-estaba");
    assert!(stage.heard(&mut cx, "Aplicar  ·  2").is_none());
    stage.write(&mut cx, ":");
    save(&stage.film(&mut cx, [140.0, 250.0, 620.0, 340.0], 12, 3), "film-prefijo");
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, "::");
    stage.settle(&mut cx);
    assert_eq!(triggers(&khipu, &cx), [":otra", ";hola", ";firma"], "not until it is applied");

    // Out and back, what was typed is there.
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.view = View::FolderOptions("Trabajo".to_owned())));
    stage.settle(&mut cx);
    stage.tab_to(&mut cx, "Aplicar  ·  2");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!(triggers(&khipu, &cx), [":otra", "::hola", "::firma"]);
    assert!(stage.heard(&mut cx, "Aplicar  ·  2").is_none());
    assert_eq!(stage.focused_name(&mut cx), "Prefijo");
}

/// Many at once, and names longer than their room.
#[test]
fn long_names_and_many_triggers_keep_to_their_room() {
    let many: Vec<String> = (0..40).map(|i| format!(":{}{i}", "activador-larguísimo-".repeat(1 + i % 5))).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let (mut cx, khipu, stage) = page("folder-long", &many, Lang::Es, SMALLEST, 1.0);
    cx.update(|cx| khipu.change(cx, |model| {
        model.renaming_folder = Some(("Trabajo".to_owned(), "Una carpeta con un nombre que no cabe de ninguna manera en lo alto".to_owned()));
        model.commit_rename_folder();
    }));
    stage.tab_to(&mut cx, "Prefijo");
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, ";");
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "carpeta-larga");
    stage.tab_to(&mut cx, "Aplicar  ·  40");
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "carpeta-larga-foco");
}

#[test]
fn it_is_switched_off_whole() {
    let (mut cx, khipu, stage) = page("folder-off", &[";hola", ";firma"], Lang::Es, shots::WINDOW, 1.0);
    let off = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| [";hola", ";firma", ":otra"].map(|trigger| model.match_file.is_off(trigger)));
    cx.update(|cx| khipu.change(cx, |model| model.set_off(&[";hola".to_owned()], true)));
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "mitad-apagada");
    stage.tab_to(&mut cx, "Encendida");
    stage.keys(&mut cx, "space");
    assert_eq!(off(&cx), [true, true, false], "while any is on, it switches off");
    stage.keys(&mut cx, "space");
    assert_eq!(off(&cx), [false, false, false]);
}

/// Deleted, here or anywhere, its page has nothing to be about; under Ajustes Esc is not the page's.
#[test]
fn it_leaves_with_the_folder() {
    let (mut cx, khipu, stage) = page("folder-delete", &[";hola"], Lang::Es, shots::WINDOW, 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.open_settings()));
    stage.settle(&mut cx);
    stage.with(&mut cx, |window, cx| window.blur(cx));
    stage.keys(&mut cx, "escape");
    assert!(open(&khipu, &cx).is_some(), "Ajustes is over it");
    cx.update(|cx| khipu.change(cx, |model| model.close_settings()));
    stage.settle(&mut cx);
    stage.tab_to(&mut cx, "Eliminar");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!((open(&khipu, &cx), triggers(&khipu, &cx)), (None, vec![":otra".to_owned()]));

    cx.update(|cx| khipu.change(cx, |model| model.view = View::FolderOptions("No existe".to_owned())));
    stage.settle(&mut cx);
    assert_eq!(open(&khipu, &cx), None);
}
