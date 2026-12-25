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

//! What the expansion will write, as it is being made: today's date and an answer to each question in
//! their places. An answer is there to be tried: a press goes to the next option of a list, or opens a
//! box to write another. Nothing tried is saved.
//!
//! It is as tall as its text up to the room there is, always a number of whole lines, and scrolls from
//! there on. The answers are pressed through buttons laid over the letters, so that the keyboard and
//! Narrator find them too.
//!
//! **Not here:** what the text is (`crate::yaml::form`), and which answer follows the question's own
//! (`crate::app::draft::Tried`).

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Div, Entity, FocusHandle, HighlightStyle, Hsla, Pixels, Role, ScrollHandle, StyledText,
    Subscription, TextRun, Window, canvas, container_query, div, point, prelude::*, px,
};
use khipu_kit::keys::{focus_ring, is_keyed};
use khipu_kit::metrics::{GAP, RADIUS, ROW_GAP, SECTION_PAD, TIGHT};
use khipu_kit::motion::{MELT, Spring};
use khipu_kit::{
    Editor as Field, Face, FieldEvent, Icon, Ink, Label, Place, Popup, Scrolling, TextField, Theme, glyph, heading, inset, paint_pill, section, stretches,
};

use super::{draft, flow};
use crate::app::draft::{EditState, Tried};
use crate::app::words;
use crate::i18n::Lang;
use crate::screens::Khipu;
use crate::yaml::form::{self, FieldKind, FormSpec, Piece};

/// The tallest the text is, under the form.
const TALLEST: Pixels = px(168.0);
const LEAST_LINES: f32 = 3.0;
/// How far the pill of an answer reaches past its letters.
const REACH: Pixels = px(3.0);

/// A question as it is in the preview.
struct Spot {
    focus: FocusHandle,
    lit: Spring,
}

/// The box an answer is written in.
struct Typing {
    question: usize,
    long: bool,
    field: Entity<Field>,
    _told: Subscription,
}

pub struct Preview {
    khipu: Khipu,
    /// It has a column of its own.
    pub beside: bool,
    /// One for each place of the text that is an answer.
    spots: Vec<Spot>,
    over: Option<usize>,
    /// The place whose box is open, or was last.
    at: usize,
    popup: Popup,
    /// The place whose box was open when the button of the mouse went down.
    pressed: Option<usize>,
    typing: Option<Typing>,
    scroll: ScrollHandle,
    _watching: Subscription,
}

/// The text with its answers, and what each part of it that is not fixed stands for.
struct Written {
    text: String,
    /// The parts that are not always the same, and whether there is something in them yet.
    parts: Vec<(Range<usize>, bool)>,
    /// Each answer, and which question it is to.
    answers: Vec<(Range<usize>, usize)>,
}

fn written(spec: &FormSpec, answers: &[String]) -> Written {
    let mut made = Written { text: String::new(), parts: Vec::new(), answers: Vec::new() };
    for piece in spec.pieces() {
        let from = made.text.len();
        let answered = match piece {
            Piece::Text(text) => {
                made.text.push_str(text);
                continue;
            }
            Piece::Date(_) => {
                made.text.push_str(&spec.date_text());
                true
            }
            Piece::Blank(name, _) => {
                let answer = spec.answer_to(answers, name);
                made.text.push_str(&if answer.is_empty() { form::label(name) } else { answer.to_owned() });
                if let Some(question) = spec.fields.iter().position(|field| field.name == name) {
                    made.answers.push((from..made.text.len(), question));
                }
                !answer.is_empty()
            }
        };
        made.parts.push((from..made.text.len(), answered));
    }
    made
}

impl Preview {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            _watching: khipu.watch(cx),
            khipu: khipu.clone(),
            beside: false,
            spots: Vec::new(),
            over: None,
            at: 0,
            popup: Popup::light(cx),
            pressed: None,
            typing: None,
            scroll: ScrollHandle::new(),
        }
    }

    fn spec(&self, cx: &App) -> Option<FormSpec> {
        draft(&self.khipu, cx).map(|draft| draft.as_spec(&draft.replace))
    }

    fn answers(&self, spec: &FormSpec, cx: &App) -> Vec<String> {
        self.khipu.memory.editor.read(cx).tried.answers(spec)
    }

    fn answer(&self, question: usize, answer: String, cx: &mut Context<Self>) {
        let Some(spec) = self.spec(cx) else { return };
        let mut answers = self.answers(&spec, cx);
        if let Some(own) = answers.get_mut(question) {
            *own = answer;
            self.khipu.memory.editor.update(cx, |memory, _| memory.tried = Tried::new(&spec, &answers));
            cx.notify();
        }
    }

    /// The next option, or a box to write in under the answer.
    fn press(&mut self, spot: usize, question: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spec) = self.spec(cx) else { return };
        let Some(field) = spec.fields.get(question) else { return };
        let answer = self.answers(&spec, cx).swap_remove(question);
        if field.kind == FieldKind::Choice {
            if let Some(next) = field.next_option(&answer) {
                self.answer(question, next.clone(), cx);
            }
            return;
        }
        // Letting go on the one that was open is closing it.
        if self.pressed.take() == Some(spot) {
            return;
        }
        let long = field.kind == FieldKind::Long;
        let field = cx.new(|cx| if long { Field::area(window, cx) } else { Field::line(window, cx) }.with_text(&answer));
        let told = cx.subscribe_in(&field, window, move |this, field, event, window, cx| match event {
            FieldEvent::Changed => this.answer(question, field.read(cx).text().to_owned(), cx),
            FieldEvent::Enter { .. } if !long => this.popup.close(window, cx),
            _ => {}
        });
        self.at = spot;
        self.popup.open(window, cx);
        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        self.typing = Some(Typing { question, long, field, _told: told });
        cx.notify();
    }

    /// What it says over the text: «Así quedará al escribir ;hola.», the trigger as it is typed.
    fn sentence(&self, draft: &EditState, lang: Lang, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let trigger = draft.trigger();
        let whole = if draft.word.trim().is_empty() {
            words::in_lang(lang, "Así quedará tu texto.", "How your text will look.", "Ganito lalabas ang teksto mo.", "आपका टेक्स्ट ऐसा दिखेगा।")
        } else {
            words::in_lang(
                lang,
                "Así quedará al escribir {trigger}.",
                "How it looks when you type {trigger}.",
                "Ganito ito lalabas kapag tinype mo ang {trigger}.",
                "{trigger} लिखने पर ऐसा दिखेगा।",
            )
        };
        let (before, after) = whole.split_once("{trigger}").unwrap_or((whole, ""));
        let name = if before.len() == whole.len() { "" } else { trigger.as_str() };
        let p = Theme::of(cx).palette;
        let run = |face: Face, text: &str, color: Hsla| TextRun {
            len: text.len(),
            font: face.font(cx),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = [run(Face::BODY, before, p.text), run(Face::CODE, name, p.accent), run(Face::BODY, after, p.text)];
        let text = format!("{before}{name}{after}");
        let lift = Face::BODY.lift(window, cx);
        let words = StyledText::new(text.clone()).with_runs(runs.into_iter().filter(|run| run.len > 0).collect());
        Face::BODY.on(div(), cx).id("sentence").role(Role::Label).aria_label(text).child(div().mt(-lift).mb(lift).child(words))
    }

    fn card(&mut self, tallest: Pixels, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (Some(draft), Some(spec)) = (draft(&self.khipu, cx).cloned(), self.spec(cx)) else { return div() };
        let lang = self.khipu.model.read(cx).settings.lang;
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let quietly = |words: &'static str| Label::caption(words).ink(Ink::Secondary).wrap();

        let empty = draft.replace.trim().is_empty();
        let result = if empty {
            let none = say("Tu texto aparecerá aquí", "Your text will appear here", "Lalabas ang teksto mo rito", "आपका टेक्स्ट यहाँ दिखेगा");
            Label::new(none).ink(Ink::Tertiary).wrap().into_any_element()
        } else {
            let answers = self.answers(&spec, cx);
            self.result(&spec, written(&spec, &answers), window, cx).into_any_element()
        };
        let line = Face::BODY.line_height(cx);
        let lines = ((tallest - ROW_GAP * 2.0) / line).floor().max(LEAST_LINES);
        // The pills and the rings reach into the margin.
        let result = div().px(TIGHT).child(result);
        let result = inset(cx).px(GAP).child(Scrolling::new("result", &self.scroll).max_h(line * lines).child(result));

        let pieces = spec.pieces();
        let only_date = matches!(pieces.as_slice(), [Piece::Date(_)]).then(|| {
            quietly(say(
                "La fecha se calcula cada vez que escribes el activador.",
                "The date is worked out each time you type the trigger.",
                "Kinakalkula ang petsa sa tuwing ita-type mo ang trigger.",
                "हर बार ट्रिगर लिखने पर तारीख़ की गणना होती है।",
            ))
        });
        let try_it = pieces.iter().any(|piece| matches!(piece, Piece::Blank(..))).then(|| {
            quietly(say(
                "Haz clic en una respuesta para probar otra",
                "Click an answer to try another",
                "I-click ang isang sagot para sumubok ng iba",
                "दूसरा आज़माने के लिए किसी जवाब पर क्लिक करें",
            ))
        });
        let title = heading(say("Vista previa", "Preview", "Preview", "पूर्वावलोकन"));
        section(cx)
            .w_full()
            .gap(ROW_GAP)
            .child(div().flex().items_center().gap(GAP).child(Icon::new(glyph::VIEW).ink(Ink::Secondary)).child(title))
            .child(self.sentence(&draft, lang, window, cx))
            .child(result)
            .children(only_date)
            .children(try_it)
            .children(self.typing_box(&spec, window, cx))
    }

    fn typing_box(&self, spec: &FormSpec, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let typing = self.typing.as_ref()?;
        let name = form::label(&spec.fields.get(typing.question)?.name);
        let field = TextField::new(&typing.field, name).rows(if typing.long { 2 } else { 1 }, 6);
        self.popup.card(Place::below().width(px(280.0)), window, cx, |_, _| flow().child(field))
    }

    /// The text, the pills behind the answers and the buttons over them.
    fn result(&mut self, spec: &FormSpec, made: Written, window: &mut Window, cx: &mut Context<Self>) -> Div {
        while self.spots.len() < made.answers.len() {
            self.spots.push(Spot { focus: cx.focus_handle().tab_stop(true), lit: Spring::phase(0.0) });
        }
        let open = self.popup.is_open(cx);
        let typed = self.typing.as_ref().filter(|_| open).map(|typing| typing.question);
        let over = self.over.and_then(|over| made.answers.get(over)).map(|(_, question)| *question);
        let mut lit = Vec::with_capacity(made.answers.len());
        for (spot, (_, question)) in self.spots.iter_mut().zip(&made.answers) {
            let wanted = typed == Some(*question) || over == Some(*question) || is_keyed(&spot.focus, window);
            spot.lit.to(f32::from(wanted), MELT);
            lit.push(spot.lit.frame(window, cx).clamp(0.0, 1.0));
        }

        let lift = Face::BODY.lift(window, cx);
        // Told from the words round them in every theme, as what a search finds is.
        let mark = Theme::of(cx).palette.mark();
        let missing = HighlightStyle { color: Some(Ink::Secondary.color(cx)), ..Default::default() };
        let parts = made.parts.iter().map(|(range, answered)| (range.clone(), if *answered { mark } else { missing }));
        let words = StyledText::new(made.text.clone()).with_highlights(parts);
        let layout = words.layout().clone();
        let at = Rc::new(made.answers);

        let behind = {
            let (layout, at) = (layout.clone(), at.clone());
            canvas(
                |_, _, _| {},
                move |_, _, window, cx| {
                    for ((range, _), &lit) in at.iter().zip(&lit).filter(|(_, lit)| **lit > 0.0) {
                        for part in stretches(&layout, range) {
                            paint_pill(reaching(part, lift), 0.0, lit, window, cx);
                        }
                    }
                },
            )
        };
        let (this, popup, open_at) = (cx.entity(), self.popup.clone(), self.at);
        let spots: Vec<_> = self.spots.iter().map(|spot| spot.focus.clone()).collect();
        let said: Vec<_> = at.iter().map(|(range, question)| (spec.fields[*question].name.clone(), made.text[range.clone()].to_owned())).collect();
        let over = canvas(
            move |_, window, cx| {
                let mut buttons = Vec::new();
                for (spot, (range, question)) in at.iter().enumerate() {
                    let parts = stretches(&layout, range);
                    if spot == open_at && let Some(first) = parts.last() {
                        popup.beside(*first, cx);
                    }
                    for (part, bounds) in parts.into_iter().map(|part| reaching(part, lift)).enumerate() {
                        let (name, answer) = &said[spot];
                        let button = Self::button(&this, (spot, *question, part), &spots[spot], (name, answer), window, cx);
                        let mut button = button.w(bounds.size.width).h(bounds.size.height).into_any_element();
                        button.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
                        buttons.push(button);
                    }
                }
                buttons
            },
            |_, buttons: Vec<AnyElement>, window, cx| {
                for mut button in buttons {
                    button.paint(window, cx);
                }
            },
        );
        let text = div().id("text").role(Role::Label).aria_label(made.text).mt(-lift).mb(lift).child(words);
        Face::BODY
            .on(div(), cx)
            .relative()
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.pressed = this.popup.is_open(cx).then_some(this.at)))
            .child(behind.absolute().inset_0())
            .child(text)
            .child(over.absolute().inset_0())
    }

    /// Over a row of an answer. Only its first row is told and reached with the keyboard.
    fn button(
        this: &Entity<Self>,
        (spot, question, part): (usize, usize, usize),
        focus: &FocusHandle,
        (name, answer): (&str, &str),
        window: &Window,
        cx: &App,
    ) -> gpui::Stateful<Div> {
        let (over, press) = (this.clone(), this.clone());
        div()
            .id(("answer", spot * 1000 + part))
            .relative()
            .cursor_pointer()
            .on_hover(move |on, _, cx| {
                over.update(cx, |this, cx| {
                    if *on {
                        this.over = Some(spot);
                    } else if this.over == Some(spot) {
                        this.over = None;
                    }
                    cx.notify();
                });
            })
            .on_click(move |_, window, cx| press.update(cx, |this, cx| this.press(spot, question, window, cx)))
            .when(part == 0, |el| {
                el.track_focus(focus).role(Role::Button).aria_label(form::label(name)).aria_description(answer.to_owned())
            })
            .children(is_keyed(focus, window).then(|| focus_ring(RADIUS, cx)))
    }
}

/// The row of an answer as its pill has it, where its letters are.
fn reaching(part: Bounds<Pixels>, lift: Pixels) -> Bounds<Pixels> {
    Bounds::from_corners(part.origin + point(-REACH, lift), part.bottom_right() + point(REACH, lift))
}

/// What there is of the card besides the text, in the column beside the form.
fn around(cx: &App) -> Pixels {
    SECTION_PAD * 2.0 + Face::BODY.line_height(cx) * 3.0 + Face::CAPTION.line_height(cx) * 2.0 + ROW_GAP * 3.0
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.beside {
            return self.card(TALLEST, window, cx).into_any_element();
        }
        let this = cx.entity();
        let card = move |room: gpui::Size<Pixels>, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.card((room.height - around(cx)).max(TALLEST), window, cx))
        };
        container_query(card).size_full().into_any_element()
    }
}
