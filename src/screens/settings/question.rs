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

//! The question about a new prefix: whether the expansions that have the one before change with it.
//! It shows each trigger and what it would be, the first few at once and the rest on asking.
//!
//! Put away without an answer it is «Cancelar», and the prefix goes back to the one there was.
//!
//! **Not here:** which triggers change, and changing them (`AppState::accept_prefix_rename`).

use std::rc::Rc;

use gpui::{App, Context, Div, Empty, FocusHandle, Pixels, SharedString, Subscription, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list};
use khipu_kit::metrics::{GAP, RADIUS, ROW_GAP, TIGHT, grown};
use khipu_kit::motion::{SETTLE, Spring, span};
use khipu_kit::{Button, Dialog, Face, Icon, Ink, Label, Modal, Palette, Scrolling, Theme, Unfold, glyph};

use crate::app::{AppState, words};
use crate::i18n::{fill, fill_count};
use crate::screens::Khipu;

const WIDTH: Pixels = px(460.0);
/// How many are seen before asking for the rest, and how high the list may get then.
const FEW: usize = 5;
/// Its triggers start where the words of the button under it do.
const INSET: Pixels = px(9.0);
const TALLEST: Pixels = px(300.0);
/// The widest a trigger that is going gets.
const OLD: Pixels = px(150.0);
const ARROW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M1.5 6h9M7 2.5 10.5 6 7 9.5" fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

/// One trigger and what it becomes. `old` is how wide the first column is: [`fn@column`].
pub fn renamed(old: &str, new: &str, column: Pixels, cx: &App) -> Div {
    let code = |text: &str| Label::new(text.to_owned()).face(Face::CODE).truncate();
    div()
        .flex_none()
        .h(row_height(cx))
        .flex()
        .items_center()
        .gap(ROW_GAP)
        .child(div().flex_none().w(column).max_w_1_2().child(code(old).ink(Ink::Secondary).spoken("old")))
        .child(Icon::svg(ARROW).size(px(12.0)).ink(Ink::Tertiary))
        .child(div().flex_1().min_w_0().child(code(new).ink(Ink::Accent).spoken("new")))
}

/// Just wide enough for every trigger that is going, so that the new ones start one under another.
pub fn column<'a>(olds: impl Iterator<Item = &'a str>, window: &Window, cx: &App) -> Pixels {
    let Some(longest) = olds.max_by_key(|old| old.chars().count()) else { return grown(OLD, cx) };
    // A letter more: they are not all as wide as each other in every script.
    Face::CODE.width(&format!("{longest}0"), window, cx).min(grown(OLD, cx))
}

/// The sunken block the triggers are in, with this much of them seen.
fn inset<E: Styled>(el: E, height: f32, p: &Palette) -> E {
    el.h(px(height + 2.0) + TIGHT * 2.0).py(TIGHT).rounded(RADIUS).bg(p.sunken).border_1().border_color(p.hairline)
}

struct Asked {
    renames: Rc<[(String, String)]>,
    column: Pixels,
}

pub struct Question {
    khipu: Khipu,
    dialog: Modal<Asked>,
    /// The list was opened to the rest, and how high it is.
    all: bool,
    height: Spring,
    rows: UniformListScrollHandle,
    list: FocusHandle,
    _watching: Subscription,
}

pub fn row_height(cx: &App) -> Pixels {
    Face::BODY.around(px(28.0), cx)
}

fn height_of(rows: usize, cx: &App) -> f32 {
    f32::from((row_height(cx) * rows as f32).min(TALLEST))
}

impl Question {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut question = Self {
            khipu: khipu.clone(),
            dialog: Modal::default(),
            all: false,
            height: Spring::length(0.0),
            rows: UniformListScrollHandle::new(),
            list: cx.focus_handle(),
            _watching: cx.observe_in(&khipu.model, window, |question, _, window, cx| question.follow(window, cx)),
        };
        question.follow(window, cx);
        question
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = self.khipu.model.read(cx).prefix_rename.as_deref().map(Rc::<[_]>::from);
        match asked {
            None if self.dialog.is_open() => self.dialog.close(window, cx),
            Some(renames) if !self.dialog.is_open() => {
                let column = column(renames.iter().map(|(old, _)| old.as_str()), window, cx);
                self.all = false;
                self.height = Spring::length(height_of(renames.len().min(FEW), cx));
                self.rows = UniformListScrollHandle::new();
                self.dialog.open(Asked { renames, column }, window, cx);
            }
            _ => return,
        }
        cx.notify();
    }

    /// The button that asks goes, and the keyboard is left where it was.
    fn see_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.list, cx);
        if let Some(asked) = self.dialog.content() {
            self.all = true;
            self.height.to(height_of(asked.renames.len(), cx), SETTLE);
            cx.notify();
        }
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (all, height) = (self.all, self.height.frame(window, cx));
        let Some((asked, stage)) = self.dialog.frame(window, cx) else { return Empty.into_any_element() };
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let p = Theme::of(cx).palette;

        let count = asked.renames.len();
        let (renames, column) = (asked.renames.clone(), asked.column);
        let one = move |i: usize, cx: &App| renames.get(i).map(|(old, new)| div().id(i).px(INSET).child(renamed(old, new, column, cx)));
        let list = if all && row_height(cx) * count as f32 > TALLEST {
            let list = uniform_list("renames", count, move |range, _, cx| range.filter_map(|i| one(i, cx)).collect());
            inset(Scrolling::rows("list", &self.rows, list), height, &p).reading(t.prefix_confirm_title).always().into_any_element()
        } else {
            let seen = if all { count } else { count.min(FEW) };
            inset(div(), height, &p).overflow_hidden().flex().flex_col().children((0..seen).filter_map(|i| one(i, cx))).into_any_element()
        };
        let list = div().track_focus(&self.list).child(list);

        let (few, most) = (height_of(FEW, cx), height_of(count, cx));
        let left = if count <= FEW { 0.0 } else { 1.0 - span(height, few, most) };
        let more = (left > 0.0).then(|| {
            let more = Button::new("more", fill(t.see_more, &[("n", &(count - FEW).to_string())]))
                .subtle()
                .trailing(Icon::new(glyph::CHEVRON_DOWN).size(px(12.0)).ink(Ink::Secondary))
                .on_click(cx.listener(|question, _, window, cx| question.see_all(window, cx)));
            Unfold::new("rest", left).child(div().pt(GAP).flex().opacity(span(left, 0.4, 1.0)).child(more))
        });

        let answer = |id: &'static str, name: SharedString, answer: fn(&mut AppState)| {
            let khipu = self.khipu.clone();
            Button::new(id, name).on_click(move |_, _, cx| khipu.change(cx, answer))
        };
        let change = answer("change", text("Cambiarlas", "Change them", "Palitan", "बदलें").into(), AppState::accept_prefix_rename);
        let new = answer("new", text("Solo las nuevas", "Only new ones", "Bago lang", "सिर्फ़ नए").into(), AppState::decline_prefix_rename);
        let cancel = answer("cancel", t.cancel.into(), AppState::cancel_prefix_change);
        let khipu = self.khipu.clone();
        Dialog::new("rename", t.prefix_confirm_title, stage)
            .width(WIDTH)
            .about(fill_count(t.prefix_confirm_body, count, &[]))
            .on_accept({
                let khipu = khipu.clone();
                move |_, _, cx| khipu.change(cx, AppState::accept_prefix_rename)
            })
            .on_dismiss(move |_, _, cx| khipu.change(cx, AppState::cancel_prefix_change))
            .child(div().flex().flex_col().child(list).children(more))
            .action(change.accent())
            .action(new)
            .action(cancel)
            .into_any_element()
    }
}
