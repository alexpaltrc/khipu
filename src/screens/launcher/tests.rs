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

//! The launcher over a session of its own, in the studio. [`Bench`] does what the shell does in a
//! real window: it follows what is decided and makes the window as tall as it is asked to be.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{ScrollDelta, TestAppContext, point};
use khipu_kit::studio::{self, SCALES, Stage, TEXT_SIZES, put_on, save, themes};

use super::*;
use crate::app::Kind;
use crate::app::launcher::Form;
use crate::app::search::{Hit, Narrow, New};
use crate::i18n::Lang;
use crate::yaml::form::{FieldKind, FormField, FormSpec};
use crate::yaml::model::SimpleMatch;

const LANGS: [Lang; 4] = [Lang::Es, Lang::En, Lang::Fil, Lang::Hi];

pub struct Bench {
    pub cx: TestAppContext,
    pub stage: Stage<Launcher>,
    pub session: Entity<Session>,
    /// What the shell would have closed it with.
    pub decided: Rc<RefCell<Vec<Outcome>>>,
}

impl Bench {
    pub fn new(session: Session, scale: f32) -> Self {
        let mut cx = studio::app();
        let wanted = cx.update(|cx| {
            keys::bind(cx);
            keys::speak(session.lang, cx);
            size(&session, cx)
        });
        let session = cx.new(|_| session);
        let own = session.clone();
        let stage = Stage::open(&mut cx, (wanted.width.into(), wanted.height.into()), scale, move |window, cx| Launcher::new(own, window, cx));
        let decided = Rc::new(RefCell::new(Vec::new()));
        let heard = decided.clone();
        cx.update(|cx| {
            cx.subscribe(&session, move |session, outcome: &Outcome, cx| {
                let outcome = session.update(cx, |session, cx| {
                    cx.notify();
                    session.settle(outcome.clone(), true)
                });
                if outcome != Outcome::Stay {
                    heard.borrow_mut().push(outcome);
                }
            })
            .detach()
        });
        let mut bench = Self { cx, stage, session, decided };
        bench.fit();
        bench
    }

    /// As tall as it asks to be, until it asks for nothing more.
    pub fn fit(&mut self) {
        for _ in 0..4 {
            self.cx.run_until_parked();
            let wanted = self.wanted();
            if self.height() == wanted {
                return;
            }
            if let Some(window) = self.cx.platform().window(self.stage.window) {
                window.simulate_resize(self.cx.read(|cx| size(self.session.read(cx), cx)));
            }
            self.stage.draw(&mut self.cx);
        }
        panic!("it never makes up its mind");
    }

    fn wanted(&self) -> Pixels {
        self.cx.read(|cx| size(self.session.read(cx), cx).height)
    }

    fn height(&mut self) -> Pixels {
        self.stage.with(&mut self.cx, |window, _| window.viewport_size().height)
    }

    pub fn rest(&mut self) -> Duration {
        self.fit();
        let time = self.stage.settle(&mut self.cx);
        self.fit();
        time
    }

    pub fn keys(&mut self, keys: &str) {
        self.stage.keys(&mut self.cx, keys);
        self.fit();
    }

    pub fn write(&mut self, text: &str) {
        self.stage.write(&mut self.cx, text);
        self.fit();
    }

    pub fn shoot(&mut self, name: &str) -> image::RgbaImage {
        self.rest();
        let shot = self.stage.shoot(&mut self.cx);
        save(&shot, name);
        shot
    }

    pub fn selected(&self) -> usize {
        self.session.read_with(&self.cx, |session, _| session.selected)
    }

    fn answers(&self) -> Vec<String> {
        self.session.read_with(&self.cx, |session, _| session.form.as_ref().map(|form| form.answers.clone()).unwrap_or_default())
    }
}

fn plain(trigger: &str, name: Option<&str>, text: &str) -> Hit {
    let entry = SimpleMatch { trigger: trigger.into(), replace: text.into(), vars: vec![], label: name.map(Into::into) };
    Hit { entry: Some(entry), trigger: trigger.into(), name: name.map(Into::into), preview: text.into(), ..Hit::default() }
}

fn asking(trigger: &str, name: Option<&str>, spec: &FormSpec) -> Hit {
    let entry = SimpleMatch { trigger: trigger.into(), replace: "{{khipu}}".into(), vars: vec![spec.questions()], label: name.map(Into::into) };
    Hit { entry: Some(entry), trigger: trigger.into(), name: name.map(Into::into), preview: spec.template.replace('\n', " "), form: true, ..Hit::default() }
}

fn question(name: &str, options: &[&str]) -> FormField {
    let kind = if options.is_empty() { FieldKind::Short } else { FieldKind::Choice };
    FormField { name: name.into(), kind, options: options.iter().map(|option| (*option).into()).collect(), ..Default::default() }
}

/// One of each: written, side by side, and in a box that opens.
pub fn order() -> FormSpec {
    FormSpec {
        template: "Hola [[nombre]], tu pedido sale el [[día]] por [[envío]]. ¡Gracias, [[nombre]]!".into(),
        fields: vec![question("nombre", &[]), question("día", &["lunes", "martes", "jueves"]), question("envío", &["mensajería", "correo", "tienda", "taxi", "bici"])],
        date: None,
    }
}

fn letter() -> FormSpec {
    FormSpec {
        template: "Hola [[cliente]]:\n\n[[mensaje]]\n\nUn saludo.".into(),
        fields: vec![question("cliente", &[]), question("mensaje", &[])],
        date: None,
    }
}

fn library(lang: Lang) -> Session {
    library_after(lang, None)
}

fn library_after(lang: Lang, first: Option<Hit>) -> Session {
    let mut entries = vec![
        plain(";firma", Some("Firma del correo"), "Saludos, Jamie Rivera Atención al cliente · Northwind"),
        plain(";hoy", None, "23 de diciembre de 2026"),
        asking(";pedido", Some("Aviso de pedido"), &order()),
        plain(";gracias", None, "Muchas gracias por responder tan rápido"),
        asking(";carta", None, &letter()),
        plain(";direccion-de-la-oficina", Some("Dirección"), "Calle del Puerto 42, local 7"),
        plain(";gmail", None, "Te escribo desde otra cuenta porque la de siempre no funciona hoy, perdona las molestias"),
        plain(";hindi", None, "नमस्ते, आप कैसे हैं?"),
    ];
    entries[1].live = true;
    entries[1].dated = true;
    entries[2].favorite = true;
    entries[7].favorite = true;
    entries[2].folder = Some("Clientes".into());
    entries[3].folder = Some("Clientes".into());
    entries[5].folder = Some("Direcciones y teléfonos de todas las oficinas del norte".into());
    Session::search(lang, ";".into(), first.into_iter().chain(entries).collect(), None, None, 0)
}

fn asked(spec: FormSpec) -> Session {
    let mut session = library_after(Lang::Es, Some(asking(";una", Some("Una de prueba"), &spec)));
    let first = session.accept();
    session.settle(first, true);
    session
}

#[test]
fn the_search_looks_right_in_every_theme_scale_and_language() {
    for scale in SCALES {
        let mut bench = Bench::new(library(Lang::Es), scale);
        bench.shoot(&format!("search-{scale}"));
        bench.write("gr");
        bench.shoot(&format!("search-found-{scale}"));
        let mut date = Bench::new(library(Lang::Es), scale);
        date.write("dic");
        let short = date.shoot(&format!("search-date-{scale}"));
        date.write("iembre");
        let full = date.shoot(&format!("search-month-{scale}"));
        // Same row, same date. Only the highlighted part of the month changes.
        let row = (64.0 * scale) as u32;
        let right = short.width() / 2;
        assert!((row..short.height()).any(|y| (right..short.width()).any(|x| short.get_pixel(x, y) != full.get_pixel(x, y))));
        let mut emoji = Bench::new(library_after(Lang::Es, Some(plain(";hola", None, "Hola 👋🏽 · नमस्ते · Buenos días"))), scale);
        emoji.shoot(&format!("search-emoji-{scale}"));
    }
    let mut bench = Bench::new(library(Lang::Es), 1.5);
    for (name, palette) in themes() {
        bench.cx.update(|cx| put_on(palette, cx));
        bench.shoot(&format!("search-{name}"));
    }
    bench.write("diciembre");
    for (name, palette) in themes() {
        bench.cx.update(|cx| put_on(palette, cx));
        bench.shoot(&format!("search-month-{name}"));
    }
    for lang in LANGS {
        let mut bench = Bench::new(library(lang), 1.0);
        bench.write("nada");
        bench.shoot(&format!("search-create-{lang:?}"));
        bench.write(" de nada");
        bench.shoot(&format!("search-create-named-{lang:?}"));
        let mut bench = Bench::new(library(lang), 1.0);
        bench.write("de la x");
        bench.shoot(&format!("search-empty-{lang:?}"));
    }
    let mut bench = Bench::new(library(Lang::Es), 1.5);
    bench.write("aviso de entrega");
    for (name, palette) in themes() {
        bench.cx.update(|cx| put_on(palette, cx));
        bench.shoot(&format!("search-create-named-{name}"));
    }
    let mut bench = Bench::new(library(Lang::Es), 1.5);
    bench.write("correo firma");
    for (name, palette) in themes() {
        bench.cx.update(|cx| put_on(palette, cx));
        bench.shoot(&format!("search-words-{name}"));
    }
}

#[test]
fn the_questions_look_right_in_every_theme_scale_and_language() {
    for scale in SCALES {
        let mut bench = Bench::new(asked(order()), scale);
        bench.shoot(&format!("questions-{scale}"));
        bench.write("Ana");
        bench.shoot(&format!("questions-answered-{scale}"));
    }
    for (name, palette) in themes() {
        let mut bench = Bench::new(asked(order()), 1.5);
        bench.cx.update(|cx| put_on(palette, cx));
        bench.write("Ana");
        bench.shoot(&format!("questions-{name}"));
    }
    for lang in LANGS {
        let mut session = asked(order());
        session.lang = lang;
        let mut bench = Bench::new(session, 1.0);
        bench.shoot(&format!("questions-{lang:?}"));
        bench.cx.update(|cx| bench.session.update(cx, |session, cx| cx.emit(session.accept())));
        bench.shoot(&format!("notice-{lang:?}"));
    }
}

#[test]
fn from_the_search_to_the_questions_is_one_movement() {
    for (name, palette) in themes().into_iter().filter(|(name, _)| matches!(*name, "light" | "dark")) {
        for (which, downs) in [("named", 2), ("plain", 4)] {
            let mut bench = Bench::new(library(Lang::Es), 1.0);
            bench.cx.update(|cx| put_on(palette, cx));
            (0..downs).for_each(|_| bench.keys("down"));
            bench.rest();
            bench.keys("enter");
            let height = f32::from(bench.height());
            let film = bench.stage.film(&mut bench.cx, [0.0, 0.0, 480.0, height], 12, 4);
            save(&film, &format!("film-questions-{which}-{name}"));
            assert!(bench.rest() < Duration::from_secs(1));
        }
    }
}

/// Whatever was asked of it is what is decided, once.
fn decided(bench: &Bench) -> Vec<Outcome> {
    bench.decided.take()
}

#[test]
fn what_is_typed_is_searched_from_the_first_frame() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.write("carta");
    bench.keys("enter");
    // The next letters are the first answer's, with no frame in between.
    bench.stage.write(&mut bench.cx, "Ana");
    assert_eq!(bench.answers(), ["Ana", ""]);
    assert!(decided(&bench).is_empty());
}

#[test]
fn the_window_is_as_tall_as_its_words() {
    for scale in SCALES {
        for lang in LANGS {
            for spec in [letter(), FormSpec { template: "[[a]]".into(), fields: vec![question("a", &[])], date: None }] {
                let mut session = asked(spec);
                session.lang = lang;
                let bench = Bench::new(session, scale);
                let tall = bench.session.read_with(&bench.cx, |session, _| session.tall);
                assert_eq!(tall.map(px), Some(bench.wanted()), "{lang:?} at {scale}");
            }
        }
    }
    // And before it was ever drawn, when every answer and the text fit in a line.
    let mut session = asked(FormSpec { template: "Hola [[a]]".into(), fields: vec![question("a", &[]), question("b", &["x", "y"])], date: None });
    session.tall = None;
    let before = studio::app().update(|cx| {
        keys::bind(cx);
        size(&session, cx).height
    });
    assert_eq!(Bench::new(session, 1.0).wanted(), before);
}

#[test]
fn the_arrows_light_a_row_and_narrator_goes_with_them() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.keys("down");
    let lit = bench.stage.focused(&mut bench.cx).unwrap_or_else(|| panic!("nothing has the keyboard"));
    assert_eq!(lit.label(), Some(";hoy, 23 de diciembre de 2026"));
    assert_eq!((lit.position_in_set(), lit.size_of_set()), (Some(1), Some(8)), "the second, counted from 0");
    // Past the fifth the list follows, and round from the last to the first.
    for row in 2..8 {
        bench.keys("down");
        bench.rest();
        assert_eq!(bench.selected(), row);
        let (top, bottom) = lit_row(&mut bench);
        assert!(top >= 46.0 && bottom <= 226.0, "row {row} is at {top}");
    }
    bench.shoot("search-end");
    bench.keys("down");
    bench.rest();
    assert_eq!((bench.selected(), lit_row(&mut bench).0), (0, 46.0));
    bench.keys("up");
    assert_eq!(bench.selected(), 7);
    assert_eq!(lit_row(&mut bench).1, 226.0, "at once");
}

/// From where to where in the window the lit row goes. The one the field tells of is up in it.
fn lit_row(bench: &mut Bench) -> (f32, f32) {
    let told = bench.stage.told(&mut bench.cx);
    let row = told.nodes.iter().find(|(_, node)| node.role() == gpui::accesskit::Role::ListBoxOption && node.is_selected() == Some(true) && node.bounds().is_some_and(|at| at.y0 > 40.0));
    let bounds = row.and_then(|(_, node)| node.bounds()).unwrap_or_else(|| panic!("no row is lit"));
    (bounds.y0 as f32, bounds.y1 as f32)
}

#[test]
fn only_a_pointer_that_moves_lights_a_row() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    // Where it already was when the window came up under it.
    bench.stage.point_at(&mut bench.cx, 200.0, 140.0);
    bench.stage.point_at(&mut bench.cx, 200.0, 140.0);
    assert_eq!(bench.selected(), 0);
    bench.stage.point_at(&mut bench.cx, 201.0, 140.0);
    assert_eq!(bench.selected(), 2);
    bench.rest();
    // Three lines of the wheel, and no row is left cut.
    bench.stage.wheel(&mut bench.cx, 201.0, 140.0, ScrollDelta::Lines(point(0.0, -1.0)));
    bench.rest();
    assert_eq!(bench.selected(), 2, "what scrolls under it is not pointed at");
    bench.shoot("search-scrolled");
    let told = bench.stage.told(&mut bench.cx);
    let rows = told.nodes.iter().filter(|(_, node)| node.role() == gpui::accesskit::Role::ListBoxOption).filter_map(|(_, node)| node.bounds());
    assert!(rows.map(|row| (row.y0 - 46.0) / 36.0).all(|row| row == row.round()));
    // A click takes the one it is on, which writes nothing here: there is nowhere to.
    bench.stage.click(&mut bench.cx, 100.0, 60.0);
    assert!(bench.session.read_with(&bench.cx, |session, _| session.notice.is_some() || session.form.is_some()));
}

#[test]
fn escape_leaves_and_a_search_that_found_nothing_makes_its_trigger() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.write("nada");
    bench.keys("enter escape");
    assert_eq!(decided(&bench), [Outcome::Create(";nada".into()), Outcome::Dismiss]);
    bench.write(" de");
    let whole = format!(";nada, Nada de, {}", Lang::Es.strings().new_expansion);
    assert!(bench.stage.heard(&mut bench.cx, &whole).is_some());
    bench.keys("enter");
    assert_eq!(decided(&bench), [Outcome::Create(New { trigger: ";nada".into(), name: Some("Nada de".into()) })]);
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.write("de la x");
    bench.keys("enter");
    assert!(decided(&bench).is_empty());
    assert_eq!(bench.stage.focused_name(&mut bench.cx), Lang::Es.strings().search_window_hint);
}

#[test]
fn a_folder_is_taken_with_tab_and_let_go_with_backspace() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    let narrowed = |bench: &Bench| bench.session.read_with(&bench.cx, |session, _| (session.narrowed().folder.clone(), session.hit_count(), session.query.clone()));
    let clients = || Some("Clientes".to_owned());
    // With nothing to take, Tab is what it was.
    bench.keys("tab");
    bench.write("cli");
    let tall = bench.wanted();
    assert!(bench.stage.heard(&mut bench.cx, "Mostrar solo: Clientes (Tab)").is_some());
    assert_eq!(bench.wanted(), tall);
    bench.keys("tab");
    assert_eq!(narrowed(&bench), (clients(), 2, String::new()));
    bench.write("much");
    assert_eq!(narrowed(&bench), (clients(), 1, "much".into()));
    bench.keys("backspace backspace backspace backspace");
    assert_eq!(narrowed(&bench).0, clients(), "they were letters");
    bench.keys("backspace");
    assert_eq!(narrowed(&bench), (None, 8, String::new()));
    bench.rest();
    // With the pointer: what is offered, and then the pill. What is typed meanwhile stays.
    bench.write("cli");
    bench.rest();
    let middle = |bench: &mut Bench, name: &str| {
        let told = bench.stage.told(&mut bench.cx);
        let button = told.nodes.iter().find(|(_, node)| node.role() == gpui::accesskit::Role::Button && node.label() == Some(name));
        let at = button.and_then(|(_, node)| node.bounds()).unwrap_or_else(|| panic!("no {name}"));
        (((at.x0 + at.x1) / 2.0) as f32, ((at.y0 + at.y1) / 2.0) as f32)
    };
    let (x, y) = middle(&mut bench, "Clientes");
    bench.stage.click(&mut bench.cx, x, y);
    bench.rest();
    bench.write("firma");
    assert_eq!(narrowed(&bench), (clients(), 0, "firma".into()));
    let (x, y) = middle(&mut bench, "Clientes");
    bench.stage.click(&mut bench.cx, x, y);
    bench.fit();
    assert_eq!(narrowed(&bench), (None, 1, "firma".into()));
    bench.write("s");
    assert_eq!(narrowed(&bench).2, "firmas", "the keyboard is still in the field");
}

#[test]
fn a_folder_looks_right_in_every_theme_scale_and_language() {
    let shoot = |bench: &mut Bench, name: &str| {
        bench.write("cli");
        bench.shoot(&format!("folder-offered-{name}"));
        bench.keys("tab");
        bench.shoot(&format!("folder-taken-{name}"));
    };
    for scale in SCALES {
        shoot(&mut Bench::new(library(Lang::Es), scale), &scale.to_string());
    }
    for (name, palette) in themes() {
        let mut bench = Bench::new(library(Lang::Es), 1.5);
        bench.cx.update(|cx| put_on(palette, cx));
        shoot(&mut bench, name);
    }
    for lang in LANGS {
        shoot(&mut Bench::new(library(lang), 1.5), &format!("{lang:?}"));
    }
    let mut bench = Bench::new(library(Lang::Es), 1.5);
    bench.cx.update(|cx| Theme { text_scale: 2.25, ..Theme::of(cx) }.install(cx));
    shoot(&mut bench, "large");
    let mut bench = Bench::new(library(Lang::Es), 1.5);
    bench.write("oficinas");
    bench.shoot("folder-offered-long");
    bench.keys("tab");
    bench.write("calle");
    bench.shoot("folder-taken-long");
    bench.write("jón");
    bench.shoot("folder-create");
}

#[test]
fn kinds_and_favorites_are_taken_with_tab_and_let_go_of_one_by_one() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    let now = |bench: &Bench| bench.session.read_with(&bench.cx, |session, _| (session.narrowed().each().map(|narrow| narrow.is_some()), session.hit_count()));
    bench.write("fav");
    assert!(bench.stage.heard(&mut bench.cx, "Mostrar solo: Favoritas (Tab)").is_some());
    bench.keys("tab");
    assert_eq!(now(&bench), ([false, false, true], 2));
    bench.write("preg");
    bench.keys("tab");
    assert_eq!(now(&bench), ([false, true, true], 1));
    bench.write("cli");
    assert!(bench.session.read_with(&bench.cx, |session, _| session.offered().is_none()), "it would leave the same");
    bench.keys("backspace backspace backspace backspace");
    assert_eq!(now(&bench), ([false, true, false], 2), "the last in the field goes first");
    bench.write("cli");
    bench.keys("tab");
    assert_eq!(now(&bench), ([true, true, false], 1));
    bench.keys("backspace");
    assert_eq!(now(&bench), ([true, false, false], 2));
    bench.keys("backspace backspace");
    assert_eq!(now(&bench), ([false; 3], 8));
}

#[test]
fn kinds_and_favorites_look_right_in_every_theme_scale_and_language() {
    let shoot = |bench: &mut Bench, name: &str| {
        // Enough of them for the three at once, and then for another folder.
        let lang = bench.session.update(&mut bench.cx, |session, _| {
            session.entries[4].folder = Some("Clientes".into());
            (session.entries[5].form, session.entries[5].favorite) = (true, true);
            session.lang
        });
        let word = |narrow: Narrow| narrow.name(lang).to_owned();
        bench.write(&word(Narrow::Favorites));
        bench.shoot(&format!("narrow-star-offered-{name}"));
        bench.keys("tab");
        bench.write(&word(Narrow::Kind(Kind::Questions)));
        bench.shoot(&format!("narrow-kind-offered-{name}"));
        bench.keys("tab");
        bench.shoot(&format!("narrow-both-{name}"));
        bench.keys("backspace");
        bench.write("cli");
        bench.keys("tab");
        bench.write(&word(Narrow::Favorites));
        bench.shoot(&format!("narrow-three-{name}"));
        bench.keys("tab");
        bench.write("oficinas");
        bench.shoot(&format!("narrow-crowded-{name}"));
    };
    for scale in SCALES {
        shoot(&mut Bench::new(library(Lang::Es), scale), &scale.to_string());
    }
    for (name, palette) in themes() {
        let mut bench = Bench::new(library(Lang::Es), 1.5);
        bench.cx.update(|cx| put_on(palette, cx));
        shoot(&mut bench, name);
    }
    for lang in LANGS {
        shoot(&mut Bench::new(library(lang), 1.5), &format!("{lang:?}"));
    }
    let mut bench = Bench::new(library(Lang::Es), 1.5);
    bench.cx.update(|cx| Theme { text_scale: 2.25, ..Theme::of(cx) }.install(cx));
    shoot(&mut bench, "large");
}

#[test]
fn the_folder_comes_into_the_field_in_one_movement() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.write("cli");
    bench.rest();
    bench.keys("tab");
    save(&bench.stage.film(&mut bench.cx, [0.0, 0.0, 480.0, 46.0], 8, 2), "film-folder");
    bench.rest();
    // Without animations it is there at once.
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.cx.update(|cx| cx.set_reduce_motion(true));
    bench.write("cli");
    bench.keys("tab");
    let now = bench.stage.shoot(&mut bench.cx);
    bench.rest();
    assert!(now == bench.stage.shoot(&mut bench.cx));
}

#[test]
fn the_notice_is_read_and_enter_closes_it() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.write("firma");
    bench.keys("enter");
    bench.rest();
    let notice = bench.stage.heard(&mut bench.cx, "Aquí todavía no se puede insertar texto.");
    assert!(notice.is_some_and(|notice| notice.role() == gpui::accesskit::Role::AlertDialog));
    assert_eq!(bench.stage.focused_name(&mut bench.cx), "Cerrar");
    bench.keys("enter");
    assert_eq!(decided(&bench), [Outcome::Dismiss]);
}

/// Somewhere to write is what `Bench` lacks: what would have been written is what is accepted.
fn written(bench: &Bench) -> Option<Outcome> {
    bench.session.read_with(&bench.cx, |session, _| {
        session.notice.map(|_| session.form.as_ref().map(|form| Outcome::Insert(form.spec.answered(&form.answers))))
    })?
}

#[test]
fn enter_goes_on_to_the_next_answer_and_the_last_one_writes() {
    let mut bench = Bench::new(asked(letter()), 1.0);
    // With no frame between one and the other.
    bench.cx.simulate_input(bench.stage.window, "Ana");
    bench.cx.simulate_keystrokes(bench.stage.window, "enter");
    bench.cx.simulate_input(bench.stage.window, "Roble 1");
    bench.keys("shift-enter");
    bench.write("Puerta 2");
    assert_eq!(bench.answers(), ["Ana", "Roble 1\nPuerta 2"]);
    assert_eq!(written(&bench), None);
    bench.keys("enter");
    assert_eq!(written(&bench), Some(Outcome::Insert("Hola Ana:\n\nRoble 1\nPuerta 2\n\nUn saludo.".into())));
}

#[test]
fn the_questions_are_answered_with_the_keyboard_alone() {
    let mut bench = Bench::new(asked(order()), 1.0);
    let mut order = vec![bench.stage.focused_name(&mut bench.cx)];
    for _ in 0..5 {
        bench.keys("tab");
        order.push(bench.stage.focused_name(&mut bench.cx));
    }
    // On a choice Narrator is on what is chosen.
    assert_eq!(order, ["Nombre", "lunes", "Envío", "Insertar", "Cancelar", "Nombre"]);
    bench.keys("tab right tab");
    bench.keys("enter");
    bench.rest();
    bench.shoot("questions-menu");
    bench.keys("down enter");
    bench.rest();
    assert_eq!(bench.answers(), ["", "martes", "correo"]);
    // Esc is first the menu's.
    bench.keys("enter");
    bench.rest();
    bench.keys("escape");
    bench.rest();
    assert!(decided(&bench).is_empty());
    bench.keys("ctrl-enter");
    assert!(written(&bench).is_some());
    let mut bench = Bench::new(asked(self::order()), 1.0);
    bench.keys("escape");
    assert_eq!(decided(&bench), [Outcome::Dismiss]);
}

#[test]
fn a_form_with_only_choices_is_answered_with_arrows_and_enter() {
    let spec = FormSpec { template: "[[a]] [[b]]".into(), fields: vec![question("a", &["x", "y"]), question("b", &["1", "2"])], date: None };
    let mut bench = Bench::new(asked(spec), 1.0);
    bench.rest();
    assert_eq!(bench.stage.focused_name(&mut bench.cx), "x");
    bench.keys("right enter");
    assert_eq!(written(&bench), Some(Outcome::Insert("y 1".into())));
}

/// It grows with what is written, and once it is as tall as it may be it scrolls, with the caret in
/// sight and nothing cut at its edges.
#[test]
fn long_answers_make_the_window_grow_and_then_scroll() {
    for scale in [1.0, 1.5] {
        let mut bench = Bench::new(asked(letter()), scale);
        let before = bench.wanted();
        bench.write("Ana");
        bench.keys("shift-enter");
        assert_eq!(bench.wanted(), before + px(40.0), "one line in the field and one in the text");
        for _ in 0..20 {
            bench.write("otra línea");
            bench.keys("shift-enter");
        }
        assert_eq!(bench.wanted(), MOST);
        bench.shoot(&format!("questions-long-{scale}"));
        bench.keys("ctrl-home");
        bench.shoot(&format!("questions-long-top-{scale}"));
    }
}

#[test]
fn without_animations_everything_is_there_at_once() {
    let mut bench = Bench::new(library(Lang::Es), 1.0);
    bench.cx.update(|cx| cx.set_reduce_motion(true));
    bench.stage.draw(&mut bench.cx);
    bench.keys("down down enter");
    let now = bench.stage.shoot(&mut bench.cx);
    bench.rest();
    assert!(now == bench.stage.shoot(&mut bench.cx));
}

#[test]
fn every_kind_of_question_fits() {
    // As long as a name can be.
    let long = "El nombre completo de quien lo recibirá.";
    let spec = FormSpec {
        template: format!("Hoy es {{{{fecha}}}}. [[{long}]] [[uno]] [[dos]] [[nada]]"),
        fields: vec![
            question(long, &[]),
            question("uno", &["por la mañana temprano", "a primera hora de la tarde", "por la noche"]),
            question("dos", &["sí", "no"]),
            FormField { kind: FieldKind::Choice, ..question("nada", &[]) },
        ],
        date: Some(crate::yaml::presets::DatePreset::ALL[0].build_var("fecha", Lang::Es)),
    };
    for (scale, text_scale) in [(1.0, 1.0), (1.25, 0.9), (1.5, 0.95)] {
        let mut session = library(Lang::Es);
        let title = "Una expansión con un nombre muy largo, que no cabe entero en una línea de la ventana".into();
        session.form = Some(Form { title, answers: spec.initial_answers(), spec: spec.clone() });
        let mut bench = Bench::new(session, scale);
        bench.cx.update(|cx| Theme { text_scale, ..Theme::of(cx) }.install(cx));
        bench.shoot(&format!("questions-kinds-{scale}"));
        assert_eq!(bench.answers(), ["", "por la mañana temprano", "sí", ""]);
    }
}

/// At every size of the letters of Windows, the search and the questions grow with them.
#[test]
fn it_grows_with_the_text_of_windows() {
    let spec = FormSpec {
        template: "Hola, [[nombre]]: tu pedido sale [[cuándo]] y lo lleva [[quién]].".into(),
        fields: vec![question("nombre", &[]), question("cuándo", &["hoy", "mañana"]), question("quién", &[])],
        date: None,
    };
    for asks in [false, true] {
        let mut before = gpui::Size::default();
        for text_scale in TEXT_SIZES {
            let mut session = library(Lang::Es);
            session.form = asks.then(|| Form { title: "Pedido".into(), answers: spec.initial_answers(), spec: spec.clone() });
            let mut bench = Bench::new(session, 1.0);
            bench.cx.update(|cx| Theme { text_scale, ..Theme::of(cx) }.install(cx));
            bench.rest();
            save(&bench.stage.shoot(&mut bench.cx), &format!("text-{}-{}", text_scale * 100.0, if asks { "questions" } else { "launcher" }));
            let now = bench.cx.read(|cx| size(bench.session.read(cx), cx));
            assert!(now.width > before.width && now.height > before.height, "{text_scale}");
            before = now;
        }
    }
}

#[test]
fn it_opens_and_the_light_glides() {
    for (name, palette) in themes().into_iter().filter(|(name, _)| matches!(*name, "light" | "dark")) {
        let mut cx = studio::app();
        cx.update(|cx| {
            keys::bind(cx);
            put_on(palette, cx);
        });
        let session = cx.new(|_| library(Lang::Es));
        let stage = Stage::open(&mut cx, (480.0, 234.0), 1.0, move |window, cx| Launcher::new(session, window, cx));
        save(&stage.film(&mut cx, [0.0, 0.0, 480.0, 234.0], 8, 4), &format!("film-open-{name}"));
        stage.settle(&mut cx);
        cx.simulate_keystrokes(stage.window, "down");
        stage.draw(&mut cx);
        save(&stage.film(&mut cx, [0.0, 40.0, 240.0, 90.0], 8, 4), &format!("film-glide-{name}"));
    }
}
