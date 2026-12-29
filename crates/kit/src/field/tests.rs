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

//! A form with every kind of field, used as a person would and looked at.
//!
//! With `SHOTS` set to a folder, its pictures are left there: every state in every theme.

use std::time::Duration;

use gpui::{
    ClipboardItem, ClipboardKind, Context, Entity, EntityInputHandler, FocusHandle, Modifiers, MouseButton, Render, ScrollDelta, ScrollHandle, TestAppContext,
    Window, div, point, prelude::*, px,
};

use super::lines::Lines;
use super::*;
use crate::glyph;
use crate::keys::{NextControl, PreviousControl};
use crate::metrics::SECTION_GAP;
use crate::studio::{FRAME, Stage, app as studio, at, put_on, save, themes};
use crate::{Button, Palette};

/// `[[name]]`, as the app has them.
fn markers(text: &str) -> Vec<Pill> {
    let mut pills = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find("[[").map(|i| at + i) {
        let Some(end) = text[start..].find("]]").map(|i| start + i + 2) else { break };
        pills.push(Pill { range: start..end, face: text[start + 2..end - 2].to_owned().into() });
        at = end;
    }
    pills
}

/// Two fields, one over the other, on a page of 400 by 300.
struct Form {
    name: Entity<Editor>,
    text: Entity<Editor>,
    rows: (usize, usize),
    home: FocusHandle,
    page: ScrollHandle,
    /// What each has told, and how often either has asked to be drawn again.
    told: Vec<(&'static str, FieldEvent)>,
    drawn: usize,
}

const LEFT: f32 = 20.0;
/// The middle of the one line, and of the first row of the several.
const LINE: f32 = 36.0;
const FIRST: f32 = 78.0;
const ROW: f32 = 20.0;
/// Where the letters of either begin.
const X: f32 = LEFT + 12.0;

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("page")
            .track_focus(&self.home)
            .size_full()
            .p(px(LEFT))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .overflow_y_scroll()
            .track_scroll(&self.page)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .bg(Theme::of(cx).palette.window)
            .child(div().flex_none().child(TextField::new(&self.name, "Nombre").placeholder("Nombre")))
            .child(div().flex_none().child(TextField::new(&self.text, "Texto").rows(self.rows.0, self.rows.1).on_page(&self.page)))
    }
}

fn form(cx: &mut TestAppContext, name: &'static str, text: &'static str, rows: (usize, usize)) -> Stage<Form> {
    form_in(cx, 400.0, name, text, rows)
}

fn form_in(cx: &mut TestAppContext, width: f32, name: &'static str, text: &'static str, rows: (usize, usize)) -> Stage<Form> {
    Stage::open(cx, (width, 300.0), 1.0, move |window, cx: &mut Context<Form>| {
        let (name, text) = (cx.new(|cx| Editor::line(window, cx).with_menu().with_text(name)), cx.new(|cx| Editor::area(window, cx).with_pills(markers).with_text(text)));
        for (of, field) in [("name", &name), ("text", &text)] {
            cx.subscribe(field, move |form, _, event, _| form.told.push((of, event.clone()))).detach();
            cx.observe(field, |form, _, _| form.drawn += 1).detach();
        }
        Form { name, text, rows, home: cx.focus_handle(), page: ScrollHandle::new(), told: Vec::new(), drawn: 0 }
    })
}

impl Stage<Form> {
    fn name(&self, cx: &TestAppContext) -> Entity<Editor> {
        cx.read(|cx| self.view.read(cx).name.clone())
    }

    fn text(&self, cx: &TestAppContext) -> Entity<Editor> {
        cx.read(|cx| self.view.read(cx).text.clone())
    }

    /// What the fields have told since the last time.
    fn events(&self, cx: &mut TestAppContext) -> Vec<(&'static str, FieldEvent)> {
        self.view.update(cx, |form, _| std::mem::take(&mut form.told))
    }

    fn drawn(&self, cx: &TestAppContext) -> usize {
        self.view.read_with(cx, |form, _| form.drawn)
    }

    fn focus(&self, cx: &mut TestAppContext, field: &Entity<Editor>) {
        self.with(cx, |window, cx| field.update(cx, |field, cx| field.focus(window, cx)));
        self.draw(cx);
    }

    fn select(&self, cx: &mut TestAppContext, field: &Entity<Editor>, range: std::ops::Range<usize>) {
        self.with(cx, |window, cx| field.update(cx, |field, cx| field.select(range, window, cx)));
        self.draw(cx);
    }

    fn clicks(&self, cx: &mut TestAppContext, x: f32, y: f32, times: usize) {
        for click in 1..=times {
            self.button(cx, MouseButton::Left, (x, y), click, Modifiers::default());
            self.let_go(cx, x, y);
        }
        self.draw(cx);
    }

    fn button(&self, cx: &mut TestAppContext, button: MouseButton, at: (f32, f32), clicks: usize, modifiers: Modifiers) {
        self.press_with(cx, button, at, clicks, modifiers);
        self.draw(cx);
    }
}

/// What a field says: its text with the caret as «|», or what is selected between «<» and «>».
fn state(cx: &TestAppContext, field: &Entity<Editor>) -> String {
    cx.read(|cx| {
        let (field, mut out) = (field.read(cx), field.read(cx).text().to_owned());
        let range = field.selection();
        if range.is_empty() {
            out.insert(range.start, '|');
        } else {
            out.insert(range.end, '>');
            out.insert(range.start, '<');
        }
        out
    })
}

fn clipboard(cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| cx.read_clipboard(ClipboardKind::Standard)).and_then(|item| item.text())
}

fn put_on_clipboard(cx: &mut TestAppContext, text: &str) {
    cx.update(|cx| cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text.to_owned())));
}

// ---- What fits ----

/// Pasted, sent by the system or said to Narrator: up to the limit it goes in, and past it none of it does,
/// the field says so, and what was written stays.
#[test]
fn a_text_that_does_not_fit_is_turned_away_whole() {
    let cx = &mut studio();
    let stage = form(cx, "", "ya", (3, 6));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    let quiet = stage.shoot(cx);
    let says = |cx: &TestAppContext| cx.read(|cx| (text.read(cx).text().len(), text.read(cx).refusal.is_said()));

    let long = "palabra\n".repeat(LONGEST_TEXT / 8);
    put_on_clipboard(cx, &long);
    type Way<'a> = &'a dyn Fn(&mut TestAppContext, &str);
    let ways: [Way; 3] = [
        &|cx, _| stage.with(cx, |window, cx| text.update(cx, |field, cx| field.paste(window, cx))),
        &|cx, words| stage.with(cx, |window, cx| text.update(cx, |field, cx| field.replace_text_in_range(None, words, window, cx))),
        &|cx, words| stage.with(cx, |window, cx| text.update(cx, |field, cx| field.dictate(&format!("{words}a"), window, cx))),
    ];
    for way in ways {
        way(cx, &long);
        assert_eq!(says(cx), (2, true), "two letters were there already");
        stage.write(cx, "a");
        assert_eq!(says(cx), (3, false), "writing on sends the message away");
        stage.with(cx, |window, cx| text.update(cx, |field, cx| field.undo(window, cx)));
    }
    assert_eq!(state(cx, &text), "ya|");

    way_out(cx, &stage, &text, &quiet);

    put_on_clipboard(cx, &long[..LONGEST_TEXT - 2]);
    stage.with(cx, |window, cx| text.update(cx, |field, cx| field.paste(window, cx)));
    assert_eq!(says(cx), (LONGEST_TEXT, false));
}

/// It is seen under the field, and goes by itself.
fn way_out(cx: &mut TestAppContext, stage: &Stage<Form>, text: &Entity<Editor>, quiet: &image::RgbaImage) {
    stage.with(cx, |window, cx| text.update(cx, |field, cx| field.paste(window, cx)));
    stage.settle(cx);
    let said = stage.shoot(cx);
    save(&said, "field-too-long");
    assert!(said != *quiet);
    stage.play(cx, Duration::from_secs(8));
    stage.settle(cx);
    assert!(!cx.read(|cx| text.read(cx).refusal.is_said()));
}

// ---- The keyboard ----

#[test]
fn what_is_typed_right_after_tab_lands_in_the_next_field() {
    let cx = &mut studio();
    let stage = form(cx, "uno", "dos", (3, 6));
    let (name, text) = (stage.name(cx), stage.text(cx));
    stage.focus(cx, &name);
    // With no frame in between, as when typing fast.
    cx.simulate_keystrokes(stage.window, "a tab b shift-tab c");
    assert_eq!((state(cx, &name), state(cx, &text)), ("unoac|".into(), "dosb|".into()));
}

#[test]
fn words_are_walked_and_erased_with_ctrl() {
    let cx = &mut studio();
    let stage = form(cx, "uno dos, tres", "", (3, 6));
    let name = stage.name(cx);
    stage.focus(cx, &name);
    for (keys, wanted) in [
        ("ctrl-left", "uno dos, |tres"),
        ("ctrl-backspace", "uno dos|tres"),
        ("shift-ctrl-left", "uno <dos>tres"),
        ("left", "uno |dostres"),
        ("ctrl-delete", "uno |"),
        ("home", "|uno "),
        ("shift-end", "<uno >"),
        ("right", "uno |"),
        ("ctrl-a backspace", "|"),
        ("ctrl-z ctrl-z", "uno |dostres"),
        ("ctrl-z", "uno dos, |tres"),
        ("ctrl-y", "uno dos|tres"),
        ("ctrl-shift-z", "uno |"),
        ("alt-backspace", "uno |dostres"),
    ] {
        stage.keys(cx, keys);
        assert_eq!(state(cx, &name), wanted, "after {keys}");
    }
}

/// Enter is the owner's wherever it does not break the line, and Up and Down are left to whatever
/// holds a field of one line.
#[test]
fn enter_breaks_a_line_or_is_told() {
    let cx = &mut studio();
    let stage = form(cx, "uno", "dos", (3, 6));
    let (name, text) = (stage.name(cx), stage.text(cx));
    let enters = |keys: &str, cx: &mut TestAppContext| {
        stage.keys(cx, keys);
        let enters = stage.events(cx).into_iter().filter_map(|(of, event)| if let FieldEvent::Enter { shift, ctrl } = event { Some((of, shift, ctrl)) } else { None });
        enters.collect::<Vec<_>>()
    };
    stage.focus(cx, &name);
    assert_eq!(enters("enter shift-enter ctrl-enter up down", cx), [("name", false, false), ("name", true, false), ("name", false, true)]);
    stage.focus(cx, &text);
    assert_eq!(enters("enter shift-enter ctrl-enter", cx), [("text", false, true)]);
    assert_eq!(state(cx, &text), "dos\n\n|");
    text.update(cx, |field, _| field.enter_breaks = false);
    assert_eq!(enters("backspace enter shift-enter", cx), [("text", false, false)]);
    assert_eq!(state(cx, &text), "dos\n\n|");
}

/// Up and Down keep the column they started from across a shorter row, and End and Home are those of
/// the row that is seen.
#[test]
fn rows_are_walked_by_what_is_seen() {
    let cx = &mut studio();
    let stage = form(cx, "", "una línea larga\ncorta\notra línea larga", (3, 6));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    stage.select(cx, &text, 12..12);
    stage.keys(cx, "down");
    assert_eq!(state(cx, &text), "una línea larga\ncorta|\notra línea larga");
    stage.keys(cx, "down");
    let down = cx.read(|cx| text.read(cx).selection().start);
    assert!((33..=36).contains(&down), "{down}");
    stage.keys(cx, "up up");
    assert_eq!(cx.read(|cx| text.read(cx).selection()), 12..12);
    stage.keys(cx, "up");
    assert_eq!(cx.read(|cx| text.read(cx).selection()), 12..12, "there is nothing above");
    stage.keys(cx, "ctrl-down ctrl-down ctrl-up shift-ctrl-home");
    assert_eq!(cx.read(|cx| text.read(cx).selection()), 0..17);

    let long = "palabras que siguen una detrás de otra hasta que no caben en una sola fila del campo";
    stage.with(cx, |_, cx| text.update(cx, |field, cx| field.set_text(long, cx)));
    stage.draw(cx);
    stage.keys(cx, "ctrl-home end");
    let end = cx.read(|cx| text.read(cx).selection().start);
    assert!(end > 20 && end < long.len() && long.as_bytes()[end - 1] == b' ', "{end}");
    let caret = |cx: &mut TestAppContext| stage.with(cx, |window, cx| text.update(cx, |field, cx| field.selection_bounds(window, cx)));
    let up = caret(cx).unwrap_or_default();
    // The same place, at the start of the next row.
    stage.keys(cx, "right left");
    let down = caret(cx).unwrap_or_default();
    assert_eq!((cx.read(|cx| text.read(cx).selection().start), down.top() - up.top()), (end, px(ROW)));
    assert!(up.left() > px(200.0) && down.left() == px(X));
    stage.keys(cx, "home shift-end");
    assert_eq!(cx.read(|cx| text.read(cx).selection()), end..long.len());
}

/// Two signs make a flag, and no key stops between them.
#[test]
fn rows_are_walked_by_whole_letters() {
    let cx = &mut studio();
    let stage = form(cx, "", "i\n🇪🇸🇲🇽🇪🇸🇲🇽\nil", (3, 6));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    for from in [1, 35, 36] {
        for key in ["down", "up", "home", "end", "pagedown", "pageup"] {
            stage.select(cx, &text, from..from);
            stage.keys(cx, key);
            let at = text.read_with(cx, |field, _| field.selection().start);
            assert!(!(2..34).contains(&at) || (at - 2).is_multiple_of(8), "{key} from {from} stops at {at}");
        }
    }
}

/// A soft line break of any kind is a line break, not nothing.
#[test]
fn words_on_both_sides_of_a_break_stay_apart() {
    let cx = &mut studio();
    let stage = form(cx, "", "", (3, 9));
    for (field, wanted) in [(stage.text(cx), "a\nb\nc\nd\ne\nf|"), (stage.name(cx), "a b c d e f|")] {
        stage.focus(cx, &field);
        put_on_clipboard(cx, "a\u{b}b\u{c}c\u{85}d\u{2028}e\u{2029}f");
        stage.keys(cx, "ctrl-v");
        assert_eq!(state(cx, &field), wanted);
    }
}

/// Who saves on every change is not told of one that was none.
#[test]
fn only_a_change_is_told() {
    let cx = &mut studio();
    let stage = form(cx, "uno", "", (3, 6));
    let name = stage.name(cx);
    stage.events(cx);
    stage.with(cx, |window, cx| {
        name.update(cx, |field, cx| {
            field.replace(field.selection(), "", window, cx);
            field.follow(&[], window, cx);
        })
    });
    assert_eq!(stage.events(cx), []);
    stage.with(cx, |window, cx| name.update(cx, |field, cx| field.replace(field.selection(), "a", window, cx)));
    assert_eq!(stage.events(cx), [("name", FieldEvent::Changed)]);
}

#[test]
fn the_clipboard_takes_and_brings_plain_text() {
    let cx = &mut studio();
    let stage = form(cx, "uno dos", "", (3, 6));
    let (name, text) = (stage.name(cx), stage.text(cx));
    stage.focus(cx, &name);
    stage.keys(cx, "ctrl-c");
    assert_eq!(clipboard(cx), None, "nothing selected, nothing taken");
    stage.keys(cx, "shift-ctrl-left ctrl-x");
    assert_eq!((clipboard(cx).as_deref(), state(cx, &name).as_str()), (Some("dos"), "uno |"));
    put_on_clipboard(cx, "a\r\nb\rc\td\u{7}\n");
    stage.keys(cx, "ctrl-v");
    assert_eq!(state(cx, &name), "uno a b c d|");
    stage.focus(cx, &text);
    stage.keys(cx, "shift-insert");
    assert_eq!(state(cx, &text), "a\nb\nc\td\n|");
    stage.keys(cx, "ctrl-z");
    assert_eq!(state(cx, &text), "|");
    // A pill goes out as it is written, and comes back a pill.
    put_on_clipboard(cx, "Hola [[nombre]]");
    stage.keys(cx, "ctrl-v shift-left");
    assert_eq!((state(cx, &text).as_str(), text.read_with(cx, |field, _| field.pills().len())), ("Hola <[[nombre]]>", 1));
    stage.keys(cx, "ctrl-insert end ctrl-v");
    assert_eq!(state(cx, &text), "Hola [[nombre]][[nombre]]|");
}

// ---- The IME ----

#[test]
fn an_ime_composes_in_its_place() {
    let cx = &mut studio();
    let stage = form(cx, "año ", "", (3, 6));
    let name = stage.name(cx);
    stage.focus(cx, &name);
    let ime = |cx: &mut TestAppContext, text: &str, settled: bool| {
        stage.with(cx, |window, cx| {
            name.update(cx, |field, cx| {
                if settled {
                    field.replace_text_in_range(None, text, window, cx);
                } else {
                    let end = text.encode_utf16().count();
                    field.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
                }
                (field.marked_text_range(window, cx), field.selected_text_range(false, window, cx).map(|selected| selected.range))
            })
        })
    };
    assert_eq!(ime(cx, "に", false), (Some(4..5), Some(5..5)));
    assert_eq!(ime(cx, "にほん", false), (Some(4..7), Some(7..7)));
    // Where the list of candidates goes: under what is being composed.
    let under = stage.with(cx, |window, cx| name.update(cx, |field, cx| field.bounds_for_range(4..7, Default::default(), window, cx)));
    let under = under.unwrap_or_default();
    assert!(under.left() > px(X + 20.0) && under.top() == px(LINE - ROW / 2.0) && under.size.width > px(30.0), "{under:?}");
    stage.draw(cx);
    save(&stage.shoot(cx), "field-ime");
    assert_eq!(ime(cx, "日本", true), (None, Some(6..6)));
    assert_eq!(state(cx, &name), "año 日本|");
    stage.keys(cx, "ctrl-z");
    assert_eq!(state(cx, &name), "año |");
    // Given up: the IME says so with an empty text, and what is selected is not its own to erase.
    ime(cx, "x", false);
    ime(cx, "", true);
    stage.keys(cx, "ctrl-a");
    ime(cx, "", true);
    assert_eq!(state(cx, &name), "<año >");
}

/// With nothing marked an IME has nothing to say, whatever way it says it: what is selected stays,
/// and so does what there is to undo.
#[test]
fn an_ime_with_nothing_in_hand_changes_nothing() {
    let cx = &mut studio();
    let stage = form(cx, "uno dos", "", (3, 6));
    let name = stage.name(cx);
    stage.focus(cx, &name);
    let nothing = |cx: &mut TestAppContext| stage.with(cx, |window, cx| name.update(cx, |field, cx| field.replace_and_mark_text_in_range(None, "", None, window, cx)));
    stage.write(cx, "a");
    nothing(cx);
    stage.keys(cx, "ctrl-z");
    assert_eq!(state(cx, &name), "uno dos|");
    nothing(cx);
    stage.keys(cx, "ctrl-y ctrl-a");
    nothing(cx);
    assert_eq!(state(cx, &name), "<uno dosa>");
}

/// What was being composed stays where it was, and the IME, told to forget it, writes nothing in the
/// field that has the keyboard now.
#[test]
fn a_composition_ends_with_its_field() {
    let cx = &mut studio();
    let stage = form(cx, "", "dos", (3, 6));
    let (name, text) = (stage.name(cx), stage.text(cx));
    stage.focus(cx, &name);
    let compose = |cx: &mut TestAppContext, field: &Entity<Editor>, text: &str| {
        stage.with(cx, |window, cx| field.update(cx, |field, cx| field.replace_and_mark_text_in_range(None, text, None, window, cx)));
        stage.draw(cx);
    };
    compose(cx, &name, "にほ");
    stage.focus(cx, &text);
    stage.keys(cx, "ctrl-a");
    // What Windows answers to that.
    compose(cx, &text, "");
    assert_eq!((state(cx, &name).as_str(), state(cx, &text).as_str()), ("にほ|", "<dos>"));
    assert_eq!(name.read_with(cx, |field, _| field.draft.marked().cloned()), None);
}

/// A field and the list it filters: the keyboard stays in the one while the arrows go down the other.
#[test]
fn narrator_follows_the_line_that_is_lit() {
    let cx = &mut studio();
    let editor = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (lit, made) = (std::rc::Rc::new(std::cell::Cell::new(0)), editor.clone());
    let key = lit.clone();
    let stage = crate::studio::page(cx, (300.0, 200.0), 1.0, move |window, cx| {
        let editor = made.borrow_mut().get_or_insert_with(|| cx.new(|cx| Editor::line(window, cx))).clone();
        let written = editor.read(cx).text().to_owned();
        let found: Vec<&str> = ["Firma", "Factura", "Saludo"].into_iter().filter(|name| name.contains(&written)).collect();
        let line = found.get(key.get()).map(|name| Lit::new(*name, key.get(), found.len()));
        div().child(TextField::new(&editor, "Buscar").lit(line))
    });
    stage.keys(cx, "tab");
    let heard = |cx: &mut TestAppContext| {
        stage.draw(cx);
        let node = stage.focused(cx).unwrap_or_else(|| panic!("nothing has the keyboard"));
        (node.role(), node.label().unwrap_or_default().to_owned(), node.position_in_set().map(|at| at + 1).zip(node.size_of_set()))
    };
    let option = |name: &str, at, of| (gpui::Role::ListBoxOption, name.to_owned(), Some((at, of)));
    assert_eq!(heard(cx).1, "Buscar", "first of all, where one is");
    lit.set(1);
    assert_eq!(heard(cx), option("Factura", 2, 3));
    lit.set(0);
    assert_eq!(heard(cx), option("Firma", 1, 3));
    stage.write(cx, "S");
    assert_eq!(heard(cx), option("Saludo", 1, 1));
    stage.write(cx, "x");
    assert_eq!(heard(cx).1, "Buscar", "there is no line to hear");
    // What is written goes where it always went.
    let editor = editor.borrow().clone().unwrap_or_else(|| panic!("no field"));
    assert_eq!(state(cx, &editor), "Sx|");
}

// ---- The pointer ----

/// The text may become another while the button is held: what was selected of the old one is over.
#[test]
fn a_drag_ends_with_the_text_it_was_over() {
    let changes: [fn(&Stage<Form>, &mut TestAppContext); 3] = [
        |stage, cx| stage.keys(cx, "backspace"),
        |stage, cx| stage.keys(cx, "ctrl-z"),
        |stage, cx| {
            let name = stage.name(cx);
            stage.with(cx, |_, cx| name.update(cx, |field, cx| field.set_text("a", cx)));
        },
    ];
    for change in changes {
        let cx = &mut studio();
        let stage = form(cx, "", "", (3, 6));
        let name = stage.name(cx);
        stage.focus(cx, &name);
        stage.write(cx, "holamundo");
        stage.press(cx, 200.0, LINE);
        stage.drag(cx, X, LINE);
        change(&stage, cx);
        stage.drag(cx, X + 1.0, LINE);
        stage.drag(cx, 200.0, LINE);
        let (selected, length) = name.read_with(cx, |field, _| (field.selection(), field.text().len()));
        assert!(selected.end <= length, "{selected:?} of {length}");
        stage.keys(cx, "ctrl-c");
        stage.with(cx, |window, cx| name.update(cx, |field, cx| field.selected_text_range(false, window, cx)));
        stage.let_go(cx, 200.0, LINE);
    }
    let cx = &mut studio();
    let stage = form(cx, "año", "", (3, 6));
    let name = stage.name(cx);
    stage.select(cx, &name, 2..90);
    assert_eq!(state(cx, &name), "a<ño>");
}

#[test]
fn clicks_take_a_letter_a_word_and_a_paragraph() {
    let cx = &mut studio();
    let stage = form(cx, "", "uno dos tres\ncuatro cinco", (3, 6));
    let text = stage.text(cx);
    stage.clicks(cx, X, FIRST, 1);
    assert_eq!(state(cx, &text), "|uno dos tres\ncuatro cinco");
    stage.clicks(cx, X + 36.0, FIRST, 2);
    assert_eq!(state(cx, &text), "uno <dos> tres\ncuatro cinco");
    stage.clicks(cx, X + 36.0, FIRST, 3);
    assert_eq!(state(cx, &text), "<uno dos tres>\ncuatro cinco");
    // Past the end of a row, and under the last one.
    stage.clicks(cx, 300.0, FIRST, 1);
    assert_eq!(state(cx, &text), "uno dos tres|\ncuatro cinco");
    stage.clicks(cx, 300.0, FIRST + ROW * 2.0, 1);
    assert_eq!(state(cx, &text), "uno dos tres\ncuatro cinco|");
    stage.button(cx, MouseButton::Left, (X, FIRST + ROW), 1, Modifiers::shift());
    stage.let_go(cx, X, FIRST + ROW);
    assert_eq!(state(cx, &text), "uno dos tres\n<cuatro cinco>");
    // Dragged after a double click, whole words, both ways.
    stage.clicks(cx, X + 36.0, FIRST, 1);
    stage.button(cx, MouseButton::Left, (X + 36.0, FIRST), 2, Modifiers::default());
    stage.drag(cx, X + 10.0, FIRST + ROW);
    assert_eq!(state(cx, &text), "uno <dos tres\ncuatro> cinco");
    stage.drag(cx, X + 2.0, FIRST);
    assert_eq!(state(cx, &text), "<uno dos> tres\ncuatro cinco");
    stage.let_go(cx, X + 2.0, FIRST);
    stage.drag(cx, X + 90.0, FIRST);
    assert_eq!(state(cx, &text), "<uno dos> tres\ncuatro cinco");
}

/// Held past the edge the text runs under the pointer and the selection with it, and all of it stops
/// at the end or when the button is let go.
#[test]
fn dragging_past_the_edge_scrolls() {
    let cx = &mut studio();
    let stage = form(cx, "un nombre muy largo que no cabe de ninguna manera en una sola línea de este campo tan estrecho", "a\nb\nc\nd\ne\nf\ng\nh", (2, 3));
    for (field, from, to) in [(stage.name(cx), (X + 60.0, LINE), (395.0, LINE)), (stage.text(cx), (X, FIRST), (X + 8.0, 150.0))] {
        stage.press(cx, from.0, from.1);
        stage.draw(cx);
        stage.drag(cx, to.0, to.1);
        let before = cx.read(|cx| field.read(cx).selection());
        stage.play(cx, Duration::from_millis(100));
        let running = cx.read(|cx| field.read(cx).selection());
        assert!(running.end > before.end && running.start == before.start, "{before:?} {running:?}");
        stage.play(cx, Duration::from_secs(6));
        assert_eq!(cx.read(|cx| field.read(cx).selection().end), cx.read(|cx| field.read(cx).text().len()));
        stage.settle(cx);
        stage.let_go(cx, to.0, to.1);
    }
}

#[test]
fn the_right_button_and_the_menu_key_ask_for_a_menu() {
    let cx = &mut studio();
    let stage = form(cx, "uno dos", "", (3, 6));
    let name = stage.name(cx);
    let menu = |cx: &mut TestAppContext| stage.events(cx).into_iter().find_map(|(_, event)| if let FieldEvent::Menu { at } = event { Some(at) } else { None });
    let right = |cx: &mut TestAppContext, x: f32| {
        stage.button(cx, MouseButton::Right, (x, LINE), 1, Modifiers::default());
        stage.let_go_of(cx, MouseButton::Right, x, LINE);
        stage.draw(cx);
    };
    stage.clicks(cx, X + 3.0, LINE, 2);
    right(cx, X + 6.0);
    assert_eq!((menu(cx), state(cx, &name).as_str()), (Some(at(X + 6.0, LINE)), "<uno> dos"), "on what is selected, it stays");
    // The menu has the keyboard: what it is about is still to be seen, and not the caret.
    stage.with(cx, |window, cx| window.blur(cx));
    stage.draw(cx);
    let shown = |cx: &mut TestAppContext| stage.with(cx, |window, cx| name.read(cx).shown_selection(window));
    assert_eq!(shown(cx), 0..3);
    name.update(cx, |field, cx| field.menu_closed(cx));
    assert_eq!(shown(cx), 0..0);
    // Where nobody answers with a menu, nothing is left behind.
    let text = stage.text(cx);
    stage.with(cx, |window, cx| text.update(cx, |text, cx| text.focus(window, cx)));
    stage.write(cx, "tres");
    stage.keys(cx, "ctrl-a menu");
    stage.with(cx, |window, cx| window.blur(cx));
    assert_eq!(stage.with(cx, |window, cx| text.read(cx).shown_selection(window)), 0..0);
    menu(cx);
    right(cx, X + 200.0);
    assert_eq!((menu(cx), state(cx, &name).as_str()), (Some(at(X + 200.0, LINE)), "uno dos|"));
    for key in ["menu", "shift-f10"] {
        stage.keys(cx, key);
        let under = menu(cx).unwrap_or_default();
        assert!(under.x > px(X + 40.0) && under.y == px(LINE + ROW / 2.0), "{under:?}");
    }
}

// ---- The caret, scrolling and growing ----

/// Lit while typing, blinking after, and after a while it stays lit and nothing is asked for again.
#[test]
fn the_caret_blinks_for_a_while_and_rests() {
    let cx = &mut studio();
    let stage = form(cx, "uno", "", (3, 6));
    let name = stage.name(cx);
    let lit = |cx: &mut TestAppContext| stage.with(cx, |window, cx| name.read(cx).shows_caret(window));
    assert!(!lit(cx));
    stage.focus(cx, &name);
    assert!(lit(cx));
    let blink = Duration::from_millis(540);
    cx.advance_clock(blink);
    cx.run_until_parked();
    assert!(!lit(cx));
    for _ in 0..4 {
        stage.keys(cx, "a");
        assert!(lit(cx), "a key lights it");
        cx.advance_clock(blink / 2);
        cx.run_until_parked();
        assert!(lit(cx), "and starts its time again");
    }
    let mut changes = 0;
    let mut was = lit(cx);
    for _ in 0..40 {
        cx.advance_clock(blink);
        cx.run_until_parked();
        let is = lit(cx);
        changes += usize::from(is != was);
        was = is;
    }
    assert!(was && (8..=10).contains(&changes), "{changes}");
    let drawn = stage.drawn(cx);
    cx.advance_clock(blink * 20);
    cx.run_until_parked();
    assert_eq!(stage.drawn(cx), drawn, "at rest it asks for nothing");
    // Of another window: no caret, no blinking.
    stage.keys(cx, "a");
    stage.deactivate(cx);
    assert!(!lit(cx));
    stage.settle(cx);
    let drawn = stage.drawn(cx);
    cx.advance_clock(blink * 20);
    cx.run_until_parked();
    assert_eq!(stage.drawn(cx), drawn);
}

/// Coming back to the window is not moving the caret: what was being read is still there. Coming
/// from another field is.
#[test]
fn the_window_coming_back_does_not_scroll() {
    let cx = &mut studio();
    let stage = form(cx, "", "a\nb\nc\nd\ne\nf\ng\nh", (2, 3));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    stage.keys(cx, "ctrl-end");
    let scroll = |cx: &TestAppContext| text.read_with(cx, |field, _| field.scroll().y);
    let end = scroll(cx);
    stage.wheel(cx, X, FIRST, ScrollDelta::Lines(point(0.0, 3.0)));
    stage.settle(cx);
    let left = scroll(cx);
    assert!(left < end);
    stage.deactivate(cx);
    stage.with(cx, |window, _| window.activate_window());
    // What a frame finds out is seen in a later one.
    let frames = |cx: &mut TestAppContext| (0..4).for_each(|_| stage.draw(cx));
    frames(cx);
    assert!(stage.with(cx, |window, cx| text.read(cx).shows_caret(window)));
    assert_eq!(scroll(cx), left);
    stage.keys(cx, "shift-tab tab");
    frames(cx);
    assert_eq!(scroll(cx), end);
}

/// At a width that is not of whole pixels the text is shaped once too, as wide as it is drawn, and
/// the box is as high as its rows.
#[test]
fn a_width_between_two_pixels_is_one_width() {
    let words = "palabras que siguen una detrás de otra hasta que no caben en una sola fila del campo ni en dos";
    for step in 0..12 {
        for scale in [1.0, 1.25, 1.5] {
            let cx = &mut studio();
            let stage = form_in(cx, 300.0 + 4.3 * step as f32, "", words, (1, 9));
            stage.rescale(cx, scale);
            stage.draw(cx);
            let text = stage.text(cx);
            let shaped = |cx: &mut TestAppContext| {
                stage.draw(cx);
                stage.with(cx, |window, cx| text.update(cx, |field, cx| (field.lines(window, cx), field.view.size.height)))
            };
            let ((before, height), (after, _)) = (shaped(cx), shaped(cx));
            assert!(std::rc::Rc::ptr_eq(&before, &after), "shaped again at {step}, {scale}");
            assert!((height - before.height()).abs() < px(0.01), "{height:?} for {:?} at {step}, {scale}", before.height());
        }
    }
}

/// A key lays out the paragraph it is in, and no other.
#[test]
fn only_the_paragraph_that_changes_is_laid_out() {
    let cx = &mut studio();
    let stage = form(cx, "", "uno\n\n[[b]] dos\ntres [[a]]", (3, 9));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    let lines = |cx: &mut TestAppContext| stage.with(cx, |window, cx| text.update(cx, |field, cx| field.lines(window, cx)));
    let before = lines(cx);
    stage.keys(cx, "ctrl-home a enter");
    let after = lines(cx);
    let kept = after.paragraphs.iter().filter(|(text, rows)| before.paragraphs.get(*text).is_some_and(|own| std::rc::Rc::ptr_eq(own, rows)));
    assert_eq!((kept.count(), after.paragraphs.len()), (3, 5));
    // What was kept is where the text is by now.
    let fresh = stage.with(cx, |window, cx| {
        text.update(cx, |field, cx| {
            let (ink, wrap) = (field.lines(window, cx).ink.clone(), field.view.size.width - px(2.0));
            Lines::shape(field.text(), field.pills(), ink, Some(wrap), None, window)
        })
    });
    let places = |lines: &Lines| (0..=fresh.rows.last().map_or(0, |row| row.range.end)).map(|at| lines.point_of(at, false)).collect::<Vec<_>>();
    assert_eq!(places(&after), places(&fresh));
    assert_eq!(after.chips().collect::<Vec<_>>(), fresh.chips().collect::<Vec<_>>());
}

#[test]
fn the_caret_is_kept_in_sight() {
    let cx = &mut studio();
    let stage = form(cx, "un nombre muy largo que no cabe de ninguna manera en una sola línea de este campo tan estrecho", "a\nb\nc\nd\ne\nf\ng\nh", (2, 3));
    let caret = |cx: &mut TestAppContext, field: &Entity<Editor>| {
        stage.with(cx, |window, cx| {
            field.update(cx, |field, cx| {
                let lines = field.lines(window, cx);
                (field.caret_box(&lines) + field.origin(), field.view)
            })
        })
    };
    for field in [stage.name(cx), stage.text(cx)] {
        stage.focus(cx, &field);
        for key in ["ctrl-end", "ctrl-home", "ctrl-end", "home", "end", "ctrl-left"] {
            stage.keys(cx, key);
            let (caret, view) = caret(cx, &field);
            let across = caret.left() >= view.left() && caret.right() <= view.right();
            assert!(across && caret.top() >= view.top() && caret.bottom() <= view.bottom(), "{key}: {caret:?} {view:?}");
        }
    }
    // A line fades only where it goes on.
    let name = stage.name(cx);
    stage.focus(cx, &name);
    let back = ["ctrl-left"; 10].join(" ");
    for (keys, wanted) in [("home", (false, true)), ("end", (true, false)), (&back, (true, true))] {
        stage.keys(cx, keys);
        assert_eq!(name.read_with(cx, |field, _| field.goes_on()), wanted, "{keys}");
    }
    let text = stage.text(cx);
    stage.focus(cx, &text);
    // The wheel may take it out of sight, and the next key brings it back.
    let scroll = |cx: &TestAppContext| cx.read(|cx| text.read(cx).scroll().y);
    stage.keys(cx, "ctrl-end");
    let end = scroll(cx);
    assert_eq!(end, px(ROW * 5.0));
    stage.wheel(cx, X, FIRST, ScrollDelta::Lines(point(0.0, 3.0)));
    stage.draw(cx);
    assert!(scroll(cx) < end);
    stage.keys(cx, "a");
    assert_eq!(scroll(cx), end);
    // Left alone, a line is read from its beginning.
    assert_eq!(stage.name(cx).read_with(cx, |field, _| field.scroll().x), px(0.0));
}

/// However the wheel is turned, what is seen when it stops is whole rows, and where there are no more
/// the page goes on.
#[test]
fn the_wheel_leaves_whole_rows() {
    for scale in [1.0, 1.25, 1.5] {
        let cx = &mut studio();
        let stage = form(cx, "", "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl", (2, 4));
        stage.rescale(cx, scale);
        stage.draw(cx);
        let text = stage.text(cx);
        let rows = |cx: &mut TestAppContext, lines: f32| {
            stage.wheel(cx, X, FIRST, ScrollDelta::Lines(point(0.0, lines)));
            stage.play(cx, FRAME * 3);
            stage.wheel(cx, X, FIRST, ScrollDelta::Lines(point(0.0, lines)));
            stage.settle(cx);
            text.read_with(cx, |field, _| field.scroll().y / field.reel.most() * 8.0)
        };
        let seen = [-1.0, -0.3, -9.0, -9.0, 1.0, 0.7, 30.0].map(|lines| rows(cx, lines));
        for (seen, wanted) in seen.into_iter().zip([2.0, 4.0, 8.0, 8.0, 6.0, 4.0, 0.0]) {
            assert!((seen - wanted).abs() < 0.001, "{seen} rows and not {wanted} at {scale}");
        }
    }
}

/// The bar is the field's, and taking it moves neither the caret nor the keyboard.
#[test]
fn a_field_with_more_than_its_rows_has_a_bar() {
    let cx = &mut studio();
    let stage = form(cx, "", "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl", (2, 4));
    let text = stage.text(cx);
    let edge = f32::from(text.read_with(cx, |field, _| field.view.right())) + 6.0;
    stage.point_at(cx, edge, FIRST);
    stage.settle(cx);
    stage.press(cx, edge, FIRST);
    stage.drag(cx, edge, FIRST + 200.0);
    stage.let_go(cx, edge, FIRST + 200.0);
    stage.settle(cx);
    let (down, most, caret) = text.read_with(cx, |field, _| (field.scroll().y, field.reel.most(), field.selection()));
    assert_eq!((down, caret), (most, 23..23));
    assert!(most > px(0.0) && stage.focused_name(cx) != "Texto");
}

#[test]
fn it_grows_with_what_is_written_and_takes_the_page_along() {
    let cx = &mut studio();
    let stage = form(cx, "", "a", (3, 5));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    let height = |cx: &TestAppContext| cx.read(|cx| text.read(cx).view.size.height);
    let mut heights = vec![height(cx)];
    for _ in 0..5 {
        stage.keys(cx, "enter");
        heights.push(height(cx));
    }
    assert_eq!(heights, [3.0, 3.0, 3.0, 4.0, 5.0, 5.0].map(|rows| px(rows * ROW)));
    // With no end to it, what scrolls is the page.
    stage.view.update(cx, |form, _| form.rows = (3, usize::MAX));
    for _ in 0..12 {
        stage.keys(cx, "enter");
    }
    stage.settle(cx);
    stage.draw(cx);
    let (caret, view) = stage.with(cx, |window, cx| text.update(cx, |field, cx| (field.selection_bounds(window, cx).unwrap_or_default(), field.view)));
    assert!(caret.bottom() <= px(300.0) && view.top() < px(0.0), "{caret:?} {view:?}");
    stage.keys(cx, "ctrl-home");
    stage.settle(cx);
    stage.draw(cx);
    assert!(cx.read(|cx| text.read(cx).view.top()) > px(0.0));
}

// ---- Pills ----

const GREETING: &str = "Hola [[nombre]], te llamo el [[día]].";

/// The middle of the chip of a pill.
fn chip(stage: &Stage<Form>, cx: &mut TestAppContext, start: usize) -> (f32, f32) {
    let text = stage.text(cx);
    let chip = stage.with(cx, |window, cx| text.update(cx, |field, cx| field.pill_bounds(start, window, cx)));
    let middle = chip.unwrap_or_else(|| panic!("no pill at {start}")).center();
    (middle.x.into(), middle.y.into())
}

#[test]
fn a_pill_is_pressed_with_the_pointer_or_with_enter() {
    let cx = &mut studio();
    let stage = form(cx, "", GREETING, (3, 6));
    let text = stage.text(cx);
    let pressed = |cx: &mut TestAppContext| {
        let press = |(_, event)| if let FieldEvent::PillPressed { range, bounds } = event { Some((range, bounds)) } else { None };
        stage.events(cx).into_iter().filter_map(press).collect::<Vec<_>>()
    };
    let (x, y) = chip(&stage, cx, 5);
    stage.clicks(cx, x + 1.0, y, 1);
    let presses = pressed(cx);
    let [(range, bounds)] = &presses[..] else { panic!("{presses:?}") };
    assert_eq!((range, bounds.contains(&at(x, y)), bounds.size.height), (&(5..15), true, px(ROW - 2.0)));
    assert_eq!(state(cx, &text), "Hola [[nombre]]|, te llamo el [[día]].", "the caret is beside it");
    stage.keys(cx, "shift-left enter");
    assert_eq!(pressed(cx).len(), 1);
    assert_eq!(cx.read(|cx| text.read(cx).selection()), 5..15, "and Enter did not write over it");
    stage.keys(cx, "right backspace");
    assert_eq!(state(cx, &text), "Hola |, te llamo el [[día]].");
    stage.keys(cx, "ctrl-z");
    assert_eq!(text.read_with(cx, |field, _| field.pills().len()), 2);
}

#[test]
fn a_pill_is_carried_to_another_place() {
    let cx = &mut studio();
    let stage = form(cx, "", GREETING, (3, 6));
    let text = stage.text(cx);
    let (x, y) = chip(&stage, cx, 5);
    // Barely moved, it is still a click.
    stage.press(cx, x, y);
    stage.drag(cx, x + 2.0, y);
    assert!(!text.read_with(cx, |field, _| field.is_carrying()));
    stage.drag(cx, X + 1.0, y);
    assert_eq!(text.read_with(cx, |field, _| field.drop_at()), Some(0));
    save(&stage.shoot(cx), "field-carrying");
    // Escape puts it back, and the button let go after that does nothing.
    stage.keys(cx, "escape");
    stage.let_go(cx, X + 1.0, y);
    stage.settle(cx);
    assert_eq!(text.read_with(cx, |field, _| (field.text().to_owned(), field.away())), (GREETING.to_owned(), None));
    // Inside another pill there is no place: it goes beside it.
    let (to, _) = chip(&stage, cx, text.read_with(cx, |field, _| field.pills()[1].range.start));
    stage.press(cx, x, y);
    stage.drag(cx, to - 6.0, y);
    stage.let_go(cx, to - 6.0, y);
    let moved = "Hola , te llamo el [[nombre]]|[[día]].";
    assert_eq!(state(cx, &text), moved);
    assert!(stage.settle(cx) > FRAME * 5, "it lands, it does not jump");
    stage.keys(cx, "ctrl-z");
    assert_eq!(text.read_with(cx, |field, _| field.text().to_owned()), GREETING);
}

/// However narrow the row, a chip is whole in one, and one too long for any ends in «…».
#[test]
fn a_pill_is_never_broken() {
    let cx = &mut studio();
    let stage = form(cx, "", "", (3, 9));
    let text = stage.text(cx);
    for before in 0..60 {
        let words = "ab ".repeat(before);
        let long = format!("{words}[[una pregunta con varias palabras]] fin [[{}]]", "larguísima ".repeat(9));
        stage.with(cx, |window, cx| {
            text.update(cx, |field, cx| {
                field.set_text(&long, cx);
                let lines = field.lines(window, cx);
                let chips: Vec<_> = lines.chips().collect();
                assert_eq!(chips.len(), 2);
                for (_, chip) in chips {
                    assert!(chip.right() <= field.view.size.width && chip.size.height == px(ROW - 2.0), "{before}: {chip:?}");
                }
                let whole: Vec<_> = lines.rows.iter().map(|row| row.range.clone()).collect();
                assert!(whole.windows(2).all(|pair| pair[0].end == pair[1].start), "{whole:?}");
            })
        });
    }
}

/// Between any place and its point on the page there and back is the same place, in every script.
#[test]
fn every_place_is_found_again_where_it_is() {
    let cx = &mut studio();
    let stage = form(cx, "", "", (3, 9));
    let text = stage.text(cx);
    let words = "¡Qué tal! [[nombre]] विस्तार के लिए प्रश्न जोड़ें [[día]] 👨‍👩‍👧 🇪🇸🇲🇽 office — AV Te. 日本語のテキスト\n\nMagdagdag ng tanong";
    stage.with(cx, |window, cx| {
        text.update(cx, |field, cx| {
            field.set_text(words, cx);
            let lines = field.lines(window, cx);
            let mut at = 0;
            while at < words.len() {
                let p = lines.point_of(at, false) + point(px(0.0), px(ROW / 2.0));
                assert_eq!(field.draft.letter(lines.nearest(p).0), at, "{:?}", &words[at..]);
                at = field.draft.after(at);
            }
        })
    });
}

#[test]
fn a_new_pill_pops_and_a_renamed_one_does_not() {
    let cx = &mut studio();
    let stage = form(cx, "", "Hola ", (3, 6));
    let text = stage.text(cx);
    stage.focus(cx, &text);
    stage.settle(cx);
    let moving = |cx: &TestAppContext| text.read_with(cx, |field, _| !field.pop.at_rest());
    stage.with(cx, |window, cx| text.update(cx, |field, cx| field.replace(field.selection(), "[[a]]", window, cx)));
    assert!(moving(cx));
    stage.settle(cx);
    assert!(!moving(cx));
    stage.with(cx, |window, cx| text.update(cx, |field, cx| field.follow(&[(5..10, "[[ab]]".to_owned())], window, cx)));
    assert!(!moving(cx));
    assert_eq!(state(cx, &text), "Hola [[ab]]|");
}

// ---- What it says ----

#[test]
fn it_says_what_it_is_and_what_is_wrong() {
    let cx = &mut studio();
    let stage = form(cx, "", GREETING, (3, 6));
    gpui::VisualTestContext::from_window(stage.window, cx).simulate_accessibility_activation();
    stage.draw(cx);
    let tree = stage.with(cx, |window, _| window.debug_a11y_tree_json()).unwrap_or_default();
    for said in ["Nombre", "Texto", "Hola nombre, te llamo el día.", "ultilineTextInput"] {
        assert!(tree.contains(said), "{said} in {tree}");
    }
    assert!(!tree.contains("[["), "markers are not read out");
}

// ---- What it looks like ----

/// A line looks the same with the keyboard in it and without, but for its caret and its edge.
#[test]
fn the_letters_do_not_move_when_the_keyboard_comes() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let cx = &mut studio();
        let stage = form(cx, "Agua, prójimo y ñandú", "Hola", (3, 6));
        stage.rescale(cx, scale);
        stage.draw(cx);
        let letters = |cx: &mut TestAppContext| {
            let shot = stage.shoot(cx);
            let edge = |at: f32| (at * scale) as u32;
            image::imageops::crop_imm(&shot, edge(X - 2.0), edge(LINE - 12.0), edge(140.0), edge(24.0)).to_image()
        };
        let resting = letters(cx);
        let name = stage.name(cx);
        stage.focus(cx, &name);
        stage.settle(cx);
        assert!(resting == letters(cx), "at {scale}");
    }
}

/// Every state a field can be in, one under another.
struct Album(Vec<Shown>);

type Shown = (Entity<Editor>, fn(TextField) -> TextField);

const MESSAGE: &str = "Hola [[nombre]]:\n\nGracias por escribirnos. Te llamamos el [[día de la llamada]] por la mañana \
    para resolver tu consulta.\n\nसादर, el equipo";

impl Album {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut line = |text: &str, look: fn(TextField) -> TextField| (cx.new(|cx| Editor::line(window, cx).with_text(text)), look);
        let mut all = vec![
            line("", |field| field.placeholder("Nombre")),
            line("Saludo de la mañana", |field| field),
            line("Un nombre tan largo que no cabe entero en el sitio que tiene", |field| field),
            line(";hola", TextField::code),
            line("", |field| field.placeholder("Buscar").leading(Icon::new(glyph::SEARCH).size(px(14.0)))),
            line("firma", |field| field.leading(Icon::new(glyph::SEARCH).size(px(14.0))).trailing(Button::icon("clear", glyph::CLOSE, "Borrar"))),
            line(";ya existe", |field| field.code().error(Some("Ya existe".into()))),
            line("Sin caja", TextField::quiet),
        ];
        all.push((cx.new(|cx| Editor::area(window, cx).with_pills(markers).with_text(MESSAGE)), |field| field.rows(6, 12)));
        all.push((cx.new(|cx| Editor::area(window, cx).with_pills(markers).with_text(MESSAGE)), |field| field.rows(2, 3)));
        Self(all)
    }
}

impl Render for Album {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let column = || div().flex().flex_col().flex_1().min_w_0().gap(SECTION_GAP);
        let mut fields = self.0.iter().map(|(editor, look)| div().flex_none().child(look(TextField::new(editor, "Campo"))));
        div()
            .size_full()
            .p(px(LEFT))
            .flex()
            .gap(px(LEFT))
            .bg(p.card)
            .child(column().children(fields.by_ref().take(8)))
            .child(column().children(fields))
    }
}

#[test]
fn every_state_in_every_theme() {
    for (theme, palette) in themes() {
        for scale in [1.0, 1.5] {
            album(theme, palette, scale);
        }
    }
}

fn album(theme: &str, palette: Palette, scale: f32) {
    let cx = &mut studio();
    cx.update(|cx| put_on(palette, cx));
    let stage = Stage::open(cx, (620.0, 500.0), scale, Album::new);
    let name = |what: &str| format!("field-{theme}-{}-{what}", (scale * 100.0) as u32);
    let field = |cx: &TestAppContext, i: usize| stage.view.read_with(cx, |album, _| album.0[i].0.clone());
    let shoot = |cx: &mut TestAppContext, what: &str| {
        stage.settle(cx);
        save(&stage.shoot(cx), &name(what));
    };
    shoot(cx, "rest");
    let on = |cx: &mut TestAppContext, i: usize, range: std::ops::Range<usize>| {
        let field = field(cx, i);
        stage.with(cx, |window, cx| {
            field.update(cx, |field, cx| {
                field.focus(window, cx);
                field.select(range, window, cx);
            })
        });
        stage.draw(cx);
    };
    on(cx, 0, 0..0);
    shoot(cx, "empty-focused");
    on(cx, 2, 60..60);
    shoot(cx, "long-focused");
    on(cx, 6, 0..4);
    shoot(cx, "error-focused");
    on(cx, 7, 0..0);
    shoot(cx, "quiet-focused");
    on(cx, 8, 2..70);
    shoot(cx, "selected");
    on(cx, 8, 0..0);
    let area = field(cx, 8);
    area.update(cx, |field, cx| field.set_open_pill(Some(5), cx));
    shoot(cx, "open-pill");
    let start = area.read_with(cx, |field, _| field.pills()[1].range.start);
    let chip = stage.with(cx, |window, cx| area.update(cx, |field, cx| field.pill_bounds(start, window, cx))).unwrap_or_default().center();
    stage.point_at(cx, chip.x.into(), chip.y.into());
    shoot(cx, "hover-pill");
    stage.press(cx, chip.x.into(), chip.y.into());
    stage.draw(cx);
    let to = chip - point(px(60.0), px(47.0));
    stage.drag(cx, to.x.into(), to.y.into());
    shoot(cx, "carrying");
    stage.let_go(cx, to.x.into(), to.y.into());
    stage.play(cx, FRAME * 8);
    save(&stage.shoot(cx), &name("landing"));
    stage.settle(cx);
    // A new one, frame by frame, and the box of the quiet field under the pointer.
    stage.with(cx, |window, cx| area.update(cx, |field, cx| field.replace(0..0, "[[empresa]] ", window, cx)));
    for i in 0..6 {
        stage.draw(cx);
        save(&stage.shoot(cx), &name(&format!("pop-{i}")));
        stage.play(cx, FRAME * 3);
    }
    stage.point_at(cx, 100.0, 374.0);
    shoot(cx, "hover-quiet");
}

/// Which is how a trigger is tried in a box: only what was written there counts.
#[test]
fn a_change_says_whether_it_was_typed() {
    let mut cx = studio();
    let stage = form(&mut cx, "", "", (1, 5));
    let field = stage.name(&cx);
    let typed = |cx: &TestAppContext| field.read_with(cx, |field, _| field.typed().map(str::to_owned));
    stage.focus(&mut cx, &field);
    stage.write(&mut cx, "té");
    assert_eq!(typed(&cx).as_deref(), Some("é"));
    stage.keys(&mut cx, "backspace");
    assert_eq!(typed(&cx), None);
    cx.update(|cx| cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string("é".into())));
    stage.keys(&mut cx, "ctrl-v");
    assert_eq!((field.read_with(&cx, |field, _| field.text().to_owned()), typed(&cx)), ("té".into(), None));
    // What an IME is still making up its mind about is not, and what it settles on is.
    let compose = |cx: &mut TestAppContext, text: &str, done: bool| {
        stage.with(cx, |window, cx| {
            field.update(cx, |field, cx| match done {
                true => field.replace_text_in_range(None, text, window, cx),
                false => field.replace_and_mark_text_in_range(None, text, None, window, cx),
            })
        })
    };
    compose(&mut cx, "ka", false);
    assert_eq!(typed(&cx), None);
    compose(&mut cx, "か", true);
    assert_eq!(typed(&cx).as_deref(), Some("か"));
}
