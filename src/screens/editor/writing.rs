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

//! The text an expansion writes, with its questions and its date as pills, and all that is done to it:
//! putting one in, making one of what is selected, and the menu of the field.
//!
//! The field owns the text while the page is there, and the draft follows it. A pill is a marker in that
//! text, so whatever puts one back (paste, undo) puts back a pill; what is set on a question stays in the
//! draft under its name, in the text or out of it, and goes with the name when an undo changes it back.
//!
//! **Not here:** how a pill is drawn, carried or stepped over (`khipu_kit::field`), and what is in the
//! bubble that opens beside one ([`super::question`], [`super::date`]).

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{Bounds, Context, Div, Entity, FocusHandle, Focusable, MouseButton, Pixels, ScrollHandle, Subscription, Window, canvas, div, prelude::*, px};
use khipu_kit::field::{Copy, Cut, Paste};
use khipu_kit::metrics::{CONTROL, GAP, RADIUS, TIGHT};
use khipu_kit::motion::{Presence, risen};
use khipu_kit::{Button, Editor as Field, FieldEvent, Glide, Icon, Item, Look, Pill, Place, Popup, TextField, Theme, glyph};

use super::date::Date;
use super::question::{Question, Renamed};
use super::{draft, edit};
use crate::app::draft::EditState;
use crate::app::markers::{self, Marker};
use crate::app::words;
use crate::i18n::Lang;
use crate::screens::Khipu;

/// The narrowest a bubble is.
const BUBBLE: Pixels = px(280.0);
const LINES: usize = 6;

/// What opens beside a pill.
struct Bubble {
    popup: Popup,
    about: About,
}

enum About {
    Question(Entity<Question>),
    Date(Entity<Date>),
}

pub struct Writing {
    khipu: Khipu,
    text: Entity<Field>,
    page: ScrollHandle,
    /// The one before is kept while it goes.
    bubbles: [Option<Bubble>; 2],
    /// The pill whose bubble was open when the button of the mouse went down: letting it go on the
    /// same one is closing it.
    pressed: Option<usize>,
    /// The button of the mouse is down in the text.
    held: bool,
    menu: Popup,
    /// «Preguntar esto», over what is selected.
    asking: Presence<()>,
    ask: FocusHandle,
    room: Rc<Cell<Bounds<Pixels>>>,
    glide: Glide,
    example: Presence<()>,
    /// The questions that have changed names, each with its first and its last.
    renamed: Vec<(String, String)>,
    _watching: [Subscription; 3],
}

/// The pills of a text, in bytes, and what each stands for.
fn pills(text: &str, date: &str) -> Vec<(Range<usize>, Marker)> {
    let byte = |at| markers::byte_at(text, at);
    markers::pills(text, date).into_iter().map(|pill| (byte(pill.chars.start)..byte(pill.chars.end), pill.what)).collect()
}

impl Writing {
    pub fn new(khipu: &Khipu, draft: &EditState, page: ScrollHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let date = draft.date.name.clone();
        let read = move |text: &str| {
            let face = |what| match what {
                Marker::Blank(name) => name.into(),
                Marker::Date => date.clone().into(),
            };
            pills(text, &date).into_iter().map(|(range, what)| Pill { range, face: face(what) }).collect()
        };
        let text = cx.new(|cx| Field::area(window, cx).with_pills(read).with_text(&draft.replace));
        let this = cx.entity();
        Self {
            _watching: [khipu.watch(cx), cx.subscribe_in(&text, window, Self::told), cx.observe_in(&this, window, |this, _, window, cx| this.follow(window, cx))],
            khipu: khipu.clone(),
            page,
            bubbles: [None, None],
            pressed: None,
            held: false,
            menu: Popup::new(cx),
            asking: Presence::default(),
            ask: cx.focus_handle(),
            room: Rc::default(),
            glide: Glide::default(),
            example: if draft.replace.trim().is_empty() { Presence::of(()) } else { Presence::default() },
            renamed: Vec::new(),
            text,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |text, cx| text.focus(window, cx));
    }

    fn lang(&self, cx: &Context<Self>) -> Lang {
        self.khipu.model.read(cx).settings.lang
    }

    fn told(&mut self, field: &Entity<Field>, event: &FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FieldEvent::Changed => {
                let text = field.read(cx).text().to_owned();
                edit(&self.khipu, cx, |draft| {
                    for (first, last) in &self.renamed {
                        draft.renamed_back(&text, first, last);
                    }
                    draft.replace = text;
                });
            }
            FieldEvent::PillPressed { range, .. } => {
                if self.pressed.take() != Some(range.start) {
                    self.open(range.start, window, cx);
                }
            }
            FieldEvent::Menu { at } => self.menu.open_at(*at, window, cx),
            FieldEvent::Enter { .. } => {}
        }
        cx.notify();
    }

    /// After anything here has changed, a bubble or the menu closing by itself included.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pill = self.text.read(cx).open_pill().is_some();
        match &self.bubbles[0] {
            // Its question is out of the text.
            Some(bubble) if bubble.popup.is_open(cx) && !pill => bubble.popup.clone().close(window, cx),
            Some(bubble) if !bubble.popup.is_open(cx) && pill => self.text.update(cx, |text, cx| text.set_open_pill(None, cx)),
            _ => {}
        }
    }

    /// Opens what is beside the pill that starts there.
    fn open(&mut self, start: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(date) = draft(&self.khipu, cx).map(|draft| draft.date.name.clone()) else { return };
        let what = pills(self.text.read(cx).text(), &date).into_iter().find(|(range, _)| range.start == start);
        let Some((_, what)) = what else { return };
        // The keyboard comes back to the text when it closes.
        self.focus(window, cx);
        let popup = Popup::light(cx);
        let about = match what {
            Marker::Blank(name) => {
                let question = cx.new(|cx| Question::new(&self.khipu, &self.text, popup.clone(), name, window, cx));
                cx.subscribe(&question, |this, _, renamed: &Renamed, _| this.was_renamed(&renamed.old, &renamed.new)).detach();
                About::Question(question)
            }
            Marker::Date => About::Date(cx.new(|cx| Date::new(&self.khipu, window, cx))),
        };
        self.text.update(cx, |text, cx| text.set_open_pill(Some(start), cx));
        self.beside(&popup, window, cx);
        popup.open(window, cx);
        self.bubbles.swap(0, 1);
        self.bubbles[0] = Some(Bubble { popup, about });
        cx.notify();
    }

    fn beside(&self, popup: &Popup, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.text.update(cx, |text, cx| {
            let start = text.open_pill()?.range.start;
            text.pill_bounds(start, window, cx)
        });
        if let Some(at) = at {
            popup.beside(at, cx);
        }
    }

    fn was_renamed(&mut self, old: &str, new: &str) {
        match self.renamed.iter_mut().find(|(_, last)| last == old) {
            Some((_, last)) => *last = new.to_owned(),
            None => self.renamed.push((old.to_owned(), new.to_owned())),
        }
    }

    /// What is selected, if there is something and none of it is a pill.
    fn picked(&self, cx: &Context<Self>) -> Option<Range<usize>> {
        let text = self.text.read(cx);
        let picked = text.selection();
        let clear = text.pills().iter().all(|pill| pill.range.end <= picked.start || picked.end <= pill.range.start);
        (!picked.is_empty() && clear).then_some(picked)
    }

    /// Makes a question of what is selected, or puts an empty one where the caret is, and opens it to be
    /// given a name.
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (lang, text) = (self.lang(cx), self.text.read(cx).text().to_owned());
        let end = self.text.read(cx).selection().end;
        let picked = self.picked(cx).filter(|picked| !text[picked.clone()].trim().is_empty()).unwrap_or(end..end);
        let made = edit(&self.khipu, cx, |draft| draft.ask_for(&text, &text[picked.clone()], lang));
        if let Some((_, marker)) = made {
            self.put(picked, &marker, window, cx);
            if let Some(Bubble { about: About::Question(question), .. }) = &self.bubbles[0] {
                question.update(cx, |question, cx| question.name_it(window, cx));
            }
        }
    }

    fn date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (lang, text) = (self.lang(cx), self.text.read(cx).text().to_owned());
        let end = self.text.read(cx).selection().end;
        if let Some(marker) = edit(&self.khipu, cx, |draft| draft.date_marker(&text, lang)) {
            self.put(end..end, &marker, window, cx);
        }
    }

    /// Puts a pill in the place of a range, and opens it.
    fn put(&mut self, range: Range<usize>, marker: &str, window: &mut Window, cx: &mut Context<Self>) {
        let start = range.start;
        self.text.update(cx, |text, cx| {
            text.menu_closed(cx);
            text.replace(range, marker, window, cx);
        });
        self.open(start, window, cx);
    }

    fn example(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.lang(cx);
        if let Some(example) = edit(&self.khipu, cx, |draft| draft.example(lang)) {
            self.text.update(cx, |text, cx| {
                text.replace(0..text.text().len(), &example, window, cx);
                text.focus(window, cx);
            });
        }
    }

    /// Over the first line of what is selected.
    fn floating(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let focused = self.ask.is_focused(window) || self.text.read(cx).focus_handle(cx).is_focused(window);
        let wanted = focused && !self.held && !self.menu.is_open(cx) && self.picked(cx).is_some();
        if wanted { self.asking.show(()) } else { self.asking.hide() }
        let share = self.asking.frame(window, cx)?.1;
        let at = self.text.update(cx, |text, cx| text.selection_bounds(window, cx))?.origin - self.room.get().origin;
        let name = words::in_lang(self.lang(cx), "Preguntar esto", "Ask for this", "Itanong ito", "यह पूछें");
        let button = Button::new("ask", name)
            .leading(Icon::new(glyph::RENAME))
            .focus(&self.ask)
            .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx)));
        let button = div()
            .id("ask-over")
            .flex_none()
            .rounded(RADIUS)
            .shadow(Theme::of(cx).palette.popup_shadow())
            // The text keeps the keyboard, and what is selected in it.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(button);
        // What is before it yields when it does not fit after.
        let before = div().w(at.x.max(px(0.0))).min_w_0();
        Some(div().absolute().left_0().right_0().top(at.y - TIGHT - CONTROL).flex().child(before).child(risen(button, share)))
    }

    fn lines(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let lang = self.lang(cx);
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let (none, clear) = (self.text.read(cx).selection().is_empty(), self.picked(cx).is_some());
        let on = |run: fn(&mut Field, &mut Window, &mut Context<Field>)| {
            let text = self.text.clone();
            move |_: &(), window: &mut Window, cx: &mut gpui::App| text.update(cx, |text, cx| run(text, window, cx))
        };
        let cut = Item::new(say("Cortar", "Cut", "I-cut", "काटें")).icon(glyph::CUT).action(Cut).disabled(none).on_pick(on(Field::cut));
        let copy = Item::new(say("Copiar", "Copy", "Kopyahin", "कॉपी करें")).icon(glyph::COPY).action(Copy).disabled(none);
        let copy = copy.on_pick(on(|text, _, cx| text.copy(cx)));
        let paste = Item::new(say("Pegar", "Paste", "I-paste", "चिपकाएँ")).icon(glyph::PASTE).action(Paste).on_pick(on(Field::paste));
        let ask = clear.then(|| {
            Item::new(say("Preguntar esto", "Ask for this", "Itanong ito", "यह पूछें"))
                .icon(glyph::RENAME)
                .on_pick(cx.listener(|this, _, window, cx| this.ask(window, cx)))
        });
        self.menu.menu(Place::below().width(px(240.0)), window, cx, |menu, _, _| {
            let menu = menu.named(say("Texto", "Text", "Teksto", "टेक्स्ट")).item(cut).item(copy).item(paste);
            match ask {
                Some(ask) => menu.separator().item(ask),
                None => menu,
            }
        })
    }

    fn buttons(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let lang = self.lang(cx);
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let question = Button::new("question", say("Pregunta", "Question", "Tanong", "सवाल"))
            .subtle()
            .leading(Icon::new(glyph::ADD))
            .tip(say(
                "Khipu te la hace cada vez que usas la expansión, y tu respuesta se escribe aquí. Si hay texto seleccionado, se convierte en la pregunta.",
                "Khipu asks it each time you use the expansion, and your answer is written here. Selected text becomes the question.",
                "Itatanong ito ng Khipu tuwing gagamitin mo ang expansion, at dito isusulat ang sagot mo. Ang napiling teksto ang magiging tanong.",
                "हर बार विस्तार उपयोग करने पर Khipu यह पूछता है, और आपका जवाब यहाँ लिखा जाता है। चुना हुआ टेक्स्ट सवाल बन जाता है।",
            ))
            .glide(&self.glide, 0)
            .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx)));
        let date = Button::new("date", say("Fecha", "Date", "Petsa", "तारीख़"))
            .subtle()
            .leading(Icon::new(glyph::CALENDAR))
            .tip(say(
                "La fecha o la hora del momento en que uses la expansión",
                "The date or time at the moment you use the expansion",
                "Ang petsa o oras sa sandaling gamitin mo ang expansion",
                "विस्तार उपयोग करते समय की तारीख़ या समय",
            ))
            .glide(&self.glide, 1)
            .on_click(cx.listener(|this, _, window, cx| this.date(window, cx)));
        if self.text.read(cx).text().trim().is_empty() { self.example.show(()) } else { self.example.hide() }
        let gone = !self.example.is_shown();
        let example = self.example.frame(window, cx).map(|(_, share)| {
            let example = Button::new("example", say("Ver un ejemplo", "See an example", "Tingnan ang halimbawa", "उदाहरण देखें"))
                .subtle()
                .disabled(gone)
                .glide(&self.glide, 2)
                .on_click(cx.listener(|this, _, window, cx| this.example(window, cx)));
            div().ml_auto().opacity(share).child(example)
        });
        let row = div().flex().flex_wrap().gap(TIGHT).child(question).child(date).children(example);
        div().child(self.glide.under(Look::controls(&Theme::of(cx).palette), row))
    }
}

impl Render for Writing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = self.room.clone();
        let name = words::in_lang(self.lang(cx), "Texto", "Text", "Teksto", "टेक्स्ट");
        let text = div()
            .id("text")
            .relative()
            .capture_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                this.held = event.button == MouseButton::Left;
                let open = this.bubbles[0].as_ref().is_some_and(|bubble| bubble.popup.is_open(cx));
                this.pressed = open.then(|| this.text.read(cx).open_pill().map(|pill| pill.range.start)).flatten();
                cx.notify();
            }))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.let_go(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.let_go(cx)))
            .child(canvas(move |bounds, _, _| room.set(bounds), |_, _, _, _| {}).absolute().inset_0())
            .child(TextField::new(&self.text, name).rows(LINES, usize::MAX).on_page(&self.page))
            .children(self.floating(window, cx));
        if let Some(popup) = self.bubbles[0].as_ref().map(|bubble| bubble.popup.clone()).filter(|popup| popup.is_open(cx)) {
            self.beside(&popup, window, cx);
        }
        let place = Place::below().at_least(BUBBLE + px(24.0));
        let bubbles: Vec<_> = self.bubbles.iter().flatten().filter_map(|bubble| {
            bubble.popup.card(place, window, cx, |_, _| match &bubble.about {
                About::Question(question) => question.clone().into_any_element(),
                About::Date(date) => date.clone().into_any_element(),
            })
        }).collect();
        div()
            .flex()
            .flex_col()
            .gap(GAP)
            .child(text)
            .child(self.buttons(window, cx))
            .children(self.lines(window, cx))
            .children(bubbles)
    }
}

impl Writing {
    fn let_go(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.held) {
            cx.notify();
        }
    }
}
