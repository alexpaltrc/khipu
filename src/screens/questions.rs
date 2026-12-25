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

//! The questions of an expansion, in place of the search in the launcher's window: a field or a
//! choice for each, what the text will say, «Insertar» and «Cancelar».
//!
//! [`Fields`] holds what is being answered and [`result`] is the text it makes. Both are the
//! preview's of the editor too, so what one promises is what the other does. In the launcher every
//! answer goes at once to the session (`Session::form`), and with it when it closes: nothing that was
//! answered outlives the window.
//!
//! **Not here:** what a question is and where its answer goes (`crate::yaml::form`).

use std::ops::Range;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Entity, EventEmitter, Pixels, Point, ScrollHandle, SharedString, SpringConfig, Subscription, TextRun, Window, canvas, container_query, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, size,
};
use khipu_kit::metrics::{CONTROL, GAP, SECTION_GAP, SECTION_PAD, TIGHT, WIDE};
use khipu_kit::motion::{Cascade, Spring, risen};
use khipu_kit::{Button, Editor, Face, FieldEvent, Ink, Label, Scrolling, Segmented, Select, TextField, Theme, inset};

use super::keys;
use super::launcher::measured;
use crate::app::launcher::{Outcome, Session};
use crate::app::words::{insert_label, preview_label};
use crate::yaml::form::{FieldKind, FormField, FormSpec, Piece, label};

/// How many options may stand side by side.
const SIDE_BY_SIDE: usize = 4;
/// How many lines of the text are seen at once.
const LINES: f32 = 7.0;
/// How much of what goes on past an edge is on its way to not being seen.
const MELTED: Pixels = px(16.0);
/// Between the fields, the text and the buttons, as they come.
const STEP: Duration = Duration::from_millis(15);
/// The title crosses the window before the eye has to follow it.
const CROSS: SpringConfig = SpringConfig::new(3600.0, 120.0, 1.0);
/// This close to its place, the title has left that of the fields.
const PASSED: Pixels = px(12.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldsEvent {
    Changed,
    /// Whoever answers is done: Enter on the last one, or Ctrl+Enter.
    Submit,
}

enum Answer {
    Written(Entity<Editor>),
    Chosen(String),
}

/// A field or a choice for each question, in the order of the text.
pub struct Fields {
    questions: Vec<FormField>,
    answers: Vec<Answer>,
    /// What they scroll in, for it to follow what is written.
    page: Option<ScrollHandle>,
    _told: Vec<Subscription>,
}

impl EventEmitter<FieldsEvent> for Fields {}

impl Fields {
    /// Every answer starts as [`FormField::initial`] says. The keyboard is only taken by
    /// [`Fields::focus`].
    pub fn new(spec: &FormSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut told = Vec::new();
        let mut answers = Vec::with_capacity(spec.fields.len());
        for (i, question) in spec.fields.iter().enumerate() {
            if question.kind == FieldKind::Choice {
                answers.push(Answer::Chosen(question.initial()));
                continue;
            }
            let editor = cx.new(|cx| Editor::area(window, cx).enter_is_told().with_text(&question.initial()));
            told.push(cx.subscribe_in(&editor, window, move |fields: &mut Self, _, event: &FieldEvent, window, cx| match event {
                FieldEvent::Changed => cx.emit(FieldsEvent::Changed),
                FieldEvent::Enter { ctrl: true, .. } => cx.emit(FieldsEvent::Submit),
                FieldEvent::Enter { .. } => fields.go_on(i, window, cx),
                _ => {}
            }));
            answers.push(Answer::Written(editor));
        }
        Self { questions: spec.fields.clone(), answers, page: None, _told: told }
    }

    /// What is answered now, one for each field of the text.
    pub fn answers(&self, cx: &App) -> Vec<String> {
        let read = |answer: &Answer| match answer {
            Answer::Written(editor) => editor.read(cx).text().to_owned(),
            Answer::Chosen(option) => option.clone(),
        };
        self.answers.iter().map(read).collect()
    }

    /// Puts the keyboard on the first one that is written, or on the first there is.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match self.written_from(0) {
            Some(editor) => editor.update(cx, |editor, cx| editor.focus(window, cx)),
            // A choice is somewhere to go once it has been drawn.
            None => window.on_next_frame(|window, cx| window.focus_next(cx)),
        }
    }

    fn written_from(&self, first: usize) -> Option<Entity<Editor>> {
        self.answers.iter().skip(first).find_map(|answer| match answer {
            Answer::Written(editor) => Some(editor.clone()),
            Answer::Chosen(_) => None,
        })
    }

    /// Enter: to the next one that is written, and from the last one it is done. At once, so that
    /// the next letter is already the other field's.
    fn go_on(&mut self, from: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.written_from(from + 1) {
            Some(editor) => editor.update(cx, |editor, cx| editor.focus(window, cx)),
            None => cx.emit(FieldsEvent::Submit),
        }
    }

    fn choose(&mut self, i: usize, option: &str, cx: &mut Context<Self>) {
        if let Some(Answer::Chosen(chosen)) = self.answers.get_mut(i) {
            *chosen = option.to_owned();
            cx.emit(FieldsEvent::Changed);
            cx.notify();
        }
    }

    /// Side by side while they fit, and otherwise in a box that opens: as tall either way.
    fn choice(&self, i: usize, name: SharedString, chosen: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let options: Vec<SharedString> =
            self.questions[i].options.iter().map(|option| option.trim()).filter(|option| !option.is_empty()).map(|option| option.to_owned().into()).collect();
        let on = options.iter().position(|option| option == chosen.trim());
        let picks = options.clone();
        let pick = cx.listener(move |fields: &mut Self, at: &usize, _, cx| fields.choose(i, &picks[*at], cx));
        let pick = move |at: &usize, window: &mut Window, cx: &mut App| pick(at, window, cx);
        let row = move |room: gpui::Size<Pixels>, window: &mut Window, cx: &mut App| {
            div().flex().size_full().items_center().map(|el| {
                if options.is_empty() {
                    el.child(Label::new("—").ink(Ink::Secondary))
                } else if options.len() <= SIDE_BY_SIDE && side_by_side(&options, window, cx) <= room.width {
                    el.child(Segmented::new(("choice", i), name, options, on).on_change(pick))
                } else {
                    el.child(Select::new(("choice", i), name, options, on).on_change(pick))
                }
            })
        };
        div().h(CONTROL).on_action(cx.listener(move |fields, _: &keys::Next, window, cx| fields.go_on(i, window, cx))).child(container_query(row))
    }
}

/// How wide [`Segmented`] is with all its words in sight.
fn side_by_side(options: &[SharedString], window: &Window, cx: &App) -> Pixels {
    let one = |option: &SharedString| (width_of(option, Face::BODY, window, cx) + WIDE * 2.0).max(px(28.0));
    options.iter().map(one).fold(px(2.0) * (options.len() + 1), |sum, one| sum + one)
}

/// How wide some words are on one line.
pub(super) fn width_of(words: &SharedString, face: Face, window: &Window, cx: &App) -> Pixels {
    let run = TextRun { len: words.len(), font: face.font(cx), color: Default::default(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(words.clone(), face.size(cx), &[run], None).width()
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::with_capacity(self.answers.len());
        for (i, answer) in self.answers.iter().enumerate() {
            let name = SharedString::from(label(&self.questions[i].name));
            let control = match answer {
                Answer::Written(editor) => {
                    let field = TextField::new(editor, name.clone()).rows(1, usize::MAX);
                    self.page.iter().fold(field, |field, page| field.on_page(page)).into_any_element()
                }
                Answer::Chosen(chosen) => self.choice(i, name.clone(), chosen, cx).into_any_element(),
            };
            rows.push(div().flex().flex_col().gap(TIGHT).child(Label::new(name).silent().truncate()).child(control));
        }
        div().w_full().flex().flex_col().gap(WIDE).children(rows)
    }
}

/// The text the answers make; in it, where each one is; and where a question that has none left its
/// name.
fn written(spec: &FormSpec, answers: &[String]) -> (String, Vec<Range<usize>>, Vec<Range<usize>>) {
    let (mut text, mut answered, mut missing) = (String::new(), Vec::new(), Vec::new());
    for piece in spec.pieces() {
        let from = text.len();
        let found = match piece {
            Piece::Text(fixed) => {
                text.push_str(fixed);
                continue;
            }
            Piece::Date(_) => {
                text.push_str(&spec.date_text());
                &mut answered
            }
            Piece::Blank(name, _) => match spec.answer_to(answers, name) {
                "" => {
                    text.push_str(&label(name));
                    &mut missing
                }
                answer => {
                    text.push_str(answer);
                    &mut answered
                }
            },
        };
        found.push(from..text.len());
    }
    (text, answered, missing)
}

/// The text as it will be written: the answers and today's date told from the rest, and the name of
/// a question, faintly, while it has no answer.
pub fn result(spec: &FormSpec, answers: &[String]) -> impl IntoElement + use<> {
    let (text, answered, missing) = written(spec, answers);
    Label::new(text).wrap().marked(answered).faint(missing).spoken("result")
}

/// How tall the window is for them before it has been drawn: with every answer and the text in one line.
pub(super) fn height(spec: &FormSpec, cx: &App) -> Pixels {
    let line = Face::BODY.line_height(cx);
    let fields = (line + TIGHT + CONTROL + WIDE) * spec.fields.len();
    around(cx) + fields - WIDE + SECTION_GAP * 2.0 + Face::CAPTION.line_height(cx) + TIGHT + line + px(22.0)
}

/// What there is of the window over and under what scrolls.
fn around(cx: &App) -> Pixels {
    SECTION_PAD * 2.0 + Face::STRONG.line_height(cx) + WIDE + CONTROL
}

/// Where there is more, over or under, it melts into the window instead of being cut. Not in a contrast
/// theme, which has no colours in between.
fn melted(scroll: &ScrollHandle, cx: &App) -> impl IntoElement + use<> {
    let (scroll, p) = (scroll.clone(), Theme::of(cx).palette);
    let paint = move |at: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        let (above, most) = (-scroll.offset().y, scroll.max_offset().y);
        // The bar keeps its own room.
        let edge = size(at.size.width - SECTION_PAD, MELTED);
        let mut melt = |top: Pixels, angle: f32, more: Pixels| {
            let shade = linear_gradient(angle, linear_color_stop(p.window, 0.0), linear_color_stop(p.window.alpha(0.0), 1.0));
            window.paint_quad(fill(Bounds::new(point(at.left(), top), edge), shade.opacity((more / MELTED).clamp(0.0, 1.0))));
        };
        if !p.contrast {
            melt(at.top(), 180.0, above);
            melt(at.bottom() - MELTED, 0.0, most - above);
        }
    };
    canvas(|_, _, _| {}, paint).absolute().inset_0()
}

pub struct Questions {
    session: Entity<Session>,
    fields: Entity<Fields>,
    scroll: ScrollHandle,
    text: ScrollHandle,
    /// Where the title comes from: the words of the row that was picked.
    from: Option<Point<Pixels>>,
    travel: Spring,
    come: Cascade,
    _told: [Subscription; 2],
}

impl Questions {
    /// It takes the keyboard. `from` is where the words of the title were in the window, if they were:
    /// there they stay, and nothing else comes, until [`Self::set_off`].
    pub fn new(session: Entity<Session>, from: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fields = cx.new(|cx| match &session.read(cx).form {
            Some(form) => Fields::new(&form.spec.clone(), window, cx),
            None => Fields::new(&FormSpec::default(), window, cx),
        });
        fields.update(cx, |fields, cx| fields.focus(window, cx));
        let mut come = Cascade::new(STEP);
        if from.is_none() {
            come.show(Duration::ZERO);
        }
        let told = [cx.observe(&session, |_, _, cx| cx.notify()), cx.subscribe(&fields, Self::hear)];
        Self { session, fields, scroll: ScrollHandle::new(), text: ScrollHandle::new(), from, travel: Spring::phase(0.0), come, _told: told }
    }

    /// Nothing is left of what was here: the title goes to its place, and the rest comes once it has
    /// passed.
    pub fn set_off(&mut self) {
        self.travel.to(1.0, CROSS);
    }

    fn hear(&mut self, fields: Entity<Fields>, event: &FieldsEvent, cx: &mut Context<Self>) {
        match event {
            FieldsEvent::Changed => {
                let answers = fields.read(cx).answers(cx);
                self.session.update(cx, |session, cx| {
                    if let Some(form) = &mut session.form {
                        form.answers = answers;
                    }
                    cx.notify();
                });
            }
            FieldsEvent::Submit => self.insert(cx),
        }
    }

    fn insert(&mut self, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| cx.emit(session.accept()));
    }
}

impl Render for Questions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let travel = self.travel.frame(window, cx);
        let away = self.from.map_or(Point::default(), |from| (from - point(SECTION_PAD, SECTION_PAD)) * (1.0 - travel));
        // Nothing comes under the title while it is on its way.
        if self.travel.target() == 1.0 && away.y <= PASSED {
            self.come.show(Duration::ZERO);
        }
        let come = self.come.frame(3, window, cx);
        // Only what does not fit follows the caret: until the window has grown, nothing moves.
        let more = self.session.read(cx).tall.is_some_and(|tall| px(tall) > window.viewport_size().height);
        self.fields.update(cx, |fields, _| fields.page = more.then(|| self.scroll.clone()));

        let session = self.session.read(cx);
        let Some(form) = &session.form else { return div() };
        let (lang, around) = (session.lang, around(cx));
        let title = Label::strong(form.title.clone()).truncate().spoken("title");
        let text = Scrolling::new("text", &self.text).max_h(Face::BODY.line_height(cx) * LINES).child(result(&form.spec, &form.answers));
        let content = div()
            .relative()
            .flex()
            .flex_col()
            .px(SECTION_PAD)
            .pb(SECTION_GAP)
            .child(measured(&self.session, around))
            .child(risen(div(), come[0]).child(self.fields.clone()))
            .child(
                risen(div(), come[1])
                    .pt(SECTION_GAP)
                    .flex()
                    .flex_col()
                    .gap(TIGHT)
                    .child(Label::caption(preview_label(lang)).ink(Ink::Secondary).silent())
                    .child(inset(cx).child(text)),
            );
        let buttons = risen(div(), come[2])
            .flex()
            .flex_none()
            .justify_end()
            .gap(GAP)
            .px(SECTION_PAD)
            .child(Button::new("insert", insert_label(lang)).accent().action(keys::Insert))
            .child(Button::new("cancel", lang.strings().cancel).on_click(cx.listener(|questions, _, _, cx| {
                questions.session.update(cx, |_, cx| cx.emit(Outcome::Dismiss));
            })));
        div()
            .key_context("Questions")
            .on_action(cx.listener(|questions, _: &keys::Insert, _, cx| questions.insert(cx)))
            .size_full()
            .flex()
            .flex_col()
            .py(SECTION_PAD)
            .child(div().relative().left(away.x).top(away.y).flex_none().pb(WIDE).px(SECTION_PAD).flex().child(title))
            .child(
                div().relative().flex_1().min_h_0().flex().flex_col().child(Scrolling::new("questions", &self.scroll).flex_1().child(content)).child(melted(&self.scroll, cx)),
            )
            .child(buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_says_which_answers_are_there_and_which_are_not() {
        let named = |name: &str| FormField { name: name.into(), ..Default::default() };
        let spec = FormSpec { template: "¡[[ñu]] y [[b]], [[ñu]]!".into(), fields: vec![named("ñu"), named("b")], date: None };
        let (text, answered, missing) = written(&spec, &["".into(), "té".into()]);
        assert_eq!(text, "¡Ñu y té, Ñu!");
        let said = |ranges: &[Range<usize>]| ranges.iter().map(|range| text[range.clone()].to_owned()).collect::<Vec<_>>();
        assert_eq!((said(&answered), said(&missing)), (vec!["té".to_owned()], vec!["Ñu".to_owned(), "Ñu".to_owned()]));
    }
}
