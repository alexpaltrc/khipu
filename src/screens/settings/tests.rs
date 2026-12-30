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

//! Ajustes in the studio: what each setting does, what is asked and said, and how it all looks.

use khipu_kit::studio::{FRAME, SCALES, Stage, put_on, save, themes};

use super::*;
use crate::app::{AppState, sample};
use crate::exclusions::ExcludedApp;
use crate::hotkey::{DEFAULT, HotkeyWatch, Input, Shortcut};
use crate::i18n::Lang;
use crate::screens::shots;
use crate::theme::ThemeMode;
use gpui::TestAppContext;

type Page = (TestAppContext, Khipu, Stage<Settings>);

const ROOMY: (f32, f32) = (900.0, 1040.0);
const WINDOW: (f32, f32) = shots::WINDOW;
const SMALLEST: (f32, f32) = (620.0, 540.0);

fn app(name: &str) -> ExcludedApp {
    ExcludedApp { exe: format!("{}.exe", name.to_lowercase().replace(' ', "")), name: name.to_owned() }
}

/// With everything Ajustes can show.
fn full(name: &str, lang: Lang) -> AppState {
    let mut state = sample(name, &[":hola", ":adios", ":firma"]);
    state.settings.lang = lang;
    state.settings.prefix = ":".to_owned();
    state.settings.excluded_apps = vec![app("Dibujo"), app("Terminal")];
    state.hotkey = Some(HotkeyWatch::idle(taken()));
    state.installed = true;
    state.open_settings();
    state
}

/// The keys that belong to another program.
fn taken() -> Shortcut {
    Shortcut { mods: DEFAULT.mods, input: Input::Key(0x4B) }
}

fn open(state: AppState, size: (f32, f32), scale: f32) -> Page {
    let (mut cx, khipu, stage) = shots::open(state, size, scale, Settings::new);
    stage.settle(&mut cx);
    (cx, khipu, stage)
}

fn prefix(khipu: &Khipu, cx: &TestAppContext) -> String {
    khipu.model.read_with(cx, |model, _| model.settings.prefix.clone())
}

/// Whether the question about the prefix is being asked.
fn asked(khipu: &Khipu, cx: &TestAppContext) -> bool {
    khipu.model.read_with(cx, |model, _| model.prefix_rename.is_some())
}

/// Opens «Añadir» on these, as the button does with the ones that are open.
fn offer(stage: &Stage<Settings>, open: Vec<ExcludedApp>, cx: &mut TestAppContext) {
    let programs = stage.view.read_with(cx, |settings, _| settings.dialog.content().map(|parts| parts.programs.clone()));
    let Some(programs) = programs else { panic!("Ajustes is closed") };
    stage.with(cx, |window, cx| programs.update(cx, |programs, cx| programs.offer(open, window, cx)));
    stage.settle(cx);
}

// ---- How it looks ----

#[test]
fn it_is_drawn_in_every_theme_scale_and_language() {
    for lang in Lang::ALL {
        let (mut cx, _khipu, stage) = open(full("settings-look", lang), ROOMY, 1.0);
        save(&stage.shoot(&mut cx), &format!("ajustes-{lang:?}"));
    }
    let (mut cx, _khipu, stage) = open(full("settings-themes", Lang::Es), ROOMY, 1.0);
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("ajustes-{name}"));
    }
    for scale in SCALES {
        let (mut cx, _khipu, stage) = open(full("settings-scale", Lang::Es), ROOMY, scale);
        save(&stage.shoot(&mut cx), &format!("ajustes-{}", (scale * 100.0) as u32));
    }
}

/// In the smallest window, with everything in it saying the most it can.
#[test]
fn it_fits_the_smallest_window_in_every_language() {
    for lang in Lang::ALL {
        let mut state = full("settings-small", lang);
        state.settings.prefix = "zz".to_owned();
        state.shortcut_taken = Some(taken());
        let (mut cx, khipu, stage) = open(state, SMALLEST, 1.0);
        save(&stage.shoot(&mut cx), &format!("pequeña-{lang:?}"));
        stage.wheel(&mut cx, 310.0, 300.0, gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-290.0))));
        cx.update(|cx| khipu.change(cx, |model| {
            let message = model.t().prefix_collision.replace("{list}", ";hola, ;adios");
            model.set_error_banner(message);
        }));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("pequeña-{lang:?}-mensaje"));
    }
}

/// What opens over it: the languages, the programs, and the question with a long list.
#[test]
fn what_opens_over_it() {
    for (name, palette) in themes() {
        let (mut cx, khipu, stage) = open(full("settings-over", Lang::Es), WINDOW, 1.5);
        cx.update(|cx| put_on(palette, cx));
        stage.tab_to(&mut cx, "Apariencia: Sistema");
        stage.keys(&mut cx, "enter");
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("tema-{name}"));
        stage.keys(&mut cx, "escape");
        stage.tab_to(&mut cx, "Idioma: Español");
        stage.keys(&mut cx, "enter");
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("idioma-{name}"));
        stage.keys(&mut cx, "escape");
        offer(&stage, ["Correo", "Hoja de cálculo", "Navegador"].map(app).into(), &mut cx);
        save(&stage.shoot(&mut cx), &format!("programas-{name}"));
        stage.keys(&mut cx, "escape");
        cx.update(|cx| khipu.change(cx, |model| model.prefix_rename = Some(renames(9))));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("pregunta-{name}"));
        stage.tab_to(&mut cx, "Ver 4 más");
        stage.keys(&mut cx, "enter");
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("pregunta-{name}-toda"));
    }
}

fn renames(count: usize) -> Vec<(String, String)> {
    let words = ["hola", "firma", "direccion", "un-activador-larguísimo-de-verdad", "fecha", "gracias"];
    (0..count).map(|i| (words[i % words.len()], i)).map(|(word, i)| (format!(":{word}{i}"), format!(";{word}{i}"))).collect()
}

/// Everything that moves, a frame at a time.
#[test]
fn films() {
    let (mut cx, khipu, stage) = open(full("settings-films", Lang::Es), WINDOW, 1.0);
    let whole = [180.0, 36.0, 540.0, 528.0];
    let head = [560.0, 56.0, 160.0, 44.0];
    cx.update(|cx| khipu.change(cx, |model| model.khipu_spotlight = Some(std::time::Instant::now())));
    stage.draw(&mut cx);
    save(&stage.film(&mut cx, head, 170, 10), "film-foco");
    cx.update(|cx| khipu.change(cx, |model| model.include_app("dibujo.exe")));
    stage.draw(&mut cx);
    save(&stage.film(&mut cx, whole, 12, 4), "film-quitar");
    cx.update(|cx| khipu.change(cx, |model| model.exclude_app(app("Correo"))));
    stage.draw(&mut cx);
    save(&stage.film(&mut cx, whole, 12, 4), "film-añadir");
    cx.update(|cx| khipu.change(cx, |model| model.set_info_banner("Tus expansiones se guardaron.")));
    stage.draw(&mut cx);
    save(&stage.film(&mut cx, [180.0, 440.0, 540.0, 124.0], 24, 4), "film-mensaje");
    cx.update(|cx| khipu.change(cx, |model| {
        model.close_note(true);
        model.prefix_rename = Some(renames(9));
    }));
    stage.settle(&mut cx);
    stage.tab_to(&mut cx, "Ver 4 más");
    stage.keys(&mut cx, "enter");
    save(&stage.film(&mut cx, whole, 16, 4), "film-ver-más");
}

// ---- What it does ----

/// It opens with the keyboard in it, everything can be reached, and Esc closes it.
#[test]
fn the_keyboard_goes_through_all_of_it() {
    let (mut cx, khipu, stage) = open(full("settings-keys", Lang::Es), WINDOW, 1.0);
    let mut heard = Vec::new();
    for _ in 0..12 {
        stage.keys(&mut cx, "tab");
        heard.push(stage.focused_name(&mut cx));
    }
    let wanted = [
        "Apariencia: Sistema", "Idioma: Español", "Cerrar", ":", "Añadir", "Quitar: Dibujo", "Quitar: Terminal",
        "Prueba un activador de texto o fecha", "Atajo de la barra rápida", "Exportar", "Importar", "Apariencia: Sistema",
    ];
    assert_eq!(heard, wanted);
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert!(!khipu.model.read_with(&cx, |model, _| model.settings_open));
}

/// The theme is chosen from its menu; the hidden one is in it once found, and pointed out.
#[test]
fn a_theme_is_chosen_from_its_menu() {
    let (mut cx, khipu, stage) = open(full("settings-theme", Lang::Es), WINDOW, 1.0);
    let mode = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| model.settings.theme_mode);
    let choose = |keys: &str, cx: &mut TestAppContext| {
        stage.keys(cx, "enter");
        // Not until it is still: the light may be on.
        stage.play(cx, std::time::Duration::from_millis(500));
        stage.keys(cx, keys);
        stage.settle(cx);
    };
    stage.tab_to(&mut cx, "Apariencia: Sistema");
    choose("home down enter", &mut cx);
    assert_eq!(mode(&cx), ThemeMode::Light);
    assert_eq!(stage.focused_name(&mut cx), "Apariencia: Tema claro");
    choose("end enter", &mut cx);
    assert_eq!(mode(&cx), ThemeMode::UltraDark, "the hidden one is not there yet");
    cx.update(|cx| khipu.change(cx, |model| {
        model.settings.khipu_theme_found = true;
        model.khipu_spotlight = Some(std::time::Instant::now());
    }));
    stage.draw(&mut cx);
    assert_eq!(stage.focused_name(&mut cx), "Apariencia: Ultra oscuro", "it takes the keyboard");
    choose("end enter", &mut cx);
    assert_eq!(mode(&cx), ThemeMode::Khipu);
    assert!(khipu.model.read_with(&cx, |model, _| model.khipu_spotlight.is_none()));
}

/// The light goes out by itself, and nothing goes on being drawn. Without animations it is still.
#[test]
fn the_light_round_the_theme_goes_out() {
    let (mut cx, khipu, stage) = open(full("settings-light", Lang::Es), WINDOW, 1.0);
    let dark = stage.shoot(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.khipu_spotlight = Some(std::time::Instant::now())));
    stage.play(&mut cx, FRAME);
    assert!(stage.shoot(&mut cx) != dark);
    stage.play(&mut cx, look::SPOTLIGHT);
    stage.settle(&mut cx);
    assert!(khipu.model.read_with(&cx, |model, _| model.khipu_spotlight.is_none()));
}

#[test]
fn a_language_is_chosen_from_its_menu() {
    let (mut cx, khipu, stage) = open(full("settings-language", Lang::Es), WINDOW, 1.0);
    stage.tab_to(&mut cx, "Idioma: Español");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "home enter");
    stage.settle(&mut cx);
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.settings.lang), Lang::En);
    assert_eq!(stage.focused_name(&mut cx), "Language: English");
}

/// A press asks at once; the arrows walk over the ones between, and it is asked on leaving. Nothing
/// is left unasked by closing. Put away, the prefix there was is back.
#[test]
fn a_new_prefix_is_asked_about_once_it_is_chosen() {
    let (mut cx, khipu, stage) = open(full("settings-prefix", Lang::Es), WINDOW, 1.0);
    // The middle of «;».
    stage.click(&mut cx, 240.0, 215.0);
    assert_eq!((prefix(&khipu, &cx).as_str(), asked(&khipu, &cx)), (";", true));
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert_eq!((prefix(&khipu, &cx).as_str(), asked(&khipu, &cx)), (":", false));
    assert!(khipu.model.read_with(&cx, |model, _| model.settings_open), "only the question was put away");

    stage.tab_to(&mut cx, ":");
    stage.keys(&mut cx, "right right");
    assert_eq!((prefix(&khipu, &cx).as_str(), asked(&khipu, &cx)), ("?", false));
    stage.keys(&mut cx, "tab");
    stage.settle(&mut cx);
    assert!(asked(&khipu, &cx));
    stage.tab_to(&mut cx, "Solo las nuevas");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!((prefix(&khipu, &cx).as_str(), asked(&khipu, &cx)), ("?", false));

    stage.tab_to(&mut cx, "?");
    stage.keys(&mut cx, "left");
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert!(asked(&khipu, &cx), "closing does not decide it");
    stage.tab_to(&mut cx, "Cambiarlas");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    let triggers = khipu.model.read_with(&cx, |model, _| model.match_file.entries.iter().map(|entry| entry.trigger_label()).collect::<Vec<_>>());
    assert_eq!(triggers, ["::hola", "::adios", "::firma"]);
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert!(!khipu.model.read_with(&cx, |model, _| model.settings_open));
}

/// Any other prefix is typed; nothing at all is not one, and the one there was comes back.
#[test]
fn another_prefix_is_typed() {
    let (mut cx, khipu, stage) = open(full("settings-other", Lang::Es), WINDOW, 1.0);
    // The middle of «Otro».
    stage.click(&mut cx, 438.0, 215.0);
    assert_eq!(stage.focused_name(&mut cx), "Otro", "with the keyboard in its box");
    stage.write(&mut cx, "z");
    assert_eq!(prefix(&khipu, &cx), "z");
    stage.keys(&mut cx, "backspace");
    assert_eq!(prefix(&khipu, &cx), "z", "nothing is no prefix");
    stage.write(&mut cx, ",");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!((prefix(&khipu, &cx).as_str(), asked(&khipu, &cx)), (",", true));
}

/// The window can be closed with a new prefix still in its box: the question waits for whoever comes back.
#[test]
fn the_question_about_a_prefix_outlives_the_window() {
    let (mut cx, khipu, stage) = open(full("settings-owed", Lang::Es), WINDOW, 1.0);
    stage.click(&mut cx, 438.0, 215.0);
    stage.write(&mut cx, "z");
    stage.with(&mut cx, |window, _| window.remove_window());
    cx.run_until_parked();
    let own = khipu.clone();
    let stage = Stage::open(&mut cx, WINDOW, 1.0, move |window, cx| Settings::new(&own, window, cx));
    stage.settle(&mut cx);
    assert!(!asked(&khipu, &cx));
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert_eq!((prefix(&khipu, &cx).as_str(), asked(&khipu, &cx)), ("z", true));
}

/// Only the installed copy takes the expansions with it, and only there it is said.
#[test]
fn an_installed_copy_says_that_uninstalling_deletes_the_expansions() {
    for installed in [false, true] {
        let mut state = full("settings-uninstall", Lang::Es);
        state.installed = installed;
        let (mut cx, _khipu, stage) = open(state, ROOMY, 1.0);
        let Some(export) = stage.heard(&mut cx, "Exportar") else { panic!("there is nothing to export with") };
        assert_eq!(export.description().unwrap_or_default().contains("Si desinstalas Khipu"), installed);
    }
}

/// A program goes on the list from the menu and off with its cross.
#[test]
fn a_program_is_added_and_taken_off() {
    let (mut cx, khipu, stage) = open(full("settings-programs", Lang::Es), WINDOW, 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.set_favorite(":firma", true)));
    let listed = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| model.settings.excluded_apps.iter().map(|app| app.name.clone()).collect::<Vec<_>>());
    offer(&stage, vec![app("Correo")], &mut cx);
    stage.keys(&mut cx, "home enter");
    stage.settle(&mut cx);
    assert!(listed(&cx).contains(&"Correo".to_owned()));
    assert!(khipu.model.read_with(&cx, |model, _| model.can_undo()), "the list of expansions is as it was, and so is what can be taken back");
    stage.tab_to(&mut cx, "Quitar: Dibujo");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert!(!listed(&cx).contains(&"Dibujo".to_owned()));
    assert!(stage.heard(&mut cx, "Quitar: Dibujo").is_none(), "its line has gone");
    assert!(!stage.focused_name(&mut cx).is_empty(), "the keyboard is not lost with it");
    offer(&stage, Vec::new(), &mut cx);
    assert!(stage.heard(&mut cx, "No hay otros programas abiertos").is_some());
}

/// Pressed, it listens; what is held is seen, and looking elsewhere gives the keys back.
#[test]
fn the_shortcut_listens_until_something_else_is_touched() {
    let (mut cx, khipu, stage) = open(full("settings-shortcut", Lang::Es), WINDOW, 1.0);
    let listens = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| model.shortcut_capture.is_some());
    let area = [180.0, 420.0, 540.0, 144.0];
    stage.tab_to(&mut cx, "Atajo de la barra rápida");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "enter");
    assert!(listens(&cx));
    save(&stage.film(&mut cx, area, 8, 4), "film-escucha");
    cx.update(|cx| khipu.change(cx, |model| model.shortcut_capture = Some(DEFAULT.mods)));
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "atajo-oyendo");
    stage.keys(&mut cx, "tab");
    assert!(!listens(&cx), "the keyboard went away");
    stage.keys(&mut cx, "shift-tab enter");
    assert!(listens(&cx));
    stage.click(&mut cx, 230.0, 80.0);
    assert!(!listens(&cx), "something else was pressed");

    // Keys of another program are said to be so, and leave the ones there were.
    cx.update(|cx| khipu.change(cx, |model| model.set_launcher_shortcut(taken())));
    stage.draw(&mut cx);
    save(&stage.film(&mut cx, area, 12, 4), "film-ocupado");
    assert!(khipu.model.read_with(&cx, |model, _| model.shortcut_taken == Some(taken()) && model.search_shortcut == DEFAULT));
}

/// Without a thread to give it the keys there is no shortcut to choose.
#[test]
fn there_is_no_shortcut_where_it_cannot_be_heard() {
    let mut state = full("settings-no-hotkey", Lang::Es);
    state.hotkey = None;
    let (mut cx, _khipu, stage) = open(state, WINDOW, 1.0);
    assert!(stage.heard(&mut cx, "Atajo de la barra rápida").is_none() && stage.heard(&mut cx, "Exportar").is_some());
}

/// A message is heard, an error waits for its cross, and what is said to the window is not said here.
#[test]
fn what_is_said_is_said_at_the_foot() {
    let (mut cx, khipu, stage) = open(full("settings-said", Lang::Es), WINDOW, 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.set_error_banner("No se pudo guardar.")));
    save(&stage.film(&mut cx, [186.0, 440.0, 528.0, 160.0], 18, 3), "film-dicho");
    stage.settle(&mut cx);
    assert!(stage.heard(&mut cx, "No se pudo guardar").is_some());
    stage.tab_to(&mut cx, "Importar");
    stage.keys(&mut cx, "tab enter");
    stage.settle(&mut cx);
    assert!(khipu.model.read_with(&cx, |model, _| model.note(true).is_none()));
    assert!(stage.heard(&mut cx, "No se pudo guardar").is_none());
}

/// The rest of a long list is seen on asking, and the keyboard goes on from there.
#[test]
fn the_rest_of_the_question_is_seen_on_asking() {
    for (count, next) in [(9, "Cambiarlas"), (40, "¿Cambiar también tus expansiones?")] {
        let (mut cx, khipu, stage) = open(full("settings-rest", Lang::Es), WINDOW, 1.0);
        cx.update(|cx| khipu.change(cx, |model| model.prefix_rename = Some(renames(count))));
        stage.settle(&mut cx);
        stage.tab_to(&mut cx, &format!("Ver {} más", count - 5));
        stage.keys(&mut cx, "enter");
        stage.settle(&mut cx);
        stage.keys(&mut cx, "tab");
        assert_eq!(stage.focused_name(&mut cx), next);
        save(&stage.shoot(&mut cx), &format!("pregunta-{count}"));
    }
}
