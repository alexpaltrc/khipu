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

//! What the kit lends to a screen that draws something of its own: words that come out of an icon, a
//! popup that lets the press through, something that is there from the start, a paragraph with no word
//! alone, and a dialog that melts where it goes on.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{ScrollDelta, point, white};

use super::*;
use crate::motion::Presence;
use crate::{Dialog, Modal, Place, Popup, glyph};

/// At 0 it is as wide as an icon alone, at 1 as any other button, and words that do not fit in what
/// they are given are no reason to be wider.
#[test]
fn words_come_out_of_an_icon() {
    let mut cx = studio();
    let widths = [(0.0, 180.0), (1.0, 180.0), (1.0, 40.0)].map(|(share, most)| {
        let stage = page(&mut cx, (300.0, 60.0), 1.0, move |_, _| {
            let icon = Icon::new(glyph::FOLDER);
            div().p(px(10.0)).flex().child(Button::new("folder", "Clientes").leading(icon).words(share, px(most)))
        });
        let shot = stage.shoot(&mut cx);
        let [left, _, right, _] = extent(&shot, [4.0, 25.0, 290.0, 27.0], 1.0, 225);
        right - left
    });
    let plain = page(&mut cx, (300.0, 60.0), 1.0, |_, _| {
        div().p(px(10.0)).flex().child(Button::new("folder", "Clientes").leading(Icon::new(glyph::FOLDER)))
    });
    let [left, _, right, _] = extent(&plain.shoot(&mut cx), [4.0, 25.0, 290.0, 27.0], 1.0, 225);
    assert_eq!(widths[0], 32.0);
    assert!((widths[1] - (right - left)).abs() <= 1.0, "{widths:?} and {}", right - left);
    assert_eq!(widths[2], 24.0 + 16.0 + 8.0 + 40.0);
}

struct Beside {
    popup: Popup,
    pressed: Rc<Cell<usize>>,
}

impl Render for Beside {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pressed = self.pressed.clone();
        let card = self.popup.card(Place::below().width(px(120.0)), window, cx, |_, _| div().h(px(40.0)));
        div()
            .size_full()
            .children(card)
            .child(div().absolute().top(px(150.0)).child(Button::new("under", "Debajo").on_click(move |_, _, _| pressed.set(pressed.get() + 1))))
    }
}

#[test]
fn a_light_popup_lets_the_press_through() {
    for light in [true, false] {
        let mut cx = studio();
        let pressed = Rc::new(Cell::new(0));
        let own = pressed.clone();
        let stage = Stage::open(&mut cx, (300.0, 200.0), 1.0, move |_, cx| Beside {
            popup: if light { Popup::light(cx) } else { Popup::new(cx) },
            pressed: own,
        });
        stage.change(&mut cx, |view, window, cx| view.popup.open_at(at(20.0, 20.0), window, cx));
        stage.settle(&mut cx);
        stage.click(&mut cx, 40.0, 40.0);
        assert!(stage.change(&mut cx, |view, _, cx| view.popup.is_open(cx)), "a press on it is its own");
        stage.click(&mut cx, 30.0, 166.0);
        assert!(!stage.change(&mut cx, |view, _, cx| view.popup.is_open(cx)));
        assert_eq!(pressed.get(), usize::from(light));
    }
}

#[test]
fn what_is_there_from_the_start_does_not_come() {
    let presence = Presence::of("a");
    assert!(presence.is_shown());
    assert_eq!(presence.content(), Some(&"a"));
}

/// A centred paragraph takes the lines it took and no more, and its last one is no crumb.
#[test]
fn a_balanced_paragraph_leaves_no_word_alone() {
    let text = "Khipu se abre con Windows. Para apagarlo, ve a Configuración de Windows › Aplicaciones › Inicio.";
    let mut cx = studio();
    page(&mut cx, (300.0, 60.0), 1.0, |_, _| div()).with(&mut cx, |window, cx| {
        let (most, line) = (px(500.0), Face::CAPTION.width(text, window, cx));
        let narrow = Face::CAPTION.balanced(text, most, window, cx);
        assert!(line > most && narrow < most && narrow * 2.0 >= line, "{line} in two lines of {narrow}");
        assert!(narrow * 2.0 < line * 1.3, "{line} in two lines of {narrow}");
        // One line is as wide as it is.
        assert!((Face::CAPTION.balanced(text, px(900.0), window, cx) - line).abs() <= px(1.0));
    });
}

/// What is given the width of its words has them on one line, wherever it is on the screen.
#[test]
fn words_fit_in_their_own_width() {
    let mut cx = studio();
    for scale in SCALES {
        let words = ["Expansión guardada", "Deshacer", "Se movió a «Clientes».", "विस्तार सहेजा गया"];
        let stage = page(&mut cx, (400.0, 400.0), scale, move |window, cx| {
            let line = |(i, words): (usize, &'static str)| {
                let place = div().ml(px(i as f32 / 7.0)).h(px(40.0)).flex().items_start();
                place.child(div().w(Face::BODY.width(words, window, cx)).child(Label::new(words).wrap()))
            };
            div().children((0..8).map(|i| line((i, words[i % words.len()]))))
        });
        let shot = stage.shoot(&mut cx);
        for i in 0..8 {
            let top = 40.0 * i as f32 + 24.0;
            let under = [0.0, top, 400.0, top + 14.0].map(|edge| (edge * scale) as u32);
            assert!((under[1]..under[3]).all(|y| (0..under[2]).all(|x| shot.get_pixel(x, y).0[0] > 250)), "line {i} at {scale}");
        }
    }
}

/// The buttons are as wide as each other, from under the title to the other margin; with words too long
/// for that, they go one over another.
#[test]
fn the_buttons_of_a_dialog_share_its_foot() {
    let mut cx = studio();
    let row = |cx: &mut TestAppContext, names: &'static [&'static str]| {
        struct Asks(Modal<()>, &'static [&'static str]);
        impl Render for Asks {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let names = self.1;
                let dialog = self.0.frame(window, cx).map(|(_, stage)| {
                    names.iter().fold(Dialog::new("asks", "¿Seguro?", stage), |dialog, name| dialog.action(Button::new(*name, *name).accent()))
                });
                div().size_full().bg(white()).children(dialog)
            }
        }
        let stage = Stage::open(cx, (600.0, 400.0), 1.0, move |_, _| Asks(Modal::default(), names));
        stage.change(cx, |view, window, cx| view.0.open((), window, cx));
        stage.settle(cx);
        let shot = stage.shoot(cx);
        let blue = |x: u32, y: u32| {
            let c = shot.get_pixel(x, y).0;
            c[2] > 120 && c[0] < 40
        };
        // Along the top of the buttons, over their words.
        let top = (0..400).find(|y| (0..600).any(|x| blue(x, *y))).unwrap_or(0) + 3;
        let edges: Vec<u32> = (1..600).filter(|x| blue(*x, top) != blue(x - 1, top)).collect();
        edges
    };
    // The card is 400 wide in the middle of 600, with an edge of 1 and a margin of 24.
    assert_eq!(row(&mut cx, &["Sí", "Cancelar"]), [125, 296, 304, 475]);
    assert_eq!(row(&mut cx, &["Cerrar"]), [304, 475]);
    assert_eq!(row(&mut cx, &["Sí", "Seguir con todo lo que había escrito antes"]), [125, 475]);
}

/// What does not fit melts at the edge it goes on beyond, and only there.
#[test]
fn a_dialog_melts_where_there_is_more() {
    struct Long(Modal<()>);
    impl Render for Long {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let dialog = self.0.frame(window, cx).map(|(_, stage)| {
                Dialog::new("long", "Largo", stage).children((0..30).map(|_| div().flex_none().h(px(20.0)).bg(black())))
            });
            div().size_full().bg(white()).children(dialog)
        }
    }
    let mut cx = studio();
    let stage = Stage::open(&mut cx, (500.0, 400.0), 1.0, |_, _| Long(Modal::default()));
    stage.change(&mut cx, |view, window, cx| view.0.open((), window, cx));
    stage.settle(&mut cx);
    let shades = |cx: &mut TestAppContext| {
        let shot = stage.shoot(cx);
        // The title is 28 high and its gap 16, under a margin of 24.
        [36 + 24 + 44 + 4, 400 - 36 - 24 - 4].map(|y| shot.get_pixel(250, y).0[0])
    };
    let [top, bottom] = shades(&mut cx);
    assert!(top < 10 && bottom > 200, "{top} {bottom}");
    stage.wheel(&mut cx, 250.0, 200.0, ScrollDelta::Pixels(point(px(0.0), px(-2000.0))));
    stage.settle(&mut cx);
    let [top, bottom] = shades(&mut cx);
    assert!(top > 200 && bottom < 10, "{top} {bottom}");
}
