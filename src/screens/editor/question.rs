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

//! What opens beside a question's pill: what it asks, and whether it is answered by writing or by
//! picking. There is nothing to accept: each change is in the draft as it is made.
//!
//! The box of the name can hold what no question can be called. Then the text keeps the last name that
//! could be, and the box goes back to it when the keyboard leaves.
//!
//! **Not here:** which names can be, and what a list starts with (`crate::app::draft`).

use gpui::{Context, Entity, EventEmitter, Focusable, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, TIGHT};
use khipu_kit::motion::Presence;
use khipu_kit::{Button, Editor as Field, FieldEvent, Icon, Ink, Label, Popup, Segmented, TextField, Unfold, glyph};

use super::{draft, edit, flow};
use crate::app::words;
use crate::screens::Khipu;
use crate::yaml::form::{self, FieldKind, FormField};

/// Rows of a starting answer before it scrolls.
const ROWS: usize = 6;

/// It is called something else now.
pub struct Renamed {
    pub old: String,
    pub new: String,
}

struct Choice {
    id: usize,
    field: Entity<Field>,
    there: Presence<()>,
    _told: Subscription,
}

pub struct Question {
    khipu: Khipu,
    /// The text its pill is in.
    text: Entity<Field>,
    name: String,
    named: Entity<Field>,
    start: Entity<Field>,
    choices: Vec<Choice>,
    /// How many choices there have been.
    count: usize,
    _watching: [Subscription; 4],
}

impl EventEmitter<Renamed> for Question {}

impl Question {
    pub fn new(khipu: &Khipu, text: &Entity<Field>, popup: Popup, name: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = draft(khipu, cx).and_then(|draft| draft.fields.iter().find(|field| field.name == name).cloned());
        let field = field.unwrap_or_else(|| FormField { name: name.clone(), ..Default::default() });
        let named = cx.new(|cx| Field::line(window, cx).with_text(&name));
        let start = cx.new(|cx| Field::area(window, cx).with_text(&field.default));
        let focus = named.focus_handle(cx);
        let watching = [
            khipu.watch(cx),
            cx.subscribe_in(&named, window, move |question, _, event, window, cx| match event {
                FieldEvent::Changed => question.rename(window, cx),
                FieldEvent::Enter { .. } => popup.close(window, cx),
                _ => {}
            }),
            cx.on_blur(&focus, window, |_, window, cx| cx.defer_in(window, |question, _, cx| question.keep_name(cx))),
            cx.subscribe(&start, |question, field, event, cx| {
                if *event == FieldEvent::Changed {
                    let text = field.read(cx).text().to_owned();
                    question.set(cx, |field| field.default = text);
                }
            }),
        ];
        let mut question =
            Self { khipu: khipu.clone(), text: text.clone(), name, named, start, choices: Vec::new(), count: 0, _watching: watching };
        question.offer(&field.options, window, cx);
        question
    }

    /// The keyboard in its name, all of it selected to be typed over.
    pub fn name_it(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.named.update(cx, |named, cx| {
            named.focus(window, cx);
            named.select_all(window, cx);
        });
    }

    /// What it cannot be called is not left in the box.
    fn keep_name(&mut self, cx: &mut Context<Self>) {
        if self.named.read(cx).text() != self.name {
            let name = self.name.clone();
            self.named.update(cx, |field, cx| field.set_text(&name, cx));
        }
    }

    fn set(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut FormField)) {
        edit(&self.khipu, cx, |draft| change(draft.field_mut(&self.name)));
    }

    /// Asks it by what is in the box, if a question can be called that, in every place it is in.
    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new = self.named.read(cx).text().trim().to_owned();
        let text = self.text.read(cx).text().to_owned();
        let old = self.name.clone();
        if edit(&self.khipu, cx, |draft| draft.rename_blank(&mut text.clone(), &old, &new)) != Some(true) {
            return;
        }
        let places = form::markers(&text).into_iter().filter(|(_, name)| *name == old);
        let changes: Vec<_> = places.map(|(range, _)| (range, format!("[[{new}]]"))).collect();
        self.name.clone_from(&new);
        self.text.update(cx, |text, cx| text.follow(&changes, window, cx));
        cx.emit(Renamed { old, new });
        cx.notify();
    }

    /// Answered by picking, or by writing.
    fn pick(&mut self, by_picking: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !by_picking {
            self.set(cx, |field| field.kind = FieldKind::Short);
            return;
        }
        let name = self.name.clone();
        let started = edit(&self.khipu, cx, |draft| draft.offer_options(&name).then(|| draft.field_mut(&name).options.clone())).flatten();
        if let Some(options) = started {
            self.start.update(cx, |start, cx| start.set_text("", cx));
            self.offer(&options, window, cx);
            self.write_in(0, window, cx);
        }
    }

    fn offer(&mut self, options: &[String], window: &mut Window, cx: &mut Context<Self>) {
        self.choices.clear();
        for option in options {
            let choice = self.choice(option, Presence::of(()), window, cx);
            self.choices.push(choice);
        }
    }

    fn choice(&mut self, text: &str, there: Presence<()>, window: &mut Window, cx: &mut Context<Self>) -> Choice {
        let field = cx.new(|cx| Field::line(window, cx).with_text(text));
        self.count += 1;
        let id = self.count;
        let told = cx.subscribe_in(&field, window, move |question, field, event, window, cx| match event {
            FieldEvent::Changed => question.keep(cx),
            // The next one, once there is something in this.
            FieldEvent::Enter { .. } if !field.read(cx).text().trim().is_empty() => question.add(Some(id), window, cx),
            _ => {}
        });
        Choice { id, field, there, _told: told }
    }

    fn keep(&self, cx: &mut Context<Self>) {
        let there = self.choices.iter().filter(|choice| choice.there.is_shown());
        let options = there.map(|choice| choice.field.read(cx).text().to_owned()).collect();
        self.set(cx, |field| field.options = options);
    }

    /// One more, after the one called `after` or at the end, and the keyboard in it.
    fn add(&mut self, after: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let mut there = Presence::default();
        there.show(());
        let choice = self.choice("", there, window, cx);
        let at = after.and_then(|after| self.choices.iter().position(|choice| choice.id == after)).map_or(self.choices.len(), |at| at + 1);
        self.choices.insert(at, choice);
        self.write_in(at, window, cx);
        self.keep(cx);
    }

    /// The keyboard goes to the one that takes its place, or to the last.
    fn remove(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.choices.iter().position(|choice| choice.id == id) else { return };
        self.choices[at].there.hide();
        let shown = |choice: &Choice| choice.there.is_shown();
        let next = self.choices[at..].iter().position(shown).map(|next| at + next);
        if let Some(next) = next.or_else(|| self.choices[..at].iter().rposition(shown)) {
            self.write_in(next, window, cx);
        }
        self.keep(cx);
    }

    fn write_in(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(choice) = self.choices.get(at) {
            choice.field.update(cx, |field, cx| field.focus(window, cx));
        }
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.khipu.model.read(cx).settings.lang;
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let kind = draft(&self.khipu, cx).and_then(|draft| draft.fields.iter().find(|field| field.name == self.name)).map(|field| field.kind);
        let by_picking = kind == Some(FieldKind::Choice);
        // What is said of the field under it, which has it for a name.
        let over = |words: &'static str| Label::caption(words).ink(Ink::Secondary).wrap().silent();

        let asks = say("Qué preguntar", "What to ask", "Ano ang itatanong", "क्या पूछना है");
        let name = TextField::new(&self.named, asks).placeholder(say("¿Qué día?", "Which day?", "Anong araw?", "कौन-सा दिन?"));
        let kinds = [
            say("Respuesta escrita", "Typed answer", "Isusulat na sagot", "लिखा हुआ जवाब"),
            say("Opciones", "Options", "Mga pagpipilian", "विकल्प"),
        ];
        let kinds = Segmented::new("kind", say("Respuesta", "Answer", "Sagot", "जवाब"), kinds, Some(usize::from(by_picking)))
            .on_change(cx.listener(|question, kind: &usize, window, cx| question.pick(*kind == 1, window, cx)));

        let answer = if by_picking {
            let there = self.choices.iter().filter(|choice| choice.there.is_shown()).count();
            let missing = self.choices.iter().all(|choice| !choice.there.is_shown() || choice.field.read(cx).text().trim().is_empty());
            let remove = say("Quitar opción", "Remove option", "Alisin ang pagpipilian", "विकल्प हटाएँ");
            let option = say("Opción", "Option", "Pagpipilian", "विकल्प");
            let mut rows = Vec::new();
            for (i, choice) in self.choices.iter_mut().enumerate() {
                let Some((_, share)) = choice.there.frame(window, cx) else { continue };
                let id = choice.id;
                let cross = Button::icon(("remove", id), glyph::CLOSE, remove)
                    .disabled(there < 2 || !choice.there.is_shown())
                    .on_click(cx.listener(move |question, _, window, cx| question.remove(id, window, cx)));
                let field = TextField::new(&choice.field, format!("{option} {}", i + 1)).trailing(cross);
                rows.push(Unfold::new(("option", id), share).child(div().pt(TIGHT).opacity(share).child(field)));
            }
            self.choices.retain(|choice| choice.there.content().is_some());
            let add = Button::new("add", say("Añadir opción", "Add option", "Magdagdag ng pagpipilian", "विकल्प जोड़ें"))
                .subtle()
                .leading(Icon::new(glyph::ADD))
                .on_click(cx.listener(|question, _, window, cx| question.add(None, window, cx)));
            div()
                .child(
                    Label::caption(say("La primera sale elegida", "The first one starts selected", "Nakapili na ang una", "पहला पहले से चुना रहता है"))
                        .ink(Ink::Secondary)
                        .wrap(),
                )
                .children(rows)
                .child(div().pt(TIGHT).flex().child(add))
                .children(missing.then(|| {
                    let missing = say(
                        "Escribe al menos una opción para poder guardar.",
                        "Write at least one option to be able to save.",
                        "Sumulat ng kahit isang pagpipilian para makapag-save.",
                        "सहेजने के लिए कम से कम एक विकल्प लिखें।",
                    );
                    div().pt(TIGHT).child(Label::new(missing).ink(Ink::Caution).wrap())
                }))
        } else {
            let start = say("Respuesta inicial (opcional)", "Starting answer (optional)", "Panimulang sagot (opsyonal)", "शुरुआती जवाब (वैकल्पिक)");
            div().gap(TIGHT).child(over(start)).child(TextField::new(&self.start, start).rows(1, ROWS))
        };
        div()
            .flex()
            .flex_col()
            .gap(GAP)
            .child(flow().flex().flex_col().gap(TIGHT).child(over(asks)).child(name))
            .child(kinds)
            .child(flow().min_h(px(0.0)).child(answer.flex().flex_col()))
    }
}
