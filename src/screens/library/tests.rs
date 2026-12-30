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

//! The library in the studio: what each gesture does, and pictures of it to look at.

use std::time::Duration;

use gpui::{Modifiers, MouseButton, MouseUpEvent, PlatformInput, Role, ScrollDelta, TestAppContext, Toggled, point, px};
use khipu_kit::Palette;
use khipu_kit::studio::{SCALES, Stage, at, put_on, save, themes};

use super::Library;
use crate::app::{AppState, Kind, View, sample};
use crate::i18n::Lang;
use crate::screens::shots::{WINDOW, library, open};
use crate::screens::{Khipu, main_window::MainWindow};

/// The list alone, or with the frame of the window around it.
fn alone(state: AppState, scale: f32) -> (TestAppContext, Khipu, Stage<Library>) {
    let (mut cx, khipu, stage) = open(state, WINDOW, scale, Library::new);
    stage.settle(&mut cx);
    (cx, khipu, stage)
}

fn whole(state: AppState, scale: f32) -> (TestAppContext, Khipu, Stage<MainWindow>) {
    let (mut cx, khipu, stage) = open(state, WINDOW, scale, MainWindow::new);
    stage.settle(&mut cx);
    (cx, khipu, stage)
}

const LOOKS: [(&str, bool, bool); 3] = [("rows", false, false), ("compact", true, false), ("grid", false, true)];

#[test]
fn selection_reuses_row_positions() {
    let triggers: Vec<_> = (0..2000).map(|i| format!(";t{i}")).collect();
    let names: Vec<_> = triggers.iter().map(String::as_str).collect();
    let (cx, khipu, stage) = alone(sample("lib-index", &names), 1.0);
    let positions = |cx: &TestAppContext| stage.view.read_with(cx, |library, _| library.shown.places.clone());
    let before = positions(&cx);
    let start = std::time::Instant::now();
    for _ in 0..100 {
        cx.update(|cx| khipu.change(cx, |model| model.toggle_selected(";t3")));
    }
    eprintln!("100 selections: {:?}", start.elapsed());
    assert!(std::rc::Rc::ptr_eq(&before, &positions(&cx)));
    cx.update(|cx| khipu.change(cx, |model| model.search_for(";t33")));
    assert_eq!(positions(&cx).len(), 11);
}

#[test]
fn the_library_in_every_theme() {
    let (mut cx, khipu, stage) = whole(library("lib-themes"), 1.5);
    for (theme, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for (look, compact, grid) in LOOKS {
            cx.update(|cx| khipu.change(cx, |model| model.set_list_view(compact, grid)));
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("{look}-{theme}"));
        }
    }
}

#[test]
fn the_library_at_every_scale_and_in_every_language() {
    for scale in SCALES {
        let (mut cx, khipu, stage) = whole(library("lib-scales"), scale);
        cx.update(|cx| put_on(Palette::khipu(), cx));
        for (look, compact, grid) in LOOKS {
            cx.update(|cx| khipu.change(cx, |model| model.set_list_view(compact, grid)));
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("{look}-{scale}"));
        }
    }
    for (lang, grid) in [(Lang::En, false), (Lang::Fil, true), (Lang::Hi, true)] {
        let mut state = library("lib-langs");
        state.settings.grid_view = grid;
        state.settings.lang = lang;
        let (mut cx, _khipu, stage) = open(state, (620.0, 540.0), 1.0, MainWindow::new);
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("narrow-{lang:?}"));
    }
}

/// Where a row is in the window of [`alone`]: the middle of its trigger's line.
fn row(place: usize) -> (f32, f32) {
    (300.0, 144.0 + 68.0 * place as f32)
}

fn view(khipu: &Khipu, cx: &TestAppContext) -> &'static str {
    khipu.model.read_with(cx, |model, _| match &model.view {
        View::List => "list",
        View::Edit(_) => "editor",
        _ => "another",
    })
}

fn current(khipu: &Khipu, cx: &TestAppContext) -> Option<String> {
    khipu.memory.library.read_with(cx, |memory, _| memory.current.clone())
}

fn ticked(khipu: &Khipu, cx: &TestAppContext) -> Vec<String> {
    khipu.model.read_with(cx, |model, _| model.selected.iter().cloned().collect())
}

/// A press that ends within 18 px is a click, however far it wandered on the way back, and one that
/// goes further never is.
#[test]
fn a_press_is_a_click_until_it_has_gone_far() {
    let (mut cx, khipu, stage) = alone(library("lib-click"), 1.0);
    let (x, y) = row(3);
    stage.press(&mut cx, x, y);
    stage.play(&mut cx, Duration::from_secs(2));
    stage.drag(&mut cx, x + 12.0, y + 12.0);
    assert!(khipu.model.read_with(&cx, |model, _| model.dragging.is_none()));
    stage.let_go(&mut cx, x + 12.0, y + 12.0);
    assert_eq!((view(&khipu, &cx), current(&khipu, &cx)), ("editor", Some(";gracias".into())));

    let (mut cx, khipu, stage) = alone(library("lib-drag"), 1.0);
    stage.press(&mut cx, x, y);
    stage.drag(&mut cx, x + 13.0, y + 13.0);
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.dragging.clone()), Some(vec![";gracias".into()]));
    stage.drag(&mut cx, x, y);
    stage.let_go(&mut cx, x, y);
    stage.settle(&mut cx);
    assert_eq!(view(&khipu, &cx), "list", "coming back does not make it a click");
    assert!(khipu.model.read_with(&cx, |model, _| model.dragging.is_none()));
    assert!(stage.view.read_with(&cx, |library, _| library.carry.is_none()), "it is back in its place");
}

/// Ctrl and Shift start choosing several; from there a click ticks and a double click opens.
#[test]
fn clicks_choose_several() {
    let (mut cx, khipu, stage) = alone(library("lib-pick"), 1.0);
    let click = |cx: &mut TestAppContext, place: usize, clicks: usize, modifiers: Modifiers| {
        stage.press_with(cx, MouseButton::Left, row(place), clicks, modifiers);
        let up = MouseUpEvent { button: MouseButton::Left, position: at(row(place).0, row(place).1), modifiers, click_count: clicks };
        stage.send(cx, PlatformInput::MouseUp(up));
        stage.draw(cx);
    };
    click(&mut cx, 1, 1, Modifiers::control());
    click(&mut cx, 3, 1, Modifiers::shift());
    assert_eq!(ticked(&khipu, &cx), [";gracias", ";hoy", ";pedido"], "what is seen between the two");
    click(&mut cx, 0, 1, Modifiers::none());
    click(&mut cx, 2, 1, Modifiers::none());
    assert_eq!(ticked(&khipu, &cx), [";firma", ";gracias", ";hoy"]);
    assert_eq!(view(&khipu, &cx), "list");
    let node = stage.heard(&mut cx, ";hoy, 2026").or_else(|| stage.told(&mut cx).nodes.into_iter().map(|(_, node)| node).find(|node| node.label().is_some_and(|label| label.starts_with(";hoy"))));
    assert_eq!(node.map(|node| (node.role(), node.toggled())), Some((Role::CheckBox, Some(Toggled::True))));
    click(&mut cx, 4, 2, Modifiers::none());
    assert_eq!(view(&khipu, &cx), "editor");
}

/// Ctrl+A is of what the folder, the star and the search leave.
#[test]
fn everything_is_everything_shown() {
    let (mut cx, khipu, stage) = whole(library("lib-all"), 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.show_folder(Some("Clientes".into()))));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "ctrl-a");
    assert_eq!(ticked(&khipu, &cx), [";gracias", ";pedido", ";seguimiento"]);
    // In the search it is of the search.
    cx.update(|cx| khipu.change(cx, |model| model.stop_picking()));
    stage.keys(&mut cx, "ctrl-f");
    stage.write(&mut cx, "gracias");
    stage.keys(&mut cx, "ctrl-a");
    assert_eq!(ticked(&khipu, &cx), Vec::<String>::new());
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.search.clone()), "gracias");
}

/// The arrows walk the list and stop at its ends, in the grid by whole lines, and Enter opens.
#[test]
fn the_list_goes_by_keyboard() {
    let (mut cx, khipu, stage) = whole(library("lib-keys"), 1.0);
    let on = |cx: &TestAppContext| current(&khipu, cx).unwrap_or_default();
    stage.keys(&mut cx, "up");
    assert_eq!(on(&cx), ";vieja", "up starts from the end");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down");
    assert_eq!(on(&cx), ";vieja");
    stage.keys(&mut cx, "left");
    assert_eq!(on(&cx), ";vieja", "to the side there is nothing in a list");
    stage.keys(&mut cx, "escape down down");
    assert_eq!(on(&cx), ";hoy");

    cx.update(|cx| khipu.change(cx, |model| model.set_list_view(false, true)));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down right");
    assert_eq!(on(&cx), ";fuera", "three to a line");
    stage.keys(&mut cx, "down down");
    assert_eq!(on(&cx), ";vieja", "there is a line under it, if not a card");
    stage.keys(&mut cx, "up enter");
    assert_eq!(view(&khipu, &cx), "editor");

    // From another page it is still marked.
    cx.update(|cx| khipu.change(cx, |model| model.view = View::List));
    stage.settle(&mut cx);
    assert_eq!(on(&cx), ";horario");
    stage.keys(&mut cx, "delete");
    assert!(khipu.model.read_with(&cx, |model, _| model.entry_index(";horario").is_none()));
    assert_eq!(on(&cx), "");
    stage.keys(&mut cx, "ctrl-z");
    assert!(khipu.model.read_with(&cx, |model, _| model.entry_index(";horario").is_some()));
}

/// Tab stops once at the list, wherever it is, and Narrator reads the row and which one it is.
#[test]
fn the_list_is_one_stop() {
    let (mut cx, khipu, stage) = whole(library("lib-tab"), 1.0);
    let mut stops = Vec::new();
    for _ in 0..12 {
        stage.keys(&mut cx, "tab");
        stops.push(stage.focused_name(&mut cx));
    }
    let from = stops.iter().position(|stop| stop.starts_with("Vista")).unwrap_or_default();
    let names: Vec<_> = stops[from..].iter().take(4).map(|stop| stop.split(['·', ',', '(']).next().unwrap_or_default().trim().to_owned()).collect();
    let t = khipu.model.read_with(&cx, |model, _| model.t());
    assert_eq!(names, [t.view_label, "Más opciones", t.search_label, ";firma"]);
}

/// Presses what is called this, once it is where it goes.
fn pick(cx: &mut TestAppContext, stage: &Stage<MainWindow>, name: &str) {
    stage.settle(cx);
    let scale = f64::from(stage.with(cx, |window, _| window.scale_factor()));
    let all = stage.told(cx).nodes;
    let chip = all.iter().filter(|(_, node)| node.label().is_some_and(|label| label.split(',').next() == Some(name))).find_map(|(_, node)| node.bounds());
    let Some(at) = chip else {
        let names: Vec<_> = all.iter().filter_map(|(_, node)| node.label().map(str::to_owned)).collect();
        panic!("{name} is not there: {names:?}");
    };
    stage.click(cx, ((at.x0 + at.x1) / 2.0 / scale) as f32, ((at.y0 + at.y1) / 2.0 / scale) as f32);
    stage.settle(cx);
}

/// Whether something in the window is called this.
fn says(cx: &mut TestAppContext, stage: &Stage<MainWindow>, name: &str) -> bool {
    stage.told(cx).nodes.iter().any(|(_, node)| node.label() == Some(name) || node.value() == Some(name))
}

/// Pausing is chosen from «Más opciones», which says how to go on; only a watch that stopped is said
/// above the list, paused or not.
#[test]
fn pausing_is_in_the_menu_and_only_a_failure_is_said() {
    let (mut cx, khipu, stage) = whole(library("lib-pause"), 1.0);
    let t = khipu.model.read_with(&cx, |model, _| model.t());
    let toggle = |cx: &mut TestAppContext, name: &str| {
        stage.tab_to(cx, "Más opciones");
        stage.keys(cx, "enter");
        stage.settle(cx);
        assert!(says(cx, &stage, name), "{name}");
        for _ in 0..12 {
            if stage.focused_name(cx) == name {
                break;
            }
            stage.keys(cx, "down");
        }
        stage.keys(cx, "enter");
        stage.settle(cx);
        khipu.model.update(cx, |model, _| model.take_asks()).iter().any(|ask| matches!(ask, crate::app::Ask::TogglePause))
    };
    let title = |cx: &mut TestAppContext| stage.with(cx, |window, _| window.window_title());
    let paused = format!("{} · En pausa", crate::install::app_name());
    assert!(toggle(&mut cx, t.tray_pause));
    cx.update(|cx| khipu.change(cx, |model| model.paused = true));
    assert_eq!(title(&mut cx), paused, "the taskbar has it at once");
    stage.settle(&mut cx);
    assert!(says(&mut cx, &stage, &paused));
    assert!(!says(&mut cx, &stage, "Sin respuesta"));
    assert!(toggle(&mut cx, t.tray_resume));
    cx.update(|cx| khipu.change(cx, |model| model.paused = false));
    stage.settle(&mut cx);
    assert_eq!(title(&mut cx), crate::install::app_name());
    assert!(!says(&mut cx, &stage, &paused));
    cx.update(|cx| khipu.change(cx, |model| model.watch.failed = true));
    stage.settle(&mut cx);
    assert!(says(&mut cx, &stage, "Sin respuesta"));
}

/// It is said from the first frame of a window that opens paused.
#[test]
fn the_title_says_it_is_paused_in_every_theme_scale_and_language() {
    let paused = |lang| {
        let mut state = library("lib-paused");
        (state.paused, state.settings.lang) = (true, lang);
        state
    };
    let (mut cx, _khipu, stage) = whole(paused(Lang::Es), 2.0);
    for (theme, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("paused-{theme}"));
    }
    for (lang, scale) in [(Lang::Es, 1.0), (Lang::En, 1.25), (Lang::Fil, 1.5), (Lang::Hi, 2.0)] {
        let (mut cx, _khipu, stage) = whole(paused(lang), scale);
        save(&stage.shoot(&mut cx), &format!("paused-{lang:?}-{scale}"));
    }
}

/// Esc takes one thing away at a time.
#[test]
fn esc_goes_a_layer_at_a_time() {
    let (mut cx, khipu, stage) = whole(library("lib-esc"), 1.0);
    stage.keys(&mut cx, "ctrl-a down");
    assert_eq!(current(&khipu, &cx), Some(";firma".into()));
    stage.keys(&mut cx, "escape");
    assert_eq!((current(&khipu, &cx), ticked(&khipu, &cx).len()), (None, 12));
    stage.keys(&mut cx, "escape");
    assert_eq!(khipu.model.read_with(&cx, |model, _| (model.picking, model.selected.len())), (false, 0));

    stage.keys(&mut cx, "ctrl-l");
    stage.write(&mut cx, "sala");
    stage.settle(&mut cx);
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.search.clone()), "sala");
    stage.keys(&mut cx, "escape");
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.search.clone()), "");
    stage.write(&mut cx, "x");
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.search.clone()), "x", "the keyboard is still in the search");
    stage.keys(&mut cx, "escape escape down");
    assert_eq!(current(&khipu, &cx), Some(";firma".into()), "and now it is not");
}

/// The cross in the field, there only while something is looked for, is the one way to empty the search
/// with the pointer. It leaves the keyboard in it, and is one Tab away.
#[test]
fn a_search_is_emptied_from_its_field() {
    const CLEAR: &str = "Borrar búsqueda";
    let (mut cx, khipu, stage) = whole(library("lib-clear"), 1.0);
    let search = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| model.search.clone());
    let places = |cx: &mut TestAppContext| {
        let nodes = stage.told(cx).nodes;
        nodes.into_iter().filter(|(_, node)| node.label() == Some(CLEAR)).filter_map(|(_, node)| node.bounds()).collect::<Vec<_>>()
    };
    assert!(places(&mut cx).is_empty(), "nothing is looked for");
    // With some found, one by one in every look, and with none.
    for (what, compact, grid) in [("la", false, false), ("la", true, false), ("la", false, true), ("zzz", false, false)] {
        for keyboard in [false, true] {
            cx.update(|cx| khipu.change(cx, |model| model.set_list_view(compact, grid)));
            stage.keys(&mut cx, "ctrl-f");
            stage.write(&mut cx, what);
            stage.settle(&mut cx);
            assert_eq!(search(&cx), what);
            let found = places(&mut cx);
            assert_eq!(found.len(), 1, "{what}: one, in the field");
            if keyboard {
                stage.keys(&mut cx, "tab");
                assert_eq!(stage.focused_name(&mut cx), CLEAR);
                stage.keys(&mut cx, "enter");
            } else {
                stage.click(&mut cx, ((found[0].x0 + found[0].x1) / 2.0) as f32, ((found[0].y0 + found[0].y1) / 2.0) as f32);
            }
            stage.settle(&mut cx);
            assert_eq!((search(&cx), view(&khipu, &cx)), (String::new(), "list"), "{what}, by keyboard: {keyboard}");
            assert!(places(&mut cx).is_empty(), "it goes with it");
            stage.write(&mut cx, "x");
            assert_eq!(search(&cx), "x", "the keyboard is in the search");
            stage.keys(&mut cx, "escape");
        }
    }
    // A token is one Tab away too, and Enter lets it go.
    cx.update(|cx| khipu.change(cx, |model| model.show_favorites(true)));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "ctrl-f tab enter");
    assert!(!khipu.model.read_with(&cx, |model, _| model.favorites_only));
}

/// What the field offers, by name. The rows are options too, and start with their trigger; and the one
/// that is lit is said again from inside the field.
fn offered(cx: &mut TestAppContext, stage: &Stage<MainWindow>) -> Vec<String> {
    stage.settle(cx);
    let options = stage.told(cx).nodes.into_iter().filter(|(_, node)| node.role() == Role::ListBoxOption);
    let mut names: Vec<_> = options.filter_map(|(_, node)| node.label().map(str::to_owned)).filter(|name| !name.starts_with(';')).collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    names
}

type Narrowed = (Option<String>, Option<Kind>, bool, String);

fn narrowed(khipu: &Khipu, cx: &TestAppContext) -> Narrowed {
    khipu.model.read_with(cx, |model, _| (model.folder.clone(), model.kind, model.favorites_only, model.search.clone()))
}

const EVERYTHING: Narrowed = (None, None, false, String::new());

/// What is taken goes into the field and out of what is offered, one on top of another, with the keyboard
/// always in the letters; Backspace lets go of the last, a press of any, and the cross of all.
#[test]
fn the_field_narrows_by_folder_kind_and_star() {
    let (mut cx, khipu, stage) = whole(library("lib-field"), 1.0);
    assert!(offered(&mut cx, &stage).is_empty());
    stage.keys(&mut cx, "ctrl-f");
    let all = ["Clientes", "Reuniones", "Sin carpeta", "Nueva carpeta", "Con fecha u hora", "Con preguntas", "Solo texto", "Favoritas"];
    assert_eq!(offered(&mut cx, &stage), all);
    // A press on the letters does not close it, and one on what is offered does not take the keyboard.
    stage.click(&mut cx, 450.0, 120.0);
    assert_eq!(offered(&mut cx, &stage), all);
    pick(&mut cx, &stage, "Clientes");
    assert_eq!(narrowed(&khipu, &cx), (Some("Clientes".into()), None, false, String::new()));
    assert!(offered(&mut cx, &stage).is_empty(), "it goes once something is taken");
    stage.write(&mut cx, "gra");
    assert_eq!(narrowed(&khipu, &cx).3, "gra", "the keyboard is still in the field");
    stage.keys(&mut cx, "backspace backspace backspace");
    assert_eq!(narrowed(&khipu, &cx).0, Some("Clientes".into()), "the letters go first");
    // None of its three is starred or has a date.
    assert!(described(&mut cx, &stage, "Clientes").contains("la que estás viendo"));
    assert_eq!(offered(&mut cx, &stage), ["Clientes", "Reuniones", "Sin carpeta", "Nueva carpeta", "Con preguntas", "Solo texto"]);
    stage.keys(&mut cx, "down enter");
    stage.settle(&mut cx);
    assert_eq!(narrowed(&khipu, &cx).0, Some("Clientes".into()), "it already is");
    stage.keys(&mut cx, "ctrl-f");
    pick(&mut cx, &stage, "Con preguntas");
    assert_eq!(narrowed(&khipu, &cx), (Some("Clientes".into()), Some(Kind::Questions), false, String::new()));
    stage.keys(&mut cx, "backspace");
    assert_eq!(narrowed(&khipu, &cx), (Some("Clientes".into()), None, false, String::new()));
    stage.keys(&mut cx, "backspace");
    assert_eq!(narrowed(&khipu, &cx), EVERYTHING);
    stage.keys(&mut cx, "backspace");
    assert_eq!(narrowed(&khipu, &cx), EVERYTHING);

    // A press on one lets go of it, and leaves the other and what is written.
    pick(&mut cx, &stage, "Favoritas");
    cx.update(|cx| khipu.change(cx, |model| model.show_folder(Some(String::new()))));
    stage.write(&mut cx, "firma");
    stage.settle(&mut cx);
    assert_eq!(narrowed(&khipu, &cx), (Some(String::new()), None, true, "firma".into()));
    pick(&mut cx, &stage, "Sin carpeta");
    assert_eq!(narrowed(&khipu, &cx), (None, None, true, "firma".into()));
    pick(&mut cx, &stage, "Borrar búsqueda");
    assert_eq!(narrowed(&khipu, &cx), EVERYTHING);
}

/// With letters, only what is called so, and only if it would leave something; Enter takes the first,
/// and the arrows any other. Esc closes it and leaves what was there.
#[test]
fn the_field_finds_a_folder_by_its_name() {
    let (mut cx, khipu, stage) = whole(library("lib-field-keys"), 1.0);
    stage.keys(&mut cx, "ctrl-f");
    stage.write(&mut cx, "CLIEN");
    assert_eq!(offered(&mut cx, &stage), ["Clientes"]);
    stage.keys(&mut cx, "enter");
    assert_eq!(narrowed(&khipu, &cx), (Some("Clientes".into()), None, false, String::new()));
    stage.write(&mut cx, "fav");
    assert!(offered(&mut cx, &stage).is_empty(), "none of them is starred");
    stage.keys(&mut cx, "enter ctrl-a");
    stage.write(&mut cx, "con");
    assert_eq!(offered(&mut cx, &stage), ["Con preguntas"]);
    stage.keys(&mut cx, "escape");
    assert!(offered(&mut cx, &stage).is_empty());
    assert_eq!(narrowed(&khipu, &cx), (Some("Clientes".into()), None, false, "con".into()));
    stage.keys(&mut cx, "escape");
    assert_eq!(narrowed(&khipu, &cx), (Some("Clientes".into()), None, false, String::new()), "the letters, and then the folder");
    stage.settle(&mut cx);

    // Down goes in, by lines, and up comes out of the first.
    cx.update(|cx| khipu.change(cx, |model| model.show_everything()));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "ctrl-f down right enter");
    assert_eq!(narrowed(&khipu, &cx).0, Some("Reuniones".into()));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down down up up");
    stage.write(&mut cx, "a");
    stage.keys(&mut cx, "left");
    stage.write(&mut cx, "b");
    assert_eq!(narrowed(&khipu, &cx).3, "ba", "left is of the letters again");
}

/// What was just saved is seen, even if what the field asks for would leave it out.
#[test]
fn what_was_saved_is_seen_whatever_the_field_asks_for() {
    let (mut cx, khipu, stage) = whole(library("lib-field-saved"), 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.show_kind(Some(Kind::Dates))));
    stage.settle(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.saved = Some(";hoy".into())));
    assert_eq!(narrowed(&khipu, &cx).1, Some(Kind::Dates), "it is there");
    cx.update(|cx| khipu.change(cx, |model| model.saved = Some(";banco".into())));
    assert_eq!(narrowed(&khipu, &cx), EVERYTHING);
}

/// The field with all it can hold, and what it offers, however little room there is.
#[test]
fn the_field_in_every_size_and_language() {
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        for (size, wide) in [("narrow", 420.0), ("wide", 900.0)] {
            let mut state = library("lib-field-langs");
            state.settings.lang = lang;
            state.settings.folder_by_trigger.insert(";banco".into(), "Condiciones generales y mantenimiento de la sede norte".into());
            for i in 0..30 {
                state.settings.folders.insert(format!("Zona {i}"));
            }
            let (mut cx, khipu, stage) = open(state, (wide, 600.0), 1.0, MainWindow::new);
            stage.settle(&mut cx);
            stage.keys(&mut cx, "ctrl-f");
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("offered-{lang:?}-{size}"));
            cx.update(|cx| khipu.change(cx, |model| {
                model.show_folder(Some("Condiciones generales y mantenimiento de la sede norte".into()));
                model.show_kind(Some(Kind::Plain));
                model.show_favorites(true);
            }));
            stage.keys(&mut cx, "escape");
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("tokens-{lang:?}-{size}"));
        }
    }
    // What was taken goes from its place to the field.
    let (mut cx, _khipu, stage) = whole(library("lib-field-film"), 1.0);
    stage.keys(&mut cx, "ctrl-f");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down right enter");
    save(&stage.film(&mut cx, [190.0, 90.0, 520.0, 290.0], 12, 4), "film-token");
}

/// What Narrator adds to the name of one of what is offered.
fn described(cx: &mut TestAppContext, stage: &Stage<MainWindow>, name: &str) -> String {
    let all = stage.told(cx).nodes;
    let one = all.iter().filter(|(_, node)| node.label() == Some(name)).find_map(|(_, node)| node.description());
    one.unwrap_or_default().to_owned()
}

/// Where what is called this is, in the window.
fn place(cx: &mut TestAppContext, stage: &Stage<MainWindow>, name: &str) -> [f32; 4] {
    stage.settle(cx);
    let scale = f64::from(stage.with(cx, |window, _| window.scale_factor()));
    let all = stage.told(cx).nodes;
    let at = all.iter().filter(|(_, node)| node.label().is_some_and(|label| label.split(',').next() == Some(name))).find_map(|(_, node)| node.bounds());
    let at = at.unwrap_or_else(|| panic!("{name} is not there"));
    [at.x0, at.y0, at.x1, at.y1].map(|side| (side / scale) as f32)
}

/// Stays on a folder until its icons are out.
fn stay_on(cx: &mut TestAppContext, stage: &Stage<MainWindow>, folder: &str) {
    let [left, top, _, bottom] = place(cx, stage, folder);
    stage.point_at(cx, left + 16.0, (top + bottom) / 2.0);
    stage.play(cx, Duration::from_millis(400));
    stage.settle(cx);
}

fn off(khipu: &Khipu, cx: &TestAppContext) -> usize {
    khipu.model.read_with(cx, |model, _| model.match_file.off.len())
}

const CLIENTES: [&str; 4] = ["Cambiar nombre", "Prefijo de carpeta", "Apagar carpeta", "Eliminar carpeta y sus 3 expansiones"];

/// They come out of the folder the pointer stays on, follow it to another, and stay while it is on them.
#[test]
fn a_folder_brings_out_its_icons() {
    let (mut cx, khipu, stage) = whole(library("bar-hover"), 1.0);
    stage.keys(&mut cx, "ctrl-f");
    let [left, top, right, _] = place(&mut cx, &stage, "Clientes");
    assert!(!says(&mut cx, &stage, CLIENTES[0]), "the first that is found is not one that was gone to");
    stage.point_at(&mut cx, left + 16.0, top + 10.0);
    stage.play(&mut cx, Duration::from_millis(60));
    assert!(!says(&mut cx, &stage, CLIENTES[0]), "it may be on its way to another");
    stay_on(&mut cx, &stage, "Clientes");
    let icons = CLIENTES.map(|name| place(&mut cx, &stage, name));
    assert!(icons.windows(2).all(|two| two[0][2] <= two[1][0] + 0.5), "in a row: {icons:?}");
    assert!((icons[0][0] - right).abs() < 8.0 && (icons[0][1] - top).abs() < 1.0, "joined to the folder: {right} {top} {icons:?}");

    // On them, whatever is behind, they stay.
    for [left, top, right, bottom] in icons {
        stage.point_at(&mut cx, (left + right) / 2.0, (top + bottom) / 2.0);
        stage.play(&mut cx, Duration::from_millis(400));
        assert!(says(&mut cx, &stage, CLIENTES[3]));
    }
    // Switched, they are still there, and say what the next press would do.
    pick(&mut cx, &stage, CLIENTES[2]);
    assert_eq!(off(&khipu, &cx), 4);
    assert!(described(&mut cx, &stage, "Clientes").contains("apagada"));
    pick(&mut cx, &stage, "Encender carpeta");
    assert_eq!(off(&khipu, &cx), 1, "the one that was off, in no folder, is as it was");

    stay_on(&mut cx, &stage, "Nueva carpeta");
    assert!(!says(&mut cx, &stage, CLIENTES[0]), "it has nothing to change");
    stay_on(&mut cx, &stage, "Sin carpeta");
    assert!(!says(&mut cx, &stage, CLIENTES[0]));
    // A right click does not wait.
    let [left, top, _, _] = place(&mut cx, &stage, "Reuniones");
    stage.press_with(&mut cx, MouseButton::Right, (left + 16.0, top + 10.0), 1, Default::default());
    stage.settle(&mut cx);
    assert!(says(&mut cx, &stage, "Eliminar carpeta y su expansión"));
    // Deleted without a question, and brought back whole.
    pick(&mut cx, &stage, "Eliminar carpeta y su expansión");
    let there = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| (model.settings.folder_of(";sala").map(str::to_owned), model.match_file.entries.len()));
    assert_eq!(there(&cx), (None, 11));
    cx.update(|cx| khipu.change(cx, |model| model.undo(true)));
    assert_eq!(there(&cx), (Some("Reuniones".to_owned()), 12));
}

/// All of it without the pointer: Tab goes into them from the arrows, and Esc back.
#[test]
fn the_icons_of_a_folder_go_by_keyboard() {
    let (mut cx, khipu, stage) = whole(library("bar-keys"), 1.0);
    stage.keys(&mut cx, "ctrl-f");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down tab");
    stage.settle(&mut cx);
    for name in CLIENTES {
        assert_eq!(stage.focused_name(&mut cx), name);
        stage.keys(&mut cx, "right");
    }
    assert_eq!(stage.focused_name(&mut cx), CLIENTES[3], "there is no more");
    stage.keys(&mut cx, "left space");
    assert_eq!(off(&khipu, &cx), 4);
    assert_eq!(stage.focused_name(&mut cx), "Encender carpeta");
    stage.keys(&mut cx, "space escape");
    assert_eq!(off(&khipu, &cx), 1);
    assert!(!offered(&mut cx, &stage).is_empty(), "back to the folders");
    stage.keys(&mut cx, "right f2");
    stage.settle(&mut cx);
    assert!(says(&mut cx, &stage, "Reuniones"), "asked for the one that was lit");
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, "Llamadas");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    let folder = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| model.settings.folder_of(";sala").map(str::to_owned));
    assert_eq!(folder(&cx).as_deref(), Some("Llamadas"));

    // Looked at, F2 is about it, from the field too.
    cx.update(|cx| khipu.change(cx, |model| model.show_folder(Some("Llamadas".into()))));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "f2 ctrl-a");
    stage.write(&mut cx, "Clientes");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!(folder(&cx).as_deref(), Some("Llamadas"), "the name is another's");
    save(&stage.shoot(&mut cx), "bar-name-taken");
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert_eq!(narrowed(&khipu, &cx).0.as_deref(), Some("Llamadas"), "Esc was the name's");

    cx.update(|cx| khipu.change(cx, |model| model.show_folder(None)));
    stage.settle(&mut cx);
    stage.keys(&mut cx, "ctrl-f");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down delete");
    stage.settle(&mut cx);
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.match_file.entries.len()), 9, "Clientes and its three");
}

/// It says what it would do as it is typed, does it when it is applied, and waits if it is not.
#[test]
fn a_new_prefix_is_applied_when_asked() {
    let mut state = sample("bar-prefix", &[":otra", ";hola", ";firma"]);
    state.settings.prefix = ";".to_owned();
    for trigger in [";hola", ";firma"] {
        state.settings.folder_by_trigger.insert(trigger.to_owned(), "Trabajo".to_owned());
    }
    let (mut cx, khipu, stage) = whole(state, 1.0);
    let triggers = |cx: &TestAppContext| khipu.model.read_with(cx, |model, _| model.match_file.entries.iter().map(|entry| entry.trigger_label()).collect::<Vec<_>>());
    stage.keys(&mut cx, "ctrl-f");
    stage.settle(&mut cx);
    stage.keys(&mut cx, "down tab right enter");
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "prefix-asked");
    assert!(stage.heard(&mut cx, "Aplicar").is_some_and(|button| button.is_disabled()), "nothing would change");
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, "a");
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "prefix-wrong");
    assert!(stage.heard(&mut cx, "Aplicar").is_some_and(|button| button.is_disabled()));
    stage.keys(&mut cx, "ctrl-a");
    stage.write(&mut cx, "::");
    save(&stage.film(&mut cx, [180.0, 120.0, 540.0, 400.0], 9, 3), "film-prefix");
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "prefix-right");
    assert!(stage.heard(&mut cx, "Aplicar  ·  2").is_some());
    assert_eq!(triggers(&cx), [":otra", ";hola", ";firma"], "not until it is applied");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!(triggers(&cx), [":otra", "::hola", "::firma"]);
}

const LONG: &str = "Condiciones generales y mantenimiento de la sede norte";

/// A folder with several, one with a long name and one with nothing in it.
fn folders(name: &str, lang: Lang) -> AppState {
    let mut state = library(name);
    state.settings.lang = lang;
    state.settings.folder_by_trigger.insert(";banco".into(), LONG.into());
    state.settings.folder_by_trigger.insert(";una-abreviatura-larguisima-de-las-que-no-caben-enteras".into(), LONG.into());
    for trigger in [";firma", ";hoy", ";fuera", ";dir", ";horario"] {
        state.settings.folder_by_trigger.insert(trigger.into(), "Clientes".into());
    }
    state.settings.folders.insert("Vacía".into());
    state
}

/// Long names, no room beside them, and the smallest window there is.
#[test]
fn the_icons_of_a_folder_in_every_language() {
    for lang in [Lang::Es, Lang::En, Lang::Fil, Lang::Hi] {
        for (size, wide) in [("small", 620.0), ("wide", 900.0)] {
            let (mut cx, _khipu, stage) = open(folders("bar-langs", lang), (wide, 540.0), 1.0, MainWindow::new);
            stage.settle(&mut cx);
            stage.keys(&mut cx, "ctrl-f");
            for folder in ["Clientes", LONG, "Vacía"] {
                stay_on(&mut cx, &stage, folder);
                save(&stage.shoot(&mut cx), &format!("bar-{lang:?}-{size}-{}", folder.split(' ').next().unwrap_or(folder)));
            }
            stay_on(&mut cx, &stage, "Clientes");
            stage.keys(&mut cx, "down tab right enter");
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("bar-{lang:?}-{size}-prefix"));
        }
    }
}

#[test]
fn the_icons_of_a_folder_in_every_theme_and_scale() {
    let (mut cx, _khipu, stage) = whole(folders("bar-themes", Lang::Es), 1.0);
    stage.keys(&mut cx, "ctrl-f");
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        stay_on(&mut cx, &stage, "Clientes");
        save(&stage.shoot(&mut cx), &format!("bar-{name}"));
    }
    for scale in SCALES {
        let (mut cx, _khipu, stage) = whole(folders("bar-scales", Lang::Es), scale);
        stage.keys(&mut cx, "ctrl-f");
        stage.settle(&mut cx);
        stage.keys(&mut cx, "down tab right");
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("bar-{}", (scale * 100.0) as u32));
    }
    let (mut cx, _khipu, stage) = whole(folders("bar-film", Lang::Es), 1.0);
    stage.keys(&mut cx, "ctrl-f");
    let [left, top, _, _] = place(&mut cx, &stage, "Clientes");
    stage.press_with(&mut cx, MouseButton::Right, (left + 16.0, top + 10.0), 1, Default::default());
    save(&stage.film(&mut cx, [190.0, 90.0, 520.0, 160.0], 12, 3), "film-bar");
}

#[test]
fn a_search_in_every_theme_scale_and_language() {
    let (mut cx, khipu, stage) = whole(library("lib-search"), 1.5);
    cx.update(|cx| khipu.change(cx, |model| model.search_for("sala")));
    for (theme, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for (look, compact, grid) in LOOKS {
            cx.update(|cx| khipu.change(cx, |model| model.set_list_view(compact, grid)));
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("list-search-{look}-{theme}"));
        }
    }
    for scale in SCALES {
        let (mut cx, khipu, stage) = whole(library("lib-search-scales"), scale);
        cx.update(|cx| khipu.change(cx, |model| model.search_for("zzz")));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("list-search-none-{scale}"));
    }
    for lang in [Lang::En, Lang::Fil, Lang::Hi] {
        let mut state = library("lib-search-langs");
        state.settings.lang = lang;
        state.search_for("a");
        let (mut cx, _khipu, stage) = open(state, (620.0, 540.0), 1.0, MainWindow::new);
        stage.settle(&mut cx);
        stage.wheel(&mut cx, 300.0, 400.0, ScrollDelta::Pixels(point(px(0.0), px(-4000.0))));
        stage.settle(&mut cx);
        save(&stage.shoot(&mut cx), &format!("list-search-{lang:?}"));
    }
}

/// The light of what was just saved is counted from when it is seen, not from when it was saved.
#[test]
fn what_was_saved_stays_lit_once_it_is_seen() {
    let (mut cx, khipu, stage) = alone(library("lib-lit"), 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.saved = Some(";vieja".into())));
    assert!(khipu.model.read_with(&cx, |model, _| model.saved.is_none()), "taken once");
    let lit = |cx: &TestAppContext| stage.view.read_with(cx, |library, _| library.flash.as_ref().map_or(0.0, |flash| flash.light.value()));
    cx.advance_clock(Duration::from_secs(5));
    assert_eq!(lit(&cx), 1.0);
    stage.play(&mut cx, Duration::from_millis(1200));
    assert_eq!(lit(&cx), 1.0);
    let place = stage.view.read_with(&cx, |library, _| library.shown.place_of(";vieja").map(|place| library.plan.place(place) + library.area.get().origin));
    let seen = stage.view.read_with(&cx, |library, _| library.area.get().view);
    assert!(place.is_some_and(|place| place.bottom() <= seen.bottom() - px(52.0)), "it is in sight, clear of the foot");
    stage.play(&mut cx, Duration::from_millis(1000));
    stage.settle(&mut cx);
    assert_eq!(lit(&cx), 0.0);
}

/// Two thousand are no more work than ten: only what is in sight is made.
#[test]
fn two_thousand_are_as_quick_as_ten() {
    let triggers: Vec<String> = (0..2000).map(|i| format!(";t{i}")).collect();
    let names: Vec<&str> = triggers.iter().map(String::as_str).collect();
    let (mut cx, khipu, stage) = alone({
        let mut state = sample("lib-many", &names);
        state.settings.grid_view = false;
        state
    }, 1.0);
    let frame = |cx: &mut TestAppContext| {
        let from = std::time::Instant::now();
        for _ in 0..20 {
            stage.view.update(cx, |_, cx| cx.notify());
            stage.draw(cx);
        }
        from.elapsed() / 20
    };
    let many = frame(&mut cx);
    let heard = stage.told(&mut cx).nodes.iter().filter(|(_, node)| node.role() == Role::ListBoxOption).count();
    assert!((6..12).contains(&heard), "{heard} rows are made");
    let from = std::time::Instant::now();
    stage.keys(&mut cx, "end");
    cx.update(|cx| khipu.change(cx, |model| {
        let list = model.list();
        model.start_picking();
        model.select_all(&list, &list.all);
        model.delete_selected();
    }));
    stage.settle(&mut cx);
    eprintln!("2000: {many:?} a frame, {:?} to delete them all", from.elapsed());
    assert_eq!(khipu.model.read_with(&cx, |model, _| model.match_file.entries.len()), 0);
}

/// The box counts from where it was started, ticks what it touches, and puts the boxes only when it
/// is let go of.
#[test]
fn a_box_chooses_what_it_touches() {
    let mut state = library("lib-box");
    state.settings.grid_view = true;
    let (mut cx, khipu, stage) = whole(state, 1.0);
    // Between the first card and the second, down to the second line.
    let (x, y) = (306.0, 176.0);
    stage.press(&mut cx, x, y);
    stage.drag(&mut cx, x + 30.0, y + 120.0);
    assert_eq!(ticked(&khipu, &cx), [";hoy", ";seguimiento"]);
    save(&stage.shoot(&mut cx), "marquee");
    stage.drag(&mut cx, x - 30.0, y + 20.0);
    assert_eq!(ticked(&khipu, &cx), [";firma"], "it can turn round");
    assert!(!khipu.model.read_with(&cx, |model, _| model.picking));
    stage.let_go(&mut cx, x - 30.0, y + 20.0);
    assert!(khipu.model.read_with(&cx, |model, _| model.picking));
    stage.settle(&mut cx);
    // Taken back halfway.
    stage.press(&mut cx, x, y);
    stage.drag(&mut cx, x + 30.0, y + 120.0);
    stage.keys(&mut cx, "escape");
    assert_eq!(ticked(&khipu, &cx), Vec::<String>::new());
}

/// Letting go on another row asks for the name of a folder for the two.
#[test]
fn an_expansion_let_go_on_another_makes_a_folder() {
    let (mut cx, khipu, stage) = whole(library("lib-pair"), 1.0);
    let (x, y) = (300.0, 176.0);
    stage.press(&mut cx, x, y);
    stage.drag(&mut cx, x + 20.0, y + 30.0);
    stage.drag(&mut cx, x + 10.0, y + 136.0);
    stage.play(&mut cx, Duration::from_millis(400));
    save(&stage.shoot(&mut cx), "over-a-row");
    stage.let_go(&mut cx, x + 10.0, y + 136.0);
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "pairing");
    stage.write(&mut cx, "clientes");
    stage.keys(&mut cx, "enter");
    let folders = khipu.model.read_with(&cx, |model, _| [";firma", ";pedido"].map(|trigger| model.settings.folder_of(trigger).map(str::to_owned)));
    assert_eq!(folders, [Some("Clientes".into()), Some("Clientes".into())], "a name there is already means that folder");
    assert_eq!(view(&khipu, &cx), "list", "Enter was the box's");
    stage.settle(&mut cx);
    assert!(khipu.model.read_with(&cx, |model, _| model.can_undo()));
}

/// The box is told of it in the middle of a frame: with animations off, nobody asks for
/// another but the box itself.
#[test]
fn a_name_that_is_left_closes_its_box_by_itself() {
    let (mut cx, _, stage) = whole(library("lib-pair-left"), 1.0);
    cx.update(|cx| cx.set_reduce_motion(true));
    let (x, y) = (300.0, 176.0);
    stage.press(&mut cx, x, y);
    stage.drag(&mut cx, x + 20.0, y + 30.0);
    stage.drag(&mut cx, x + 10.0, y + 136.0);
    stage.play(&mut cx, Duration::from_millis(400));
    stage.let_go(&mut cx, x + 10.0, y + 136.0);
    stage.settle(&mut cx);
    cx.simulate_keystrokes(stage.window, "tab");
    stage.settle(&mut cx);
    let left = stage.shoot(&mut cx);
    stage.draw(&mut cx);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == left, "it was waiting for somebody to move");
}

/// What can be open over the list, in light and dark.
#[test]
fn everything_that_opens() {
    let themes = themes();
    for (theme, palette) in [themes[0], themes[1], themes[4]] {
        let (mut cx, khipu, stage) = whole(library("lib-open"), 1.5);
        cx.update(|cx| put_on(palette, cx));
        let shoot = |cx: &mut TestAppContext, name: &str| {
            stage.settle(cx);
            save(&stage.shoot(cx), &format!("{name}-{theme}"));
        };
        stage.keys(&mut cx, "tab tab tab tab down down");
        shoot(&mut cx, "current");
        stage.keys(&mut cx, "shift-f10");
        shoot(&mut cx, "menu");
        // Mover, in the first line.
        stage.keys(&mut cx, "right enter");
        shoot(&mut cx, "move");
        assert!(khipu.model.read_with(&cx, |model, _| model.moving.is_some()));
        stage.write(&mut cx, "re");
        shoot(&mut cx, "move-narrowed");
        stage.keys(&mut cx, "down enter");
        shoot(&mut cx, "moved");
        assert_eq!(khipu.model.read_with(&cx, |model, _| model.settings.folder_of(";hoy").map(str::to_owned)), Some("re".into()), "it was made");

        stage.keys(&mut cx, "shift-f10 down down enter");
        stage.settle(&mut cx);
        stage.write(&mut cx, "dir");
        shoot(&mut cx, "trigger-taken");
        stage.keys(&mut cx, "enter");
        stage.write(&mut cx, "ección");
        stage.keys(&mut cx, "enter");
        stage.settle(&mut cx);
        assert_eq!(current(&khipu, &cx), Some(";dirección".into()), "the mark goes on with it");

        stage.press_with(&mut cx, MouseButton::Right, (400.0, 380.0), 1, Modifiers::none());
        shoot(&mut cx, "menu-pointer");
        stage.keys(&mut cx, "escape");
        assert!(!stage.told(&mut cx).nodes.iter().any(|(_, node)| node.label() == Some("Apagar")) || cx.run_frame());
        stage.settle(&mut cx);
        stage.keys(&mut cx, "ctrl-a");
        shoot(&mut cx, "picking");
        stage.point_at(&mut cx, 760.0, 68.0);
        stage.keys(&mut cx, "escape");
        stage.click(&mut cx, 860.0, 68.0);
        shoot(&mut cx, "more");
        stage.keys(&mut cx, "escape");
        stage.click(&mut cx, 450.0, 120.0);
        shoot(&mut cx, "field");
        stage.keys(&mut cx, "down right");
        shoot(&mut cx, "field-walked");
        pick(&mut cx, &stage, "Nueva carpeta");
        stage.write(&mut cx, "Clientes");
        shoot(&mut cx, "folder-taken");
        stage.write(&mut cx, " nuevos");
        stage.keys(&mut cx, "enter");
        shoot(&mut cx, "folder-empty");
        assert_eq!(khipu.model.read_with(&cx, |model, _| model.folder.clone()), Some("Clientes nuevos".into()));
    }
}

/// Strips of what moves.
#[test]
fn what_moves() {
    let part = [0.0, 150.0, 900.0, 450.0];
    let (mut cx, _khipu, stage) = open(library("lib-first"), WINDOW, 1.0, MainWindow::new);
    save(&stage.film(&mut cx, part, 12, 4), "film-entrance");

    let (mut cx, khipu, stage) = whole(library("lib-star"), 1.0);
    cx.update(|cx| khipu.change(cx, |model| model.set_favorite(";fuera", true)));
    save(&stage.film(&mut cx, part, 12, 4), "film-star");
    cx.update(|cx| khipu.change(cx, |model| {
        model.set_selection([";hoy".to_owned(), ";pedido".to_owned()].into());
        model.delete_selected();
    }));
    save(&stage.film(&mut cx, part, 12, 4), "film-delete");
    cx.update(|cx| khipu.change(cx, |model| model.undo(true)));
    save(&stage.film(&mut cx, part, 12, 4), "film-undo");

    cx.update(|cx| khipu.change(cx, |model| {
        model.start_picking();
        model.set_selection([";hoy", ";pedido", ";gracias", ";fuera"].map(str::to_owned).into());
    }));
    stage.settle(&mut cx);
    stage.press(&mut cx, 300.0, 254.0);
    stage.drag(&mut cx, 320.0, 274.0);
    stage.drag(&mut cx, 400.0, 420.0);
    save(&stage.film(&mut cx, part, 16, 4), "film-grab");
    stage.let_go(&mut cx, 300.0, 590.0);
    save(&stage.film(&mut cx, part, 16, 4), "film-home");
    stage.settle(&mut cx);
}

/// With Windows' animations off, everything is where it goes in the next frame.
#[test]
fn without_animations_all_is_in_its_place() {
    let (mut cx, khipu, stage) = whole(library("lib-still"), 1.0);
    cx.update(|cx| cx.set_reduce_motion(true));
    let still = |cx: &mut TestAppContext, why: &str| {
        stage.draw(cx);
        let first = stage.shoot(cx);
        stage.play(cx, Duration::from_secs(1));
        let last = stage.shoot(cx);
        // All but the scrollbar, which goes by itself.
        let apart: Vec<_> = first.enumerate_pixels().filter(|(x, y, pixel)| *x < 880 && *pixel != last.get_pixel(*x, *y)).map(|(x, y, _)| (x, y)).collect();
        assert!(apart.is_empty(), "{why}: {} from {:?} to {:?}", apart.len(), apart.first(), apart.last());
    };
    cx.update(|cx| khipu.change(cx, |model| model.set_favorite(";fuera", true)));
    still(&mut cx, "a star");
    cx.update(|cx| khipu.change(cx, |model| model.start_picking()));
    still(&mut cx, "the boxes");
    stage.press(&mut cx, 300.0, 254.0);
    stage.drag(&mut cx, 400.0, 420.0);
    still(&mut cx, "in the hand");
    stage.let_go(&mut cx, 300.0, 590.0);
    still(&mut cx, "back in its place");
}

/// A row turns round wherever it is, and never jumps.
#[test]
fn a_trip_turns_round_midway() {
    let (mut cx, khipu, stage) = alone(library("lib-turn"), 1.0);
    let lowest = |cx: &mut TestAppContext| {
        let image = stage.shoot(cx);
        // The ink of the triggers and of nothing else: where the rows are.
        (0..image.height()).filter(|y| (24..200).any(|x| image.get_pixel(x, *y).0[0] < 60)).map(|y| y as i32).collect::<Vec<_>>()
    };
    let start = lowest(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.set_favorite(";fuera", true)));
    stage.play(&mut cx, Duration::from_millis(100));
    let midway = lowest(&mut cx);
    assert_ne!(midway, start);
    cx.update(|cx| khipu.change(cx, |model| model.set_favorite(";fuera", false)));
    stage.draw(&mut cx);
    let top = |rows: &[i32]| rows.iter().copied().filter(|y| *y > 240).min().unwrap_or(0);
    assert!((top(&lowest(&mut cx)) - top(&midway)).abs() < 12, "from where it was");
    stage.settle(&mut cx);
    assert_eq!(lowest(&mut cx), start);
}

/// Each folder keeps the place where it was left.
#[test]
fn a_folder_is_found_as_it_was_left() {
    let names: Vec<String> = (0..60).map(|i| format!(";a{i:02}")).collect();
    let mut state = sample("lib-place", &names.iter().map(String::as_str).collect::<Vec<_>>());
    state.settings.grid_view = false;
    state.settings.folder_by_trigger.insert(";a03".into(), "Clientes".into());
    let (mut cx, khipu, stage) = alone(state, 1.0);
    let top = |cx: &TestAppContext| stage.view.read_with(cx, |library, _| library.area.get().origin.y);
    let start = top(&cx);
    stage.wheel(&mut cx, 400.0, 300.0, ScrollDelta::Lines(point(0.0, -9.0)));
    stage.settle(&mut cx);
    let left = top(&cx);
    assert!(left < start);
    for folder in [Some("Clientes".to_owned()), None] {
        cx.update(|cx| khipu.change(cx, |model| model.show_folder(folder.clone())));
        stage.settle(&mut cx);
        assert_eq!(top(&cx), if folder.is_some() { start } else { left });
    }
}

/// What there is to see when there is nothing, and with text held over the window.
#[test]
fn with_nothing_to_show() {
    let themes = themes();
    for (theme, palette) in [themes[0], themes[1], themes[4]] {
        let (mut cx, khipu, stage) = whole(sample("lib-none", &[]), 1.5);
        cx.update(|cx| put_on(palette, cx));
        let shoot = |cx: &mut TestAppContext, name: &str| {
            stage.settle(cx);
            save(&stage.shoot(cx), &format!("{name}-{theme}"));
        };
        shoot(&mut cx, "empty");
        cx.update(|cx| khipu.change(cx, |model| model.text_over = true));
        shoot(&mut cx, "empty-text-over");
        let (mut cx, khipu, stage) = whole(library("lib-nothing"), 1.5);
        cx.update(|cx| put_on(palette, cx));
        let shoot = |cx: &mut TestAppContext, name: &str| {
            stage.settle(cx);
            save(&stage.shoot(cx), &format!("{name}-{theme}"));
        };
        cx.update(|cx| khipu.change(cx, |model| model.text_over = true));
        shoot(&mut cx, "text-over");
        cx.update(|cx| {
            khipu.change(cx, |model| {
                model.text_over = false;
                model.watch.failed = true;
            })
        });
        shoot(&mut cx, "stopped");
        stage.tab_to(&mut cx, "Buscar expansiones");
        stage.write(&mut cx, "gra");
        shoot(&mut cx, "found");
        stage.write(&mut cx, "zzz");
        shoot(&mut cx, "found-none");
    }
}

/// The window closes, or an expansion begun in the launcher takes the place of the list, with a name
/// half written: it is there when the list is back.
#[test]
fn a_name_half_written_waits_for_the_list() {
    let (mut cx, khipu, stage) = whole(library("lib-name-kept"), 1.0);
    stage.keys(&mut cx, "tab tab tab tab down down shift-f10 down down enter");
    stage.settle(&mut cx);
    let trigger = current(&khipu, &cx).unwrap_or_default();
    stage.write(&mut cx, "medio");
    let typed = |cx: &mut TestAppContext, stage: &Stage<MainWindow>| {
        stage.settle(cx);
        stage.focused(cx).and_then(|node| node.value().map(str::to_owned)).filter(|value| value.ends_with("medio"))
    };
    let before = typed(&mut cx, &stage);
    assert!(before.is_some());

    stage.with(&mut cx, |window, _| window.remove_window());
    cx.run_until_parked();
    let own = khipu.clone();
    let stage = Stage::open(&mut cx, WINDOW, 1.0, move |window, cx| MainWindow::new(&own, window, cx));
    assert_eq!(typed(&mut cx, &stage), before, "the window opened again");
    cx.update(|cx| khipu.change(cx, |model| model.start_from_trigger(None, ";nueva")));
    stage.settle(&mut cx);
    cx.update(|cx| khipu.change(cx, |model| model.view = View::List));
    assert_eq!(typed(&mut cx, &stage), before, "and the page is the list's again");

    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_ne!(current(&khipu, &cx), Some(trigger), "what it names is still what it was about");
    assert!(khipu.memory.library.read_with(&cx, |memory, _| memory.naming.is_none()));
}
