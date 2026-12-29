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

//! The kit drawn without a window, by GPUI's own renderer and with the letters Windows really has:
//! a gallery of everything in it, and its promises measured on the pixels.
//!
//! With `SHOTS` set to a folder, the gallery's pictures are left there: every theme at every scale,
//! and the entrances frame by frame. How it is done without a window is [`crate::studio`]'s.

mod controls;
mod corners;
mod pieces;

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Div, FocusHandle, Image, ImageFormat, Pixels, Render, TestAppContext, Window, actions, black, div, img, prelude::*, px};
use image::RgbaImage;

use crate::ground;
use crate::keys::{self, KeyNames};
use crate::metrics::{CARD_X, CARD_Y, GAP, RADIUS_LARGE, SECTION_GAP, WIDE, control_height};
use crate::motion::Presence;
use crate::keys::Trap;
use crate::studio::{self, FRAME, SCALES, Stage, at, extent, ink, middle, page, put_on, save, themes};
use crate::{Button, CaptionWords, Face, Glide, Icon, Ink, Label, Letters, Look, Palette, Theme, WindowFrame, glyph};

const BIRD: &[u8] = include_bytes!("../../../assets/khipu/fuentes/khipu-aplicacion.svg");

actions!(shots, [New, Erase, Close]);

fn studio() -> TestAppContext {
    let cx = studio::app();
    cx.update(|cx| {
        cx.bind_keys([
            gpui::KeyBinding::new("ctrl-n", New, None),
            gpui::KeyBinding::new("shift-delete", Erase, None),
            gpui::KeyBinding::new("escape", Close, None),
        ]);
        cx.set_global(KeyNames { shift: "Mayús".into(), delete: "Supr".into(), enter: "Entrar".into(), space: "Espacio".into() });
    });
    cx
}

// ---- The gallery ----

struct Gallery {
    rows: Glide,
    bar: Glide,
    star: bool,
    bird: Arc<Image>,
}

const WORDS: [&str; 4] = ["Expansiones · Añadir pregunta", "Expansions · Add a question", "Mga expansion · Magdagdag", "विस्तार · प्रश्न जोड़ें"];
const ICONS: [&str; 47] = {
    use glyph::*;
    [
        ADD, MORE, SEARCH, PLAY, PAUSE, CLOSE, DELETE, FOLDER, MOVE_TO_FOLDER, CUT, COPY, PASTE, BACK, SETTINGS, HELP, CHEVRON_DOWN, CHEVRON_RIGHT, CHECK,
        MULTI_SELECT, SELECT_ALL, CLEAR_SELECTION, POWER, RENAME, TAG, INFO, ERROR, UNDO, REDO, WIFI, VOLUME, STAR, STAR_FILLED, VIEW, VIEW_COMFORTABLE,
        VIEW_COMPACT, VIEW_GRID, NEWS, TEXT, CALENDAR, CLOCK, SUN, MOON, MOON_FILLED, THEME_SYSTEM, SPARKLE, LANGUAGE, LOCK,
    ]
};
const ARROW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 8h11M9 4l4 4-4 4" fill="none" stroke="black" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const EXPANSIONS: [(&str, &str, &str); 4] = [
    (";fecha", "Fecha de hoy", "24 de diciembre de 2026"),
    (";firma", "Firma", "Saludos cordiales, el equipo de atención a clientes de siempre"),
    (";gracias", "Gracias por escribir", "¡Gracias por escribirnos! Te respondemos hoy mismo."),
    (";dir", "Dirección", "Avenida de los Insurgentes 1234, colonia Del Valle"),
];

impl Gallery {
    fn new() -> Self {
        Self { rows: Glide::default(), bar: Glide::default(), star: false, bird: Arc::new(Image::from_bytes(ImageFormat::SVG, BIRD.to_vec())) }
    }

    fn letters(&self) -> Div {
        column()
            .child(Label::title("Un título de la página"))
            .child(Label::strong("Cuerpo destacado"))
            .child(Label::new("Cuerpo, con lo que tenía la búsqueda en color").marked(Some(29..38)))
            .child(Label::caption("Nota al pie, más pequeña").ink(Ink::Secondary))
            .child(div().flex().items_baseline().gap(GAP).child(Label::code(";fecha").ink(Ink::Accent)).child(Label::strong("Fecha de hoy")).child(Label::caption("Hoy")))
            .children(WORDS.map(Label::new))
            .child(
                div().flex().gap(WIDE).children(
                    [Ink::Text, Ink::Secondary, Ink::Tertiary, Ink::Disabled, Ink::Accent, Ink::Danger, Ink::Caution, Ink::Success]
                        .map(|ink| Label::strong("Ag").ink(ink)),
                ),
            )
            .child(Label::new("Una línea que no cabe entera y termina en puntos suspensivos donde se acaba el sitio").truncate())
            .child(Label::caption("Dos líneas como mucho, para un texto que podría seguir y seguir hasta llenar la página entera sin decir nada nuevo a nadie que lo lea.").lines(2))
    }

    fn buttons(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let row = || div().flex().items_center().gap(GAP);
        column()
            .child(
                row()
                    .child(Button::new("standard", "Cancelar"))
                    .child(Button::new("accent", "Guardar").accent())
                    .child(Button::new("danger", "Borrar").danger().leading(Icon::new(glyph::DELETE)))
                    .child(Button::new("subtle", "Carpetas").subtle().leading(Icon::new(glyph::FOLDER)).trailing(Icon::new(glyph::CHEVRON_DOWN).size(px(12.0)).ink(Ink::Secondary))),
            )
            .child(
                row()
                    .child(Button::new("standard-off", "Cancelar").disabled(true))
                    .child(Button::new("accent-off", "Guardar").accent().disabled(true))
                    .child(Button::new("subtle-off", "Carpetas").subtle().disabled(true)),
            )
            .child(self.bar.under(
                Look::controls(p),
                row()
                    .gap(px(4.0))
                    .child(Button::icon("new", glyph::ADD, "Nueva expansión").action(New).glide(&self.bar, 0))
                    .child(Button::icon("search", glyph::SEARCH, "Buscar").glide(&self.bar, 1))
                    .child(Button::icon("many", glyph::MULTI_SELECT, "Elegir varias").glide(&self.bar, 2))
                    .child(
                        Button::icon("star", if self.star { glyph::STAR_FILLED } else { glyph::STAR }, "Favorita")
                            .toggled(self.star)
                            .glide(&self.bar, 3)
                            .on_click(cx.listener(|gallery, _, _, cx| {
                                gallery.star = !gallery.star;
                                cx.notify();
                            })),
                    )
                    .child(Button::icon("erase", glyph::DELETE, "Borrar").action(Erase).disabled(true).glide(&self.bar, 4))
                    .child(Button::icon("settings", glyph::SETTINGS, "Ajustes").glide(&self.bar, 5)),
            ))
    }

    fn icons(&self) -> Div {
        div().flex().flex_wrap().gap(WIDE).children(ICONS.map(Icon::new)).child(Icon::svg(ARROW)).child(Icon::svg(ARROW).turned(0.25).ink(Ink::Accent))
    }

    fn list(&self, p: &Palette, cx: &App) -> Div {
        let rows = EXPANSIONS.iter().enumerate().map(|(i, (trigger, name, text))| {
            ground::on(self.rows.lit(i, cx), || {
                div()
                    .relative()
                    .text_color(Theme::of(cx).palette.text)
                    .h(px(56.0))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .px(CARD_X)
                    .child(self.rows.target(i))
                    .child(div().flex().items_baseline().gap(GAP).child(Label::code(*trigger).ink(Ink::Accent)).child(Label::strong(*name).truncate()))
                    .child(Label::new(*text).ink(Ink::Secondary).truncate())
            })
        });
        div().child(self.rows.under(Look::rows(p), div().flex().flex_col().children(rows)))
    }
}

fn column() -> Div {
    div().flex().flex_col().gap(GAP)
}

fn words() -> CaptionWords {
    CaptionWords { minimize: "Minimizar".into(), maximize: "Maximizar".into(), restore: "Restaurar".into(), close: "Cerrar".into() }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let card = || div().rounded(RADIUS_LARGE).bg(p.card).border_1().border_color(p.hairline);
        let half = || column().flex_1().min_w_0().gap(SECTION_GAP);
        WindowFrame::new("Khipu", words()).icon(img(self.bird.clone()).size(px(16.0))).child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(SECTION_GAP)
                .p(px(24.0))
                .child(half().child(self.letters()).child(self.icons()))
                .child(
                    half()
                        .child(self.buttons(&p, cx))
                        .child(self.list(&p, cx))
                        .child(card().px(CARD_X).py(CARD_Y).shadow(p.popup_shadow()).child(Label::strong("Una tarjeta")).child(
                            Label::caption("Con su sombra, su borde y una explicación que da la vuelta porque no cabe en una sola línea de la tarjeta.")
                                .ink(Ink::Secondary)
                                .wrap(),
                        ))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(Button::new("token", "Clientes").token().leading(Icon::new(glyph::FOLDER)))
                                .child(Button::new("token-bare", "Favoritas").token().leading(Icon::new(glyph::STAR_FILLED)).words(0.0, px(0.0))),
                        ),
                ),
        )
    }
}

/// Every theme at every scale, at rest, with a row lit, with a button held and with the keyboard on
/// one whose tooltip is out.
#[test]
fn the_gallery_draws_in_every_theme_at_every_scale() {
    let mut cx = studio();
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for scale in SCALES {
            let stage = Stage::open(&mut cx, (1000.0, 640.0), scale, |_, _| Gallery::new());
            stage.point_at(&mut cx, 700.0, 300.0);
            stage.settle(&mut cx);
            let image = stage.shoot(&mut cx);
            assert_eq!(image.width(), (1000.0 * scale) as u32);
            save(&image, &format!("{name}-{}", (scale * 100.0) as u32));
            if scale == 1.5 {
                stage.keys(&mut cx, "tab tab tab tab tab tab");
                stage.play(&mut cx, Duration::from_millis(900));
                save(&stage.shoot(&mut cx), &format!("{name}-keyboard"));
            }
        }
    }
}

// ---- What is measured ----

const FACES: [Face; 5] = [Face::CAPTION, Face::BODY, Face::STRONG, Face::TITLE, Face::CODE];
const HEIGHTS: [f32; 5] = [32.0, 34.0, 36.0, 40.0, 56.0];
const CELL: f32 = 84.0;

fn cell(column: usize, row: usize) -> [f32; 4] {
    let (x, y) = (column as f32 * CELL, row as f32 * CELL);
    [x, y, x + CELL, y + CELL]
}

/// A capital stands in the middle of whatever box its label is centred in, to within the pixel that
/// cannot be halved, in every face, at every scale and at every size of text. A box is never lower than
/// the line in it: it asks for a height and grows, as whatever holds a title does.
#[test]
fn capitals_stand_in_the_middle() {
    let mut cx = studio();
    for text_scale in [1.0, 0.9, 1.35, 1.75, 2.25] {
        cx.update(|cx| Theme { text_scale, ..Theme::default() }.install(cx));
        for scale in SCALES {
            let stage = page(&mut cx, (5.0 * CELL, 5.0 * CELL), scale, |_, _| {
                let boxes = |h: f32| FACES.map(|face| div().size(px(CELL)).child(div().min_h(px(h)).bg(gpui::rgb(0xC0C0C0)).flex().items_center().child(Label::new("H").face(face))));
                div().flex().flex_col().children(HEIGHTS.map(|h| div().flex().children(boxes(h))))
            });
            let image = stage.shoot(&mut cx);
            for (row, height) in HEIGHTS.iter().enumerate() {
                for (column, face) in FACES.iter().enumerate() {
                    let area = cell(column, row);
                    let off = middle(ink(&image, area, scale)).1 - middle(extent(&image, area, scale, 250)).1;
                    assert!(off.abs() <= 0.5, "{face:?} in {height} at {scale}: {off} px from the middle");
                }
            }
        }
    }
}

/// Words of every face stand on one line.
#[test]
fn every_face_shares_the_baseline() {
    let mut cx = studio();
    for scale in SCALES {
        let stage = page(&mut cx, (5.0 * CELL, 5.0 * CELL), scale, |_, _| {
            div().children(HEIGHTS.map(|h| {
                let words = div().flex().items_baseline().children(FACES.map(|face| div().w(px(CELL)).child(Label::new("H").face(face))));
                div().h(px(CELL)).child(div().min_h(px(h)).flex().items_center().child(words))
            }))
        });
        let image = stage.shoot(&mut cx);
        for (row, height) in HEIGHTS.iter().enumerate() {
            let feet = [0, 1, 2, 3, 4].map(|column| ink(&image, cell(column, row), scale)[3]);
            assert!(feet.iter().all(|foot| *foot == feet[0]), "in {height} at {scale}: {feet:?}");
        }
    }
}

/// An icon beside a word has its middle where the word's capitals have theirs, to within the half of a
/// pixel, and an icon button has its icon exactly in its own. Measured on one the font draws in the
/// middle of its em: a «+» or an «×» is an odd number of pixels wide, and leans by a half.
#[test]
fn icons_stand_level_with_words() {
    let mut cx = studio();
    for scale in SCALES {
        let stage = page(&mut cx, (200.0, 64.0), scale, |_, cx| {
            let words = div().h(control_height(cx)).flex().items_center().child(div().w(px(32.0)).child(Icon::new(glyph::VIEW_GRID))).child(Label::new("H"));
            div().flex().flex_col().child(words).child(Button::icon("grid", glyph::VIEW_GRID, "Cuadrícula"))
        });
        let image = stage.shoot(&mut cx);
        let [icon, word, button] = [[0.0, 0.0, 32.0, 32.0], [32.0, 0.0, 64.0, 32.0], [0.0, 32.0, 32.0, 64.0]].map(|area| middle(ink(&image, area, scale)));
        assert!((icon.1 - word.1).abs() <= 0.5, "at {scale}: icon {icon:?}, word {word:?}");
        assert_eq!(button, (16.0 * scale, 48.0 * scale), "at {scale}");
    }
}

/// Tab goes through what can be pressed in the order it is seen, skips what cannot, and comes round
/// again; Shift + Tab goes back.
#[test]
fn tab_goes_in_the_order_it_is_seen() {
    let mut cx = studio();
    let handles: Vec<FocusHandle> = cx.update(|cx| (0..4).map(|_| cx.focus_handle()).collect());
    let shown = handles.clone();
    let stage = page(&mut cx, (400.0, 200.0), 1.0, move |_, _| {
        let buttons = shown.iter().enumerate().map(|(i, handle)| Button::new(i, "Botón").focus(handle).disabled(i == 2));
        div().child(WindowFrame::new("Khipu", words()).children(buttons))
    });
    let on = |cx: &mut TestAppContext| stage.with(cx, |window, _| handles.iter().position(|handle| handle.is_focused(window)));
    let mut order = Vec::new();
    for key in ["tab", "tab", "tab", "tab", "shift-tab", "shift-tab"] {
        stage.keys(&mut cx, key);
        order.push(on(&mut cx));
    }
    assert_eq!(order, [Some(0), Some(1), Some(3), Some(0), Some(3), Some(1)]);
}

/// An open dialog keeps Tab to itself, and gives the keyboard back to what opened it.
#[test]
fn a_dialog_keeps_the_keyboard() {
    let mut cx = studio();
    let handles: Vec<FocusHandle> = cx.update(|cx| (0..4).map(|_| cx.focus_handle()).collect());
    let shown = handles.clone();
    let trap: std::rc::Rc<std::cell::RefCell<Option<Trap>>> = Default::default();
    let open = trap.clone();
    let stage = page(&mut cx, (400.0, 200.0), 1.0, move |_, _| {
        let button = |i: usize| Button::new(i, "Botón").focus(&shown[i]);
        let dialog = open.borrow().as_ref().map(|trap| trap.around(div()).child(button(1)).child(button(2)));
        div().child(WindowFrame::new("Khipu", words()).child(button(0)).children(dialog).child(button(3)))
    });
    let on = |cx: &mut TestAppContext| stage.with(cx, |window, _| handles.iter().position(|handle| handle.is_focused(window)));
    stage.keys(&mut cx, "tab");
    assert_eq!(on(&mut cx), Some(0));
    *trap.borrow_mut() = Some(stage.with(&mut cx, Trap::new));
    stage.draw(&mut cx);
    let mut order = Vec::new();
    for key in ["tab", "tab", "tab", "shift-tab", "shift-tab"] {
        stage.keys(&mut cx, key);
        order.push(on(&mut cx));
    }
    assert_eq!(order, [Some(1), Some(2), Some(1), Some(2), Some(1)]);
    if let Some(trap) = trap.borrow_mut().take() {
        stage.with(&mut cx, |window, cx| trap.release(window, cx));
    }
    assert_eq!(on(&mut cx), Some(0));
}

/// Everything that moves arrives in well under a second and then leaves the window alone: no frame
/// is asked for and no timer is left behind.
#[test]
fn at_rest_nothing_is_drawn() {
    let mut cx = studio();
    let stage = Stage::open(&mut cx, (1000.0, 640.0), 1.0, |_, _| Gallery::new());
    stage.settle(&mut cx);
    // A row, another, a button, the star pressed and let go, and out into the empty page.
    let steps: [(&str, f32, f32); 5] = [("row", 700.0, 215.0), ("next row", 700.0, 330.0), ("button", 540.0, 72.0), ("star", 632.0, 152.0), ("away", 300.0, 620.0)];
    for (what, x, y) in steps {
        stage.point_at(&mut cx, x, y);
        assert!(!stage.settle(&mut cx).is_zero(), "{what}: nothing moved");
        if what == "star" {
            stage.press(&mut cx, x, y);
            stage.settle(&mut cx);
            stage.let_go(&mut cx, x, y);
            assert!(stage.view.read_with(&cx, |gallery, _| gallery.star));
        }
        assert!(stage.settle(&mut cx) < Duration::from_millis(700), "{what} takes too long");
        cx.advance_clock(Duration::from_secs(5));
        stage.settle(&mut cx);
        cx.advance_clock(Duration::from_secs(5));
        cx.run_until_parked();
        assert!(!cx.run_frame(), "{what}: a frame at rest");
    }
}

/// With Windows' animations off, everything is where it is going in the first picture.
#[test]
fn without_animations_everything_is_there_at_once() {
    let mut cx = studio();
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut presence = Presence::default();
    presence.show("menu");
    let rest = |cx: &TestAppContext| {
        cx.run_until_parked_with_frame();
        assert!(!cx.run_frame(), "something is still on its way");
    };
    let stage = page(&mut cx, (300.0, 100.0), 1.0, move |window, cx| {
        let shown = presence.frame(window, cx).map(|(what, phase)| (*what, phase));
        assert_eq!(shown, Some(("menu", 1.0)));
        let letters = Label::new("Hola, qué tal").letters("letters", Letters::Arrive(Duration::from_millis(200)));
        div().flex().flex_col().child(letters).child(Button::new("button", "Botón"))
    });
    let first = stage.shoot(&mut cx);
    rest(&cx);
    ink(&first, [0.0, 0.0, 120.0, 20.0], 1.0);
    stage.point_at(&mut cx, 30.0, 40.0);
    stage.draw(&mut cx);
    let lit = stage.shoot(&mut cx);
    rest(&cx);
    assert!(lit != first);
    stage.draw(&mut cx);
    assert!(stage.shoot(&mut cx) == lit);
}

/// What was searched for stands out in every theme, those whose accent is the ink of the words too,
/// and a contrast theme does it with nothing but that ink.
#[test]
fn what_is_marked_can_be_told() {
    let mut cx = studio();
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        let shot = |cx: &mut TestAppContext, marks: Option<std::ops::Range<usize>>| {
            let words = move || Label::new("Saludo").ink(Ink::Text).marked(marks.clone());
            let stage = page(cx, (120.0, 40.0), 1.5, move |_, _| div().child(div().size_full().bg(palette.window).p(px(10.0)).child(words())));
            stage.shoot(cx)
        };
        let (plain, marked) = (shot(&mut cx, None), shot(&mut cx, Some(1..4)));
        let differ = plain.pixels().zip(marked.pixels()).filter(|(a, b)| a != b).count();
        save(&marked, &format!("marked-{name}"));
        assert!(differ >= 20, "{name}: only {differ} pixels say it");
    }
}

/// A pill in a label is a chip level with its capitals, whose ends hold the room of the marks that
/// are not seen. It wraps with the text, and where the text is cut the chip ends round.
#[test]
fn pills_stand_level_in_a_label() {
    const TEXT: &str = "Hola [[A NIVEL]], nos vemos el [[DIA DE LA SEMANA]] en la oficina.";
    let pills = [5..16, 31..51];
    assert_eq!(pills.clone().map(|pill| &TEXT[pill]), ["[[A NIVEL]]", "[[DIA DE LA SEMANA]]"]);
    let mut cx = studio();
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for scale in SCALES {
            let (own, look) = (pills.clone(), palette);
            let stage = page(&mut cx, (460.0, 140.0), scale, move |_, _| {
                let label = || Label::new(TEXT).pills(own.clone()).marked([0..4, 33..36]);
                let column = div().size_full().bg(look.window).text_color(look.text).p(px(10.0)).flex().flex_col().gap(px(10.0));
                let column = column.child(label()).child(div().w(px(230.0)).child(label().truncate()));
                div().child(column.child(div().w(px(180.0)).child(label().lines(2))))
            });
            let shot = stage.shoot(&mut cx);
            save(&shot, &format!("pills-{name}-{scale}"));
            if name != "light" {
                continue;
            }
            // «Hola» ends before 38 and the chip begins there: its fill is pale, and its letters dark.
            let chip = extent(&shot, [38.0, 4.0, 110.0, 36.0], scale, 250);
            let capitals = ink(&shot, [52.0, 4.0, 98.0, 36.0], scale);
            let off = middle(chip).1 - middle(capitals).1;
            assert!(off.abs() <= 1.0, "at {scale} the letters are {off} px off the middle of the chip");
            let (left, right) = (capitals[0] - chip[0], chip[2] - capitals[2]);
            assert!(left > 5.0 * scale && right > 5.0 * scale, "{left} and {right} px at the ends");
        }
    }
}

/// Letters that have arrived are the plain line, pixel for pixel; on the way they are not, and a
/// line that has left is gone. Hindi, whose letters join, included.
#[test]
fn letters_end_as_the_line_itself() {
    let mut cx = studio();
    for (scale, palette) in [(1.0, Palette::light([0x00, 0x5F, 0xB8])), (1.25, Palette::khipu())] {
        cx.update(|cx| put_on(palette, cx));
        for text in WORDS {
            let mode = std::rc::Rc::new(std::cell::Cell::new(Some(Letters::Arrive(Duration::ZERO))));
            let shown = mode.clone();
            let stage = page(&mut cx, (260.0, 60.0), scale, move |_, _| {
                let label = Label::new(text).marked(text.find(' ').map(|end| 0..end)).wrap();
                div().child(match shown.get() {
                    Some(letters) => label.letters("letters", letters),
                    None => label,
                })
            });
            stage.play(&mut cx, Duration::from_millis(120));
            let halfway = stage.shoot(&mut cx);
            assert!(stage.settle(&mut cx) < Duration::from_millis(900));
            let arrived = stage.shoot(&mut cx);
            mode.set(None);
            stage.draw(&mut cx);
            let plain = stage.shoot(&mut cx);
            assert!(arrived == plain, "{text} at {scale}");
            assert!(halfway != plain, "{text} at {scale}: nothing moved");
            mode.set(Some(Letters::Arrive(Duration::ZERO)));
            stage.draw(&mut cx);
            stage.settle(&mut cx);
            mode.set(Some(Letters::Leave));
            stage.draw(&mut cx);
            assert!(stage.settle(&mut cx) < Duration::from_millis(500));
            assert!(stage.shoot(&mut cx).pixels().all(|p| p.0[0] == 255), "{text}: something stayed");
        }
    }
}

/// The ring of the keyboard changes nothing inside the button it is round, and its tooltip, with
/// its keys, comes after a moment and not before.
#[test]
fn the_keyboard_shows_where_it_is_and_what_that_is() {
    let mut cx = studio();
    let stage = page(&mut cx, (300.0, 120.0), 1.5, |_, _| {
        div().child(WindowFrame::new("Khipu", words()).child(div().p(px(16.0)).flex().child(Button::new("new", "Nueva").action(New))))
    });
    let part = |image: &RgbaImage, [x0, y0, x1, y1]: [f32; 4]| {
        let [x0, y0, x1, y1] = [x0, y0, x1, y1].map(|edge| (edge * 1.5) as u32);
        image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image()
    };
    let (button, under) = ([20.0, 50.0, 76.0, 78.0], [0.0, 86.0, 200.0, 120.0]);
    let before = stage.shoot(&mut cx);
    stage.keys(&mut cx, "tab");
    stage.play(&mut cx, Duration::from_millis(400));
    let ring = stage.shoot(&mut cx);
    assert!(ring != before, "no ring");
    assert!(part(&ring, button) == part(&before, button), "the ring moved the button");
    assert!(part(&ring, under) == part(&before, under), "the tooltip came too soon");
    stage.play(&mut cx, Duration::from_millis(400));
    assert!(part(&stage.shoot(&mut cx), under) != part(&before, under), "no tooltip");
    // Using the pointer elsewhere takes both away.
    stage.point_at(&mut cx, 280.0, 60.0);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == before);
}

/// The caption buttons light up as Windows' own do, the last one in its red with a white cross.
#[test]
fn the_caption_buttons_light_up() {
    let mut cx = studio();
    let stage = page(&mut cx, (300.0, 60.0), 2.0, |_, _| div().child(WindowFrame::new("Khipu", words())));
    let colors = |cx: &mut TestAppContext, x: f32| {
        stage.point_at(cx, x, 16.0);
        stage.settle(cx);
        let image = stage.shoot(cx);
        save(&image, &format!("caption-{x}"));
        let at = |x: f32, y: f32| image.get_pixel((x * 2.0) as u32, (y * 2.0) as u32).0;
        (at(x - 20.0, 4.0), at(x, 16.0))
    };
    assert_eq!(colors(&mut cx, 277.0), ([0xC4, 0x2B, 0x1C, 0xFF], [0xFF; 4]));
    let page = Theme::default().palette.window.to_rgb();
    assert!(f32::from(colors(&mut cx, 231.0).0[0]) < page.r * 255.0, "maximize does not light up");
}

#[test]
fn keys_are_written_as_windows_writes_them() {
    let mut cx = studio();
    let stage = page(&mut cx, (100.0, 100.0), 1.0, |_, _| div());
    let written = stage.with(&mut cx, |_, cx| {
        [&New as &dyn gpui::Action, &Erase, &Close].map(|action| keys::shortcut(action, cx).unwrap_or_default().to_string())
    });
    assert_eq!(written, ["Ctrl+N", "Mayús+Supr", "Esc"]);
    // The last one bound is the one in a menu, and the first of all of them.
    let all = stage.with(&mut cx, |_, cx| {
        cx.bind_keys([gpui::KeyBinding::new("ctrl-t", New, None)]);
        assert_eq!(keys::shortcut(&New, cx).as_deref(), Some("Ctrl+T"));
        keys::shortcuts(&New, cx)
    });
    assert_eq!(all, ["Ctrl+T", "Ctrl+N"]);
}

/// Everything in motion, a frame at a time and one under another: letters arriving, turned back
/// halfway and leaving; the highlight crossing a bar; a star held, let go and on. Nothing in
/// motion is ever drawn outside the room it has.
#[test]
fn motion_stays_in_its_room() {
    const ROOM: [f32; 4] = [20.0, 20.0, 240.0, 64.0];
    let mut cx = studio();
    for (name, palette) in themes().into_iter().take(2) {
        cx.update(|cx| put_on(palette, cx));
        let (bar, star) = (Glide::default(), std::rc::Rc::new(std::cell::Cell::new(false)));
        let mode = std::rc::Rc::new(std::cell::Cell::new(Letters::Arrive(Duration::ZERO)));
        let (shown, starred) = (mode.clone(), star.clone());
        let stage = page(&mut cx, (260.0, 84.0), 2.0, move |_, cx| {
            let p = Theme::of(cx).palette;
            let turn = starred.clone();
            let on = starred.get();
            let star = Button::icon("star", if on { glyph::STAR_FILLED } else { glyph::STAR }, "Favorita")
                .toggled(on)
                .glide(&bar, 2)
                .on_click(move |_, window, _| {
                    turn.set(!turn.get());
                    window.refresh();
                });
            let buttons = div()
                .flex()
                .child(Button::icon("search", glyph::SEARCH, "Buscar").glide(&bar, 0))
                .child(Button::icon("many", glyph::MULTI_SELECT, "Elegir varias").glide(&bar, 1))
                .child(star);
            let line = Label::new("Se borró").marked(Some(3..9)).letters("line", shown.get());
            let room = div().size_full().flex().items_center().justify_between().bg(p.window).text_color(p.text);
            div().p(px(20.0)).child(room.child(line).child(bar.under(Look::controls(&p), buttons)))
        });
        let mut film: Vec<RgbaImage> = Vec::new();
        let mut roll = |cx: &mut TestAppContext, frames: usize| {
            for _ in 0..frames {
                let image = stage.shoot(cx);
                for (x, y, p) in image.enumerate_pixels() {
                    let inside = (ROOM[0] * 2.0..ROOM[2] * 2.0).contains(&(x as f32)) && (ROOM[1] * 2.0..ROOM[3] * 2.0).contains(&(y as f32));
                    assert!(inside || p.0[..3] == [255; 3], "{name}: something drawn at {x}, {y}, outside its room");
                }
                film.push(image::imageops::crop_imm(&image, 40, 40, 440, 88).to_image());
                stage.play(cx, FRAME * 2);
            }
        };
        roll(&mut cx, 8);
        mode.set(Letters::Leave);
        stage.draw(&mut cx);
        roll(&mut cx, 4);
        mode.set(Letters::Arrive(Duration::ZERO));
        stage.draw(&mut cx);
        stage.point_at(&mut cx, 160.0, 42.0);
        roll(&mut cx, 8);
        stage.point_at(&mut cx, 224.0, 42.0);
        roll(&mut cx, 6);
        stage.press(&mut cx, 224.0, 42.0);
        roll(&mut cx, 4);
        stage.let_go(&mut cx, 224.0, 42.0);
        assert!(star.get());
        roll(&mut cx, 18);
        let mut strip = RgbaImage::new(440 * 6, 88 * 8);
        for (i, frame) in film.iter().enumerate() {
            image::imageops::replace(&mut strip, frame, (i / 8) as i64 * 440, (i % 8) as i64 * 88);
        }
        save(&strip, &format!("motion-{name}"));
    }
}
