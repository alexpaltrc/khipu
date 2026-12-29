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

//! The corners of the controls: what they do when what they show changes under the pointer, under a
//! held button or under the keyboard, and what is heard and seen of them where it is easy to forget.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::accesskit::Node;
use gpui::{Role, ScrollDelta, ScrollHandle, point};

use super::*;
use crate::ground;
use crate::studio::Page;
use crate::motion::{Cascade, risen};
use crate::{Card, CardRow, Count, Dialog, Editor, Expander, Flyout, Item, Line, Menu, Modal, Place, Popup, Scrolling, Segmented, Select, Switch, TextField, Notice, Tone};

/// A page of 400 by 300 with a menu open near its corner, its first line from 20 to 52 down.
fn menu(cx: &mut TestAppContext, lines: impl Fn(Menu) -> Menu + 'static) -> (Stage<Page>, Popup) {
    let (kept, lines) = (Rc::new(RefCell::new(None)), Rc::new(lines));
    let popup = kept.clone();
    let stage = page(cx, (400.0, 300.0), 1.0, move |window, cx| {
        let popup = Popup::keyed("menu".into(), window, cx);
        let lines = lines.clone();
        *kept.borrow_mut() = Some(popup.clone());
        div().children(popup.menu(Place::below().width(px(200.0)), window, cx, move |menu, _, _| lines(menu)))
    });
    let popup = popup.borrow().clone().unwrap_or_else(|| panic!("no popup"));
    stage.point_at(cx, 350.0, 250.0);
    stage.with(cx, |window, cx| popup.open_at(at(16.0, 16.0), window, cx));
    stage.settle(cx);
    (stage, popup)
}

type Done = Rc<RefCell<Vec<&'static str>>>;

fn lit(popup: &Popup, cx: &TestAppContext) -> Option<usize> {
    popup.0.read_with(cx, |state, _| state.lines.lit())
}

/// What Enter does is what is seen lit: nothing once the pointer has gone, and what the arrows lit
/// wherever the pointer is.
#[test]
fn enter_runs_what_is_seen_lit() {
    let mut cx = studio();
    let done = Done::default();
    let said = done.clone();
    let (stage, _) = menu(&mut cx, move |menu| {
        menu.items(["Copiar", "Borrar"].map(|name| {
            let said = said.clone();
            Item::new(name).stays().on_pick(move |_, _, _| said.borrow_mut().push(name))
        }))
    });
    let unlit = stage.shoot(&mut cx);
    stage.point_at(&mut cx, 60.0, 68.0);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) != unlit);
    stage.point_at(&mut cx, 350.0, 250.0);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == unlit);
    stage.keys(&mut cx, "enter");
    assert!(done.borrow().is_empty(), "ran {:?}, which was not lit", done.borrow());

    stage.keys(&mut cx, "down down");
    stage.settle(&mut cx);
    let second = stage.shoot(&mut cx);
    stage.point_at(&mut cx, 340.0, 240.0);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == second, "it went out");
    stage.keys(&mut cx, "enter");
    assert_eq!(*done.borrow(), ["Borrar"]);
}

/// A menu is made anew in every frame, so the lit line may no longer be there.
#[test]
fn a_menu_can_lose_the_line_that_is_lit() {
    let mut cx = studio();
    let count = Rc::new(Cell::new(6));
    let shown = count.clone();
    let (stage, popup) = menu(&mut cx, move |menu| menu.items((0..shown.get()).map(|i| Item::new(format!("Carpeta {i}")).stays())));
    for (key, then) in [("left", None), ("x", None), ("enter", None), ("down", Some(0)), ("up", Some(1))] {
        count.set(6);
        stage.draw(&mut cx);
        stage.keys(&mut cx, "end");
        assert_eq!(lit(&popup, &cx), Some(5));
        count.set(2);
        stage.draw(&mut cx);
        stage.keys(&mut cx, key);
        assert_eq!(lit(&popup, &cx), then, "after {key}");
    }
}

/// A page of 600 by 400 with a button and, over it, an open dialog.
fn asking(cx: &mut TestAppContext, fill: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static) -> (Stage<Page>, Rc<RefCell<Modal<()>>>) {
    let modal = Rc::new(RefCell::new(Modal::default()));
    let kept = modal.clone();
    let stage = page(cx, (600.0, 400.0), 1.0, move |window, cx| {
        let stage = kept.borrow_mut().frame(window, cx).map(|(_, stage)| stage);
        let close = kept.clone();
        let dialog = stage.map(|stage| {
            let dialog = Dialog::new("dialog", "Importar expansiones", stage).on_dismiss(move |_, window, cx| {
                close.borrow_mut().close(window, cx);
                window.refresh();
            });
            fill(dialog, window, cx)
        });
        div().child(WindowFrame::new("Khipu", words()).child(Button::new("behind", "Detrás")).children(dialog))
    });
    stage.with(cx, |window, cx| modal.borrow_mut().open((), window, cx));
    stage.draw(cx);
    stage.settle(cx);
    (stage, modal)
}

/// The button the keyboard is on can be turned off, as it is once pressed, and the keyboard stays in
/// the dialog.
#[test]
fn a_dialog_keeps_the_keyboard_when_its_button_goes() {
    let mut cx = studio();
    let working = Rc::new(Cell::new(false));
    let off = working.clone();
    let (stage, modal) = asking(&mut cx, move |dialog, _, _| {
        dialog.action(Button::new("go", "Importar").accent().disabled(off.get())).action(Button::new("no", "Cancelar"))
    });
    stage.keys(&mut cx, "tab");
    assert_eq!(stage.focused_name(&mut cx), "Importar");
    working.set(true);
    stage.draw(&mut cx);
    stage.draw(&mut cx);
    assert_eq!(stage.focused_name(&mut cx), "Importar expansiones");
    stage.keys(&mut cx, "tab");
    assert_eq!(stage.focused_name(&mut cx), "Cancelar");
    stage.keys(&mut cx, "escape");
    assert!(!modal.borrow().is_open());
}

/// In a dialog, Enter and Space on a line are the line's.
#[test]
fn a_line_with_the_keyboard_answers_enter() {
    let mut cx = studio();
    let (done, glide) = (Done::default(), Glide::default());
    let said = done.clone();
    let (stage, _) = asking(&mut cx, move |dialog, _, cx| {
        let (line, main) = (said.clone(), said.clone());
        let item = Item::new("Trabajo").on_pick(move |_, _, _| line.borrow_mut().push("line"));
        let list = glide.under(Look::controls(&Theme::of(cx).palette), Line::new("work", item, &glide, 0).tabbed());
        dialog.child(list).on_accept(move |_, _, _| main.borrow_mut().push("accept"))
    });
    stage.keys(&mut cx, "tab enter space");
    assert_eq!(*done.borrow(), ["line", "line"]);
}

/// What is inside a topic is its own, though another holds something of the same name.
#[test]
fn two_topics_can_hold_the_same_things() {
    let mut cx = studio();
    let glide = Glide::default();
    let stage = page(&mut cx, (400.0, 300.0), 1.0, move |_, cx| {
        let topics = ["uno", "dos"].into_iter().enumerate().map(|(i, name)| Expander::new(name, name, true, &glide, i).child(div().flex().child(Button::new("more", "Ver más"))));
        div().child(glide.under(Look::controls(&Theme::of(cx).palette), div().flex().flex_col().children(topics)))
    });
    stage.point_at(&mut cx, 60.0, 66.0);
    stage.settle(&mut cx);
}

/// Where the keyboard goes, the page follows, with some of what comes next in sight. Once there, the
/// page is whoever moves it, and pressing something already in sight moves nothing.
#[test]
fn the_page_follows_the_keyboard() {
    let mut cx = studio();
    let handle = ScrollHandle::new();
    let kept = handle.clone();
    let stage = page(&mut cx, (300.0, 168.0), 1.0, move |_, _| {
        let buttons = (0..20).map(|i| Button::new(("button", i as usize), format!("Botón {i}")));
        div().flex().flex_col().child(Scrolling::new("page", &handle).flex_1().child(div().flex().flex_col().items_start().gap(GAP).p(GAP).children(buttons)))
    });
    let place = |button: f32| {
        let top = 8.0 + button * 40.0 + f32::from(kept.offset().y);
        (top, 168.0 - top - 32.0)
    };
    stage.keys(&mut cx, "tab tab tab");
    stage.settle(&mut cx);
    assert_eq!(kept.offset().y, px(0.0), "it was already in sight");
    for _ in 3..11 {
        stage.keys(&mut cx, "tab");
    }
    stage.settle(&mut cx);
    let (above, below) = place(10.0);
    assert!(above > 8.0 && (8.0..60.0).contains(&below), "{above} above and {below} below");
    let there = kept.offset().y;
    stage.wheel(&mut cx, 100.0, 80.0, ScrollDelta::Lines(point(0.0, -3.0)));
    stage.settle(&mut cx);
    stage.draw(&mut cx);
    stage.settle(&mut cx);
    assert!(kept.offset().y < there, "it came back");
    stage.tab_to(&mut cx, "Botón 0");
    stage.settle(&mut cx);
    assert_eq!(kept.offset().y, px(0.0));
}

/// In a contrast theme a button is only ever the user's own colours, and says it is hovered by taking
/// them the other way round.
#[test]
fn the_main_button_keeps_to_the_colours_of_a_contrast_theme() {
    let mut cx = studio();
    for (name, palette) in themes().into_iter().filter(|(_, palette)| palette.contrast) {
        cx.update(|cx| put_on(palette, cx));
        let stage = page(&mut cx, (120.0, 48.0), 1.0, |_, _| div().p(GAP).flex().child(Button::new("save", "Guardar").accent()));
        let own = [palette.accent_fill, palette.on_accent].map(|color| {
            let c = color.to_rgb();
            [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
        });
        let look = |cx: &mut TestAppContext| {
            let image = stage.shoot(cx);
            // Inside the edge, and between it and the letters.
            [[14, 9], [14, 24]].map(|[x, y]| {
                let [r, g, b, _] = image.get_pixel(x, y).0;
                assert!(own.contains(&[r, g, b]), "{name}: {:?} is none of its colours", [r, g, b]);
                [r, g, b]
            })
        };
        let rest = look(&mut cx);
        stage.point_at(&mut cx, 40.0, 24.0);
        for _ in 0..30 {
            stage.play(&mut cx, FRAME);
            look(&mut cx);
        }
        assert_eq!(rest, [own[0], own[0]]);
        assert_eq!(look(&mut cx), [own[0], own[1]]);
        stage.press(&mut cx, 40.0, 24.0);
        for _ in 0..30 {
            stage.play(&mut cx, FRAME);
            look(&mut cx);
        }
    }
}

/// On the colour of what is chosen a contrast theme has one ink, and every word and icon there takes
/// it: nothing is any other colour than those two and what lies between them.
#[test]
fn what_is_chosen_has_one_ink_in_a_contrast_theme() {
    let mut cx = studio();
    for (name, palette) in themes().into_iter().filter(|(_, palette)| palette.contrast) {
        cx.update(|cx| put_on(palette, cx));
        let stage = page(&mut cx, (260.0, 200.0), 2.0, |_, cx| {
            div().size_full().child(ground::on(true, || {
                let p = Theme::of(cx).palette;
                let inks = [Ink::Text, Ink::Secondary, Ink::Tertiary, Ink::Accent, Ink::Danger, Ink::Success];
                div().size_full().bg(p.window).text_color(p.text).flex().flex_col().gap(GAP).children(inks.map(|ink| {
                    div().flex().gap(GAP).child(Icon::new(glyph::CLOSE).ink(ink)).child(Icon::new(glyph::CLOSE)).child(Label::new("Saludo").ink(ink)).child(Label::new("Saludo"))
                }))
            }))
        });
        let image = stage.shoot(&mut cx);
        save(&image, &format!("chosen-{name}"));
        let [ground, ink] = [palette.accent_fill, palette.on_accent].map(|color| {
            let c = color.to_rgb();
            [c.r, c.g, c.b].map(|v| v * 255.0)
        });
        let mut inked = 0;
        for pixel in image.pixels() {
            let far = |from: [f32; 3]| (0..3).map(|i| (f32::from(pixel.0[i]) - from[i]).powi(2)).sum::<f32>().sqrt();
            let apart = (0..3).map(|i| (ground[i] - ink[i]).powi(2)).sum::<f32>().sqrt();
            // Letters are smoothed a little off the straight line between the two.
            assert!(far(ground) + far(ink) < apart * 1.05 + 4.0, "{name}: {:?}", pixel.0);
            inked += usize::from(far(ink) < 8.0);
        }
        assert!(inked > 200, "{name}: only {inked}");
    }
}

/// Words on a button, on a field and on a card can be read in a contrast theme whose buttons are the
/// other way round from its windows, and its edges are seen.
#[test]
fn a_contrast_theme_of_two_halves_can_be_read() {
    let mut cx = studio();
    let split = themes().into_iter().find(|(name, _)| *name == "split").unwrap_or_else(|| panic!("no such theme")).1;
    cx.update(|cx| put_on(split, cx));
    let stage = Stage::open(&mut cx, (200.0, 330.0), 2.0, |window, cx| Halves(cx.new(|cx| Editor::line(window, cx).with_text("Hola"))));
    let image = stage.shoot(&mut cx);
    save(&image, "contrast-halves");
    let row = |y: f32| y * 40.0 + 8.0;
    let kinds = |[x, y, w, h]: [f32; 4]| {
        let part = image::imageops::crop_imm(&image, (x * 2.0) as u32, (y * 2.0) as u32, (w * 2.0) as u32, (h * 2.0) as u32).to_image();
        let count = |f: fn(u8) -> bool| part.pixels().filter(|pixel| f(pixel.0[0])).count();
        (count(|v| v < 60), count(|v| v > 200))
    };
    for (what, area) in [
        ("the words of a button", [14.0, row(0.0) + 6.0, 60.0, 20.0]),
        ("the words of one that erases", [14.0, row(1.0) + 6.0, 60.0, 20.0]),
        ("what a drop-down says", [14.0, row(2.0) + 6.0, 60.0, 20.0]),
        ("its arrow", [120.0, row(2.0) + 6.0, 30.0, 20.0]),
        ("what is not chosen", [60.0, row(3.0) + 6.0, 30.0, 20.0]),
        ("the knob of a switch", [14.0, row(4.0) + 2.0, 12.0, 14.0]),
        ("the words of a field", [14.0, row(5.0) + 6.0, 40.0, 20.0]),
        ("the edge of a field", [60.0, row(5.0) - 2.0, 40.0, 8.0]),
        ("the words of a card", [22.0, row(6.0) + 6.0, 100.0, 30.0]),
    ] {
        let (dark, light) = kinds(area);
        assert!(dark > 8 && light > 8, "{what}: {dark} dark and {light} light");
    }
}

struct Halves(gpui::Entity<Editor>);

impl Render for Halves {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let row = || div().h(px(32.0)).flex().items_center();
        let rows = column()
            .p(GAP)
            .child(row().child(Button::new("no", "Cancelar")))
            .child(row().child(Button::new("erase", "Borrar").danger()))
            .child(row().w(px(140.0)).child(Select::new("language", "Idioma", ["Español"], Some(0))))
            .child(row().child(Segmented::new("size", "Tamaño", ["Uno", "Dos"], Some(0))))
            .child(row().items_start().child(Switch::new("on", "Avisar", false)))
            .child(row().child(TextField::new(&self.0, "Nombre")))
            .child(Card::default().child(CardRow::new("Idioma").about("El de la aplicación")));
        Face::BODY.on(rows, cx).size_full().bg(p.window).text_color(p.text)
    }
}

/// The knob of a switch has as much of the track over it as under it, however it stands.
#[test]
fn the_knob_is_in_the_middle_of_its_track() {
    let mut cx = studio();
    for scale in SCALES {
        for on in [false, true] {
            let stage = page(&mut cx, (40.0, 60.0), scale, move |_, _| div().child(div().h(px(20.0)).child(Switch::new("switch", "Avisar", on))));
            for hovered in [false, true] {
                if hovered {
                    stage.point_at(&mut cx, 20.0, 10.0);
                    stage.settle(&mut cx);
                }
                let image = stage.shoot(&mut cx);
                let (x, tall) = (((if on { 30.0 } else { 10.0 }) * scale) as u32, (20.0 * scale) as u32);
                let shade = |y: u32| i32::from(image.get_pixel(x, y).0[0]);
                let knob = shade(tall / 2);
                for near in [30, 60, 100] {
                    // From its middle out, so that the edge of the track is never taken for it.
                    let is_knob = |y: &u32| (shade(*y) - knob).abs() < near;
                    let up = (0..tall / 2).rev().take_while(is_knob).count() as u32;
                    let down = (tall / 2..tall).take_while(is_knob).count() as u32;
                    let air = (tall / 2 - up, tall - tall / 2 - down);
                    assert!(air.0 == air.1 && air.0 > 0, "{air:?} at {scale}, on {on}, hovered {hovered}");
                }
            }
        }
    }
}

/// A card that is still coming is never seen through its shadow, and one that leaves drops the shadow
/// first.
#[test]
fn a_shadow_waits_for_its_card() {
    let mut cx = studio();
    let (stage, modal) = asking(&mut cx, |dialog, _, _| dialog.child(div().h(px(80.0))));
    // On the card, on the page far from it, and on the page right under it.
    let shades = |cx: &mut TestAppContext| {
        let image = stage.shoot(cx);
        [(110, 200), (20, 390), (300, 306)].map(|(x, y)| i32::from(image.get_pixel(x, y).0[0]))
    };
    let [whole, far, near] = shades(&mut cx);
    assert!(near < far - 4, "it has no shadow when it is there");
    stage.with(&mut cx, |window, cx| {
        modal.borrow_mut().close(window, cx);
        window.refresh();
    });
    let mut faded = 0;
    for i in 0..12 {
        stage.play(&mut cx, FRAME);
        let [card, far, near] = shades(&mut cx);
        if card != whole {
            faded += 1;
            assert!((far - near).abs() <= 1, "frame {i}: under a card that is half gone, {near} on a page of {far}");
        }
    }
    assert!(faded > 1);
}

/// The thumb is let go when what it scrolls stops scrolling, and when the button is not held after
/// all.
#[test]
fn the_thumb_is_not_held_for_ever() {
    let mut cx = studio();
    let (handle, height) = (ScrollHandle::new(), Rc::new(Cell::new(1000.0)));
    let (kept, tall) = (handle.clone(), height.clone());
    let stage = page(&mut cx, (300.0, 200.0), 1.0, move |_, _| {
        div().flex().flex_col().child(Scrolling::new("page", &handle).flex_1().child(div().h(px(tall.get()))))
    });
    let take = |cx: &mut TestAppContext| {
        stage.point_at(cx, 294.0, 10.0);
        stage.settle(cx);
        stage.press(cx, 294.0, 10.0);
        stage.drag(cx, 294.0, 14.0);
        assert!(kept.offset().y < px(0.0), "it was not taken");
    };
    take(&mut cx);
    height.set(100.0);
    stage.draw(&mut cx);
    stage.let_go(&mut cx, 294.0, 14.0);
    height.set(1000.0);
    stage.draw(&mut cx);
    stage.drag(&mut cx, 200.0, 150.0);
    assert_eq!(kept.offset().y, px(0.0), "content that came back");
    take(&mut cx);
    let there = kept.offset().y;
    stage.point_at(&mut cx, 200.0, 150.0);
    assert_eq!(kept.offset().y, there, "let go outside the window");
}

/// A click leaves the keyboard on what was clicked, a switch included.
#[test]
fn a_click_brings_the_keyboard() {
    let mut cx = studio();
    let stage = page(&mut cx, (300.0, 100.0), 1.0, |_, _| div().flex().child(Button::new("one", "Uno")).child(Switch::new("two", "Dos", true)));
    stage.click(&mut cx, 20.0, 16.0);
    assert_eq!(stage.focused_name(&mut cx), "Uno");
    stage.click(&mut cx, 70.0, 10.0);
    assert_eq!(stage.focused_name(&mut cx), "Dos");
}

/// Turned off while it is held, a button does not come back pressed.
#[test]
fn a_button_turned_off_is_let_go() {
    let mut cx = studio();
    let off = Rc::new(Cell::new(false));
    let is_off = off.clone();
    let stage = page(&mut cx, (200.0, 100.0), 1.0, move |_, _| div().flex().child(Button::new("one", "Uno").disabled(is_off.get())));
    let rest = stage.shoot(&mut cx);
    stage.point_at(&mut cx, 20.0, 16.0);
    stage.press(&mut cx, 20.0, 16.0);
    stage.settle(&mut cx);
    off.set(true);
    stage.draw(&mut cx);
    stage.let_go(&mut cx, 20.0, 16.0);
    off.set(false);
    stage.draw(&mut cx);
    stage.point_at(&mut cx, 150.0, 90.0);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == rest);
}

// ---- What Narrator hears ----

fn of_role(stage: &Stage<Page>, cx: &mut TestAppContext, role: Role) -> Vec<Node> {
    stage.told(cx).nodes.into_iter().map(|(_, node)| node).filter(|node| node.role() == role).collect()
}

/// The list of a drop-down is a list with one chosen, and a menu is called like its button.
#[test]
fn what_opens_says_what_it_is() {
    let mut cx = studio();
    let stage = page(&mut cx, (300.0, 300.0), 1.0, |_, _| {
        let more = Flyout::new(Button::icon("more", glyph::MORE, "Más")).menu(|menu, _, _| menu.item(Item::new("Copiar")));
        div().flex().child(div().w(px(160.0)).child(Select::new("language", "Idioma", ["Español", "English"], Some(1)))).child(more)
    });
    stage.click(&mut cx, 40.0, 16.0);
    let list = of_role(&stage, &mut cx, Role::ListBox);
    assert_eq!(list.iter().map(|node| node.label()).collect::<Vec<_>>(), [Some("Idioma")]);
    let options: Vec<_> = of_role(&stage, &mut cx, Role::ListBoxOption).iter().map(|node| (node.label().map(str::to_owned), node.is_selected())).collect();
    assert_eq!(options, [(Some("Español".into()), Some(false)), (Some("English".into()), Some(true))]);
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    stage.click(&mut cx, 176.0, 16.0);
    assert_eq!(of_role(&stage, &mut cx, Role::Menu).iter().map(|node| node.label()).collect::<Vec<_>>(), [Some("Más")]);
}

/// What a dialog says is read as it opens and can be read again by itself, without the names of its
/// buttons; an explanation is heard at its control, and a notice is one.
#[test]
fn what_is_not_a_name_is_heard_too() {
    let mut cx = studio();
    let topics = Glide::default();
    let (stage, _) = asking(&mut cx, move |dialog, _, _| {
        dialog
            .about("De una copia de seguridad")
            .child(Label::new("Se reemplazan las que ya tienes").wrap())
            .child(CardRow::new("Avisar").about("Solo la primera vez").control(Switch::new("tell", "Avisar", true)))
            .child(CardRow::new("Sin control").about("Pero con explicación"))
            .child(Notice::new(Tone::Error).child(Label::strong("Se perderán 3")).child(Label::new("No hay vuelta atrás")))
            .child(Expander::new("more", "Saber más", true, &topics, 0).child(Label::new("La copia es de ayer").wrap()))
            .action(Button::new("go", "Importar").accent())
    });
    let said = ["De una copia de seguridad", "Se reemplazan las que ya tienes", "Sin control", "Pero con explicación", "Se perderán 3", "No hay vuelta atrás"];
    let dialog = of_role(&stage, &mut cx, Role::Dialog);
    let whole = [&said[..], &["La copia es de ayer"]].concat().join("\n");
    assert_eq!(dialog.iter().map(|node| (node.label(), node.description())).collect::<Vec<_>>(), [(Some("Importar expansiones"), Some(whole.as_str()))]);
    let labels = of_role(&stage, &mut cx, Role::Label);
    for words in said.iter().chain(&["La copia es de ayer"]) {
        assert_eq!(labels.iter().filter(|node| node.label() == Some(words)).count(), 1, "{words}");
    }
    let heard = |cx: &mut TestAppContext, name: &str| stage.heard(cx, name).unwrap_or_else(|| panic!("«{name}» is not told"));
    let switch = heard(&mut cx, "Avisar");
    assert_eq!((switch.role(), switch.description()), (Role::Switch, Some("Solo la primera vez")));
    assert_eq!(heard(&mut cx, "Importar").description(), None);
    assert_eq!(heard(&mut cx, "Se perderán 3\nNo hay vuelta atrás").role(), Role::Alert);
}

/// With the keyboard on a choice, what is heard is the one that is chosen, also after an arrow.
#[test]
fn a_choice_says_what_is_chosen() {
    let mut cx = studio();
    let chosen = Rc::new(Cell::new(Some(0)));
    let shown = chosen.clone();
    let stage = page(&mut cx, (300.0, 100.0), 1.0, move |_, _| {
        let change = shown.clone();
        div().child(Segmented::new("size", "Tamaño", ["Uno", "Dos"], shown.get()).on_change(move |to, window, _| {
            change.set(Some(*to));
            window.refresh();
        }))
    });
    stage.keys(&mut cx, "tab");
    assert_eq!(stage.focused_name(&mut cx), "Uno");
    stage.keys(&mut cx, "right");
    assert_eq!(stage.focused_name(&mut cx), "Dos");
    chosen.set(None);
    stage.draw(&mut cx);
    assert_eq!(stage.focused_name(&mut cx), "Tamaño", "with none chosen");
}

/// A number on its way to the next is between the two, and there it is only a label; what comes one
/// after another ends as what was always there. Neither asks for anything once it has arrived.
#[test]
fn what_rolls_and_what_comes_in_turn_end_as_they_are() {
    for (name, palette) in themes() {
        let mut cx = studio();
        cx.update(|cx| put_on(palette, cx));
        let (number, plain) = (Rc::new(Cell::new(9)), Rc::new(Cell::new(false)));
        let turns = Rc::new(RefCell::new(Cascade::new(Duration::from_millis(35))));
        let (n, still, items) = (number.clone(), plain.clone(), turns.clone());
        let stage = page(&mut cx, (260.0, 44.0), 2.0, move |window, cx| {
            let glyphs = [glyph::MULTI_SELECT, glyph::FOLDER, glyph::DELETE, glyph::CLOSE];
            let shares = if still.get() { vec![1.0; 4] } else { items.borrow_mut().frame(4, window, cx) };
            let icons = shares.into_iter().zip(glyphs).map(|(share, icon)| risen(div().child(Icon::new(icon)), share));
            let count = if still.get() { Label::strong(n.get().to_string()).into_any_element() } else { Count::new("n", n.get()).face(Face::STRONG).into_any_element() };
            let words = div().flex().child(count).child(Label::new(" elegidas"));
            div().child(div().size_full().px(px(16.0)).flex().items_center().gap(px(16.0)).bg(palette.card).text_color(palette.text).child(words).children(icons))
        });
        let film = |cx: &mut TestAppContext, what: &str| save(&stage.film(cx, [0.0, 0.0, 260.0, 44.0], 10, 2), &format!("turns-{name}-{what}"));
        let nothing = stage.shoot(&mut cx);
        turns.borrow_mut().show(Duration::ZERO);
        stage.draw(&mut cx);
        film(&mut cx, "in");
        number.set(12);
        stage.draw(&mut cx);
        stage.play(&mut cx, FRAME * 6);
        let halfway = stage.shoot(&mut cx);
        number.set(11);
        stage.draw(&mut cx);
        film(&mut cx, "roll");
        let arrived = stage.shoot(&mut cx);
        plain.set(true);
        stage.draw(&mut cx);
        assert!(stage.shoot(&mut cx) == arrived, "{name}");
        assert!(halfway != arrived);
        plain.set(false);
        number.set(9);
        turns.borrow_mut().hide();
        stage.draw(&mut cx);
        film(&mut cx, "out");
        assert!(stage.shoot(&mut cx) == nothing, "{name}");
        assert!(stage.settle(&mut cx).is_zero());
    }
}

/// An icon that gives way to another ends as the other alone, also when it is changed again halfway.
#[test]
fn an_icon_turns_into_the_next() {
    let mut cx = studio();
    let on = Rc::new(Cell::new(glyph::SUN));
    let now = on.clone();
    let stage = page(&mut cx, (64.0, 64.0), 2.0, move |_, _| div().p(px(16.0)).child(Button::icon("theme", now.get(), "Tema").turning()));
    let sun = stage.shoot(&mut cx);
    let turn = |cx: &mut TestAppContext, to| {
        on.set(to);
        stage.draw(cx);
    };
    turn(&mut cx, glyph::MOON);
    let film = stage.film(&mut cx, [16.0, 16.0, 32.0, 32.0], 24, 12);
    save(&film, "icon-turning");
    turn(&mut cx, glyph::SUN);
    stage.play(&mut cx, FRAME * 4);
    turn(&mut cx, glyph::MOON);
    stage.settle(&mut cx);
    let moon = stage.shoot(&mut cx);
    assert!(moon != sun);
    turn(&mut cx, glyph::SUN);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == sun, "nothing is left of the other");
}

/// What is only read is a stop for Tab while there is more of it than fits, and goes by the arrows.
#[test]
fn what_is_only_read_scrolls_by_keyboard() {
    let mut cx = studio();
    let (handle, height) = (ScrollHandle::new(), Rc::new(Cell::new(1000.0)));
    let (kept, tall) = (handle.clone(), height.clone());
    let stage = page(&mut cx, (300.0, 200.0), 1.0, move |_, _| {
        let text = Scrolling::new("text", &handle).h(px(100.0)).reading("Lista").child(div().h(px(tall.get())));
        div().flex().flex_col().child(text).child(Button::new("one", "Uno"))
    });
    stage.draw(&mut cx);
    stage.tab_to(&mut cx, "Lista");
    stage.keys(&mut cx, "down down");
    stage.settle(&mut cx);
    assert_eq!(kept.offset().y, px(-96.0));
    stage.keys(&mut cx, "end");
    stage.settle(&mut cx);
    assert_eq!(kept.offset().y, px(-900.0));
    height.set(50.0);
    stage.draw(&mut cx);
    stage.draw(&mut cx);
    stage.keys(&mut cx, "tab");
    assert_eq!(stage.focused_name(&mut cx), "Uno");
    stage.keys(&mut cx, "shift-tab");
    assert_ne!(stage.focused_name(&mut cx), "Lista", "there is nothing to scroll");
}
