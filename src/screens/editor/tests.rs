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
use crate::app::search::New;
use crate::screens::main_window::MainWindow;
use crate::screens::shots;
use crate::yaml::form::{self, FieldKind, FormField};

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
        FormField { name: "día".into(), kind: FieldKind::Choice, default: String::new(), options: ["lunes", "martes", "miércoles"].map(String::from).into() },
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
    let cx = khipu_kit::studio::app();
    let width = crate::display::DEFAULT_SIZE.width;
    let (form, beside) = cx.read(|cx| columns(width - page_margin(width) * 2.0, cx));
    assert!(beside.is_some() && form >= FORM_LEAST);
    assert!(cx.read(|cx| columns(crate::display::MIN_SIZE.width, cx)).1.is_none(), "the smallest has none");
}

impl Open {
    /// The middle of what Narrator calls `name`, in the window.
    fn middle_of(&mut self, name: &str) -> (f32, f32) {
        let scale = self.stage.with(&mut self.cx, |window, _| f64::from(window.scale_factor()));
        let node = self.stage.heard(&mut self.cx, name).unwrap_or_else(|| panic!("nothing is called «{name}»"));
        let place = node.bounds().unwrap_or_else(|| panic!("«{name}» is nowhere"));
        (((place.x0 + place.x1) / 2.0 / scale) as f32, ((place.y0 + place.y1) / 2.0 / scale) as f32)
    }

    fn press(&mut self, name: &str) {
        let (x, y) = self.middle_of(name);
        self.click(x, y);
    }

    fn point_at(&mut self, (x, y): (f32, f32)) {
        self.stage.point_at(&mut self.cx, x, y);
        self.stage.settle(&mut self.cx);
    }

    fn carry(&mut self, from: (f32, f32), to: (f32, f32), shot: Option<&str>) {
        self.stage.press(&mut self.cx, from.0, from.1);
        for step in 1..=4 {
            let share = step as f32 / 4.0;
            self.stage.drag(&mut self.cx, from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
        }
        self.stage.settle(&mut self.cx);
        if let Some(name) = shot {
            self.shoot(name);
        }
        self.stage.let_go(&mut self.cx, to.0, to.1);
        self.stage.settle(&mut self.cx);
    }

    fn is_heard(&mut self, name: &str) -> bool {
        self.stage.heard(&mut self.cx, name).is_some()
    }

    fn described(&mut self, name: &str) -> String {
        let node = self.stage.heard(&mut self.cx, name).unwrap_or_else(|| panic!("nothing is called «{name}»"));
        node.description().unwrap_or_default().to_owned()
    }
}

#[test]
fn the_bubbles_of_the_text() {
    let mut page = open(DEFAULT, 1.0, full);
    page.click(146.0, 248.0);
    page.shoot("question");
    page.keys("escape");
    page.click(168.0, 288.0);
    page.shoot("options");
    page.keys("escape");
    page.click(346.0, 288.0);
    page.shoot("date");
    page.press("Personalizado");
    page.shoot("blocks-empty");
    // The preview has a «Día» too: the question.
    let (x, y) = page.middle_of("Hora (local)");
    page.click(x - 74.0, y);
    for piece in ["/", "Mes (nombre)", "Año"] {
        page.press(piece);
    }
    page.shoot("blocks");
    assert_eq!(page.draft().date.custom_format, "%d/%B%Y");
    assert!(page.is_heard("Idioma del mes"));

    // Carried past the month, and from the pieces to the front.
    let (from, to) = (page.middle_of("Quitar Día"), page.middle_of("Quitar Mes (nombre)"));
    page.carry((from.0 - 34.0, from.1), (to.0 + 6.0, to.1), Some("carried"));
    assert_eq!(page.draft().date.custom_format, "/%B%d%Y");
    let (piece, first) = (page.middle_of("Minutos"), page.middle_of("Quitar /"));
    page.carry(piece, (first.0 - 40.0, first.1), None);
    assert_eq!(page.draft().date.custom_format, "%M/%B%d%Y");
    // Let go outside of it, nothing changes.
    let piece = page.middle_of("Año");
    page.carry(piece, (1100.0, 600.0), None);
    assert_eq!(page.draft().date.custom_format, "%M/%B%d%Y");

    // With the keyboard, from the last to the first, and on to the pieces.
    page.stage.tab_to(&mut page.cx, "Quitar Año");
    for _ in 0..5 {
        page.keys("enter");
    }
    assert_eq!(page.draft().date.custom_format, "");
    assert_eq!(page.focused(), "Año");
    page.keys("enter");
    assert_eq!(page.draft().date.custom_format, "%Y");
}

/// A format that blocks cannot show is a text, and stays one while it is being written.
#[test]
fn a_format_is_text_until_it_is_left() {
    let mut page = open(DEFAULT, 1.0, |state| {
        full(state);
        let View::Edit(draft) = &mut state.view else { return };
        draft.date.choose(None);
        draft.date.custom_format = "%A".into();
    });
    page.click(346.0, 288.0);
    page.shoot("advanced");
    let name = page.draft().date.name;
    assert_eq!(name, "fecha");
    page.press(crate::i18n::Lang::Es.strings().format_label);
    page.keys("ctrl-a");
    page.write("%d-%m");
    assert_eq!(page.draft().date.custom_format, "%d-%m");
    assert!(!page.is_heard("Minutos"), "somebody is writing");
    page.keys("tab");
    assert!(page.is_heard("Minutos"));
}

#[test]
fn what_is_typed_is_what_is_saved() {
    let mut page = open(DEFAULT, 1.0, |state| state.start_creating(None));
    assert_eq!(page.focused(), "Activador");
    page.write("hola");
    page.shoot("taken");
    page.keys("ctrl-s");
    assert!(page.is_open(), "there is one already");
    page.write("s");
    page.shoot("shadowed");
    page.keys("enter");
    assert_eq!(page.focused(), "Texto");
    page.write("Hola a todos");
    assert_eq!(page.draft().replace, "Hola a todos");
    page.press("Guardar");
    assert!(!page.is_open());
    let saved = page.khipu.model.read_with(&page.cx, |model, _| model.match_file.entries.len());
    assert_eq!(saved, 3);
}

#[test]
fn the_keyboard_goes_to_what_is_missing() {
    assert_eq!(open(DEFAULT, 1.0, |state| state.start_creating(None)).focused(), "Activador");
    assert_eq!(open(DEFAULT, 1.0, |state| state.start_from_trigger(None, ";nueva")).focused(), "Texto");
    let mut named = open(DEFAULT, 1.0, |state| state.start_from_trigger(None, New { trigger: ";aviso".into(), name: Some("Aviso de entrega".into()) }));
    assert_eq!(named.focused(), "Texto");
    named.khipu.model.read_with(&named.cx, |state, _| assert!(matches!(&state.view, View::Edit(edit) if edit.name == "Aviso de entrega")));
    named.shoot("from-words");
    assert_eq!(open(DEFAULT, 1.0, |state| state.start_from_text(None, "Un saludo muy cordial.")).focused(), "Activador");
    let mut page = open(DEFAULT, 1.0, |state| state.start_editing(";hola"));
    assert_ne!(page.focused(), "Activador");
    page.keys("escape");
    assert!(!page.is_open(), "nothing was changed");
}

/// From selected words to a question that has a name, and back with undo.
#[test]
fn selected_words_become_a_question() {
    let mut page = open(DEFAULT, 1.0, |state| state.start_from_trigger(None, ";nueva"));
    page.write("Nos vemos el lunes");
    page.keys("ctrl-shift-left");
    page.shoot("selected");
    page.press("Preguntar esto");
    page.shoot("asked");
    assert_eq!(page.focused(), "Qué preguntar");
    let asked = page.draft();
    assert!(asked.replace.starts_with("Nos vemos el [[") && asked.replace.ends_with("]]"), "{}", asked.replace);
    assert_eq!(asked.fields[0].default, "lunes");
    page.write("cuándo");
    assert_eq!(page.draft().replace, "Nos vemos el [[cuándo]]");
    assert_eq!(page.draft().fields.iter().find(|field| field.name == "cuándo").map(|field| field.default.as_str()), Some("lunes"));
    page.keys("enter");
    assert_eq!(page.focused(), "Texto");
    page.keys("ctrl-z");
    let back = page.draft();
    let name = form::names(&back.replace).into_iter().next();
    assert!(name.is_some_and(|name| back.fields.iter().any(|field| field.name == name && field.default == "lunes")), "{back:?}");
}

/// What no question can be called stays in the box until the keyboard leaves it.
#[test]
fn a_question_is_never_left_without_a_name() {
    let mut page = open(DEFAULT, 1.0, full);
    page.click(146.0, 248.0);
    page.press("Qué preguntar");
    page.keys("ctrl-a backspace");
    assert!(page.draft().replace.contains("[[nombre]]"));
    page.keys("tab");
    let named = page.stage.heard(&mut page.cx, "Qué preguntar").and_then(|node| node.value().map(str::to_owned));
    assert_eq!(named.as_deref(), Some("nombre"));
}

#[test]
fn a_pill_opens_and_closes_its_bubble_and_another_takes_over() {
    let mut page = open(DEFAULT, 1.0, full);
    page.click(168.0, 288.0);
    assert!(page.is_heard("Opción 1"));
    page.click(168.0, 288.0);
    assert!(!page.is_heard("Opción 1"), "pressed again");
    page.click(168.0, 288.0);
    page.click(146.0, 248.0);
    assert!(page.is_heard("Respuesta inicial (opcional)"), "straight to the other");
    // Saving does not wait for it to close.
    page.keys("ctrl-s");
    assert!(!page.is_open());
}

#[test]
fn options_come_and_go() {
    let mut page = open(DEFAULT, 1.0, full);
    let options = |page: &Open| page.draft().fields.iter().find(|field| field.name == "día").map(|field| field.options.clone()).unwrap_or_default();
    page.click(168.0, 288.0);
    page.press("Opción 1");
    page.keys("enter");
    assert_eq!(page.focused(), "Opción 2");
    page.write("domingo");
    assert_eq!(options(&page), ["lunes", "domingo", "martes", "miércoles"]);
    page.press("Añadir opción");
    page.write("jueves");
    assert_eq!(options(&page).last().map(String::as_str), Some("jueves"));
    for _ in 0..4 {
        page.press("Quitar opción");
    }
    assert_eq!(options(&page), ["jueves"]);
    page.press("Quitar opción");
    assert_eq!(options(&page), ["jueves"], "the last one stays");
    page.press("Opción 1");
    page.keys("ctrl-a backspace");
    page.shoot("no-options");
    page.keys("ctrl-s");
    assert!(page.is_open(), "a list with nothing in it cannot be saved");
    page.press("Respuesta escrita");
    page.keys("ctrl-s");
    assert!(!page.is_open());
}

/// The preview's own answers: the next of a list, or a box to write another in.
#[test]
fn an_answer_is_tried_in_the_preview() {
    let mut page = open(DEFAULT, 1.0, full);
    page.press("Día");
    page.point_at((1040.0, 240.0));
    page.shoot("tried");
    assert_eq!(page.described("Día"), "martes");
    page.press("Hora");
    page.write("16:00");
    page.shoot("trying");
    assert_eq!(page.described("Hora"), "16:00");
    page.press("Hora");
    assert_eq!(page.described("Hora"), "16:00");
    page.press("Hora");
    page.keys("enter");
    assert_eq!(page.focused(), "Hora", "back to the answer");
    page.keys("space");
    page.keys("escape");
    assert!(page.is_open());
    assert_eq!(page.draft().fields.iter().find(|field| field.name == "hora").map(|field| field.default.as_str()), Some("10:30"), "nothing tried is kept");
}

#[test]
fn the_folder_is_a_guess_until_it_is_picked() {
    let mut page = open(DEFAULT, 1.0, |state| {
        state.settings.folder_by_trigger.insert(";hola".into(), "Saludos".into());
        state.start_creating(None);
    });
    page.write("holas");
    page.shoot("guessed");
    assert_eq!(page.draft().folder.as_deref(), Some("Saludos"));
    page.press("Saludos");
    page.shoot("folders");
    page.press("Nueva carpeta");
    page.shoot("new-folder");
    page.write("Medio");
    page.keys("escape");
    assert!(!page.draft().choosing_new_folder && page.draft().new_folder_input.is_empty(), "forgotten with the menu");
    page.press("Saludos");
    page.press("Nueva carpeta");
    page.write("Clientes");
    page.keys("enter");
    assert_eq!(page.draft().folder.as_deref(), Some("Clientes"));
    page.press("Clientes");
    page.press("Sin carpeta");
    assert_eq!(page.draft().folder, None);
    page.shoot("no-folder");
}

#[test]
fn leaving_asks_only_if_something_would_be_lost() {
    let mut page = open(DEFAULT, 1.0, |state| state.start_editing(";hola"));
    page.press("Activador");
    page.write("x");
    page.keys("escape");
    page.shoot("discard");
    assert!(page.is_heard("Descartar"));
    page.keys("escape");
    assert!(page.is_open() && !page.is_heard("Descartar"));
    page.press("Cancelar");
    page.keys("enter");
    assert!(page.is_open());
    page.press("Cancelar");
    page.press("Descartar");
    assert!(!page.is_open());

    let mut page = open(DEFAULT, 1.0, |state| state.start_editing(";hola"));
    page.press("Eliminar");
    assert!(!page.is_open());
    assert_eq!(page.khipu.model.read_with(&page.cx, |model, _| model.match_file.entries.len()), 1);
}

/// Tab goes through all there is in order, and everything has a name.
#[test]
fn all_of_it_is_reached_with_the_keyboard() {
    let mut page = open(DEFAULT, 1.0, full);
    let mut names = vec![page.focused()];
    loop {
        page.keys("tab");
        let name = page.focused();
        assert!(!name.is_empty(), "after {:?}", names.last());
        if name == names[0] || names.len() > 40 {
            break;
        }
        names.push(name);
    }
    let expected = ["Activador", "Texto", "Pregunta", "Fecha", "Nombre", "Día", "Hora"];
    assert_eq!(names[..expected.len()], expected);
    for name in ["Cancelar", "Guardar", "Prefijo"] {
        assert!(names.iter().any(|named| named.starts_with(name)), "{name} is not in {names:?}");
    }
}

/// The page at the size it opens with the first time, and what is in it, in one picture each.
#[test]
fn the_page_at_other_sizes() {
    for scale in SCALES {
        let shot = open((900.0, 600.0), scale, full).shoot(&format!("scale-{scale}"));
        // The parts where faces and icons share a line, enlarged.
        for (name, [x, y, w, h]) in [("first", [0.0, 90.0, 300.0, 170.0]), ("preview", [570.0, 90.0, 320.0, 170.0]), ("foot", [0.0, 520.0, 320.0, 80.0])] {
            let [x, y, w, h] = [x, y, w, h].map(|side: f32| (side * scale) as u32);
            let part = image::imageops::crop_imm(&shot, x, y, w, h).to_image();
            let large = image::imageops::resize(&part, w * 3, h * 3, image::imageops::FilterType::Nearest);
            save(&large, &format!("large-{name}-{scale}"));
        }
    }
    open((620.0, 540.0), 1.0, |state| {
        full(state);
        state.settings.lang = Lang::Fil;
    })
    .shoot("smallest");
    for lang in [Lang::En, Lang::Fil, Lang::Hi] {
        let mut page = open(DEFAULT, 1.0, |state| {
            full(state);
            state.settings.lang = lang;
        });
        page.shoot(&format!("{lang:?}"));
        page.click(346.0, 288.0);
        page.keys("up");
        page.shoot(&format!("date-{lang:?}"));
    }
    open(DEFAULT, 1.0, |state| state.start_creating(None)).shoot("new");
    open(DEFAULT, 1.0, |state| state.start_editing(";hola")).shoot("editing");
}

#[test]
fn the_page_in_every_theme_and_language() {
    let mut page = open(DEFAULT, 1.0, full);
    page.click(346.0, 288.0);
    page.press("Personalizado");
    page.press("Hora (UTC)");
    let bubble = |page: &mut Open| page.click(346.0, 288.0);
    for (name, palette) in themes() {
        page.cx.update(|cx| put_on(palette, cx));
        page.stage.settle(&mut page.cx);
        page.shoot(&format!("blocks-{name}"));
        bubble(&mut page);
        page.click(700.0, 600.0);
        page.shoot(name);
        bubble(&mut page);
    }
}

/// Frame by frame: a bubble, a problem, the folder out of its icon, and an option.
#[test]
fn what_moves_moves_cleanly() {
    let film = |page: &mut Open, name: &str, area| {
        let strip = page.stage.film(&mut page.cx, area, 16, 4);
        save(&strip, &format!("film-{name}"));
        page.stage.settle(&mut page.cx);
    };
    let mut page = open(DEFAULT, 1.0, |state| {
        state.settings.folder_by_trigger.insert(";hola".into(), "Saludos".into());
        state.start_creating(None);
    });
    page.stage.write(&mut page.cx, "hola");
    film(&mut page, "problem", [20.0, 90.0, 420.0, 240.0]);
    page.stage.write(&mut page.cx, "s");
    film(&mut page, "shadow", [20.0, 90.0, 420.0, 240.0]);
    page.stage.keys(&mut page.cx, "ctrl-a");
    page.stage.write(&mut page.cx, "x");
    film(&mut page, "folder", [20.0, 780.0, 300.0, 44.0]);

    let mut page = open(DEFAULT, 1.0, full);
    page.stage.click(&mut page.cx, 168.0, 288.0);
    page.keys("escape");
    page.stage.press(&mut page.cx, 168.0, 288.0);
    page.stage.let_go(&mut page.cx, 168.0, 288.0);
    film(&mut page, "bubble", [60.0, 230.0, 420.0, 370.0]);
    let (x, y) = page.middle_of("Añadir opción");
    page.stage.press(&mut page.cx, x, y);
    page.stage.let_go(&mut page.cx, x, y);
    film(&mut page, "option", [60.0, 230.0, 420.0, 400.0]);
}

/// Everything is where it ends at once, and nothing asks for another frame.
#[test]
fn nothing_moves_with_animations_off() {
    let mut page = open(DEFAULT, 1.0, |state| state.start_creating(None));
    page.cx.update(|cx| cx.set_reduce_motion(true));
    page.stage.settle(&mut page.cx);
    page.stage.write(&mut page.cx, "hola");
    assert!(page.stage.settle(&mut page.cx) <= FRAME * 2);
}

/// A long text has the page scroll, and the preview by itself: always whole lines of it.
#[test]
fn a_long_text_stays_in_its_place() {
    let long = |state: &mut AppState| {
        full(state);
        let View::Edit(draft) = &mut state.view else { return };
        draft.replace = (1..60).map(|line| format!("Línea {line} del texto\n")).collect::<String>() + TEXT;
    };
    open((1240.0, 700.0), 1.0, long).shoot("long");
    let mut page = open((700.0, 700.0), 1.0, full);
    page.stage.wheel(&mut page.cx, 300.0, 300.0, gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-600.0))));
    page.stage.settle(&mut page.cx);
    page.shoot("inline");
    let mut page = open(DEFAULT, 1.0, full);
    page.cx.update(|cx| Theme { text_scale: 0.9, ..Theme::of(cx) }.install(cx));
    page.stage.settle(&mut page.cx);
    page.shoot("small-text");
}

/// The window may be closed and opened again halfway: what was written and what was tried are there.
#[test]
fn a_draft_outlives_its_window() {
    let mut page = open(DEFAULT, 1.0, |state| state.start_from_trigger(None, ";nueva"));
    page.press("Ver un ejemplo");
    page.shoot("example");
    let written = page.draft();
    assert!(!form::names(&written.replace).is_empty());
    let khipu = page.khipu.clone();
    page.stage = Stage::open(&mut page.cx, DEFAULT, 1.0, move |window, cx| MainWindow::new(&khipu, window, cx));
    page.stage.settle(&mut page.cx);
    assert_eq!(page.draft(), written);
    page.keys("escape");
    assert!(page.is_heard("Descartar"), "it still has something to lose");
}

#[test]
fn the_menu_of_the_text_asks_too() {
    let mut page = open(DEFAULT, 1.0, |state| state.start_from_trigger(None, ";nueva"));
    page.write("Nos vemos el lunes");
    page.keys("ctrl-shift-left");
    page.stage.press_with(&mut page.cx, gpui::MouseButton::Right, (178.0, 248.0), 1, gpui::Modifiers::default());
    page.stage.let_go_of(&mut page.cx, gpui::MouseButton::Right, 178.0, 248.0);
    page.stage.settle(&mut page.cx);
    page.shoot("menu");
    page.press("Preguntar esto");
    assert!(page.draft().replace.contains("[["));
    page.keys("escape");
    page.press("Fecha");
    assert!(page.is_heard("Personalizado"));
    assert!(page.draft().replace.contains("{{"));
}
