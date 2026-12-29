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

//! Creating and editing an expansion: two numbered questions, what you type and what appears, with
//! what it will write beside them, and the star, the folder and the name at the foot.
//!
//! The draft is the model's (`View::Edit`), so closing the window never loses it, and whether leaving
//! has to ask is `AppState::draft_changed`. The fields are the kit's: each tells the draft what is
//! written in it, and none is written by the draft once the page is there.
//!
//! [`writing`] is the text with its pills, and opens the bubbles beside them: [`question`], and [`date`]
//! with its builder, [`blocks`]. [`preview`] is what it will write, and [`foot`] everything under the
//! line. They are views of the same draft and know nothing of each other.
//!
//! **Not here:** what may be saved and what is proposed (`crate::app::draft`).

mod blocks;
mod date;
mod foot;
mod preview;
mod question;
mod writing;

#[cfg(test)]
mod tests;

use gpui::{App, Context, Div, Entity, FocusHandle, Focusable, IntoElement, Pixels, Role, ScrollHandle, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{ROW_GAP, SECTION_GAP, STACK_GAP, TIGHT, WIDE, grown, page_margin};
use khipu_kit::motion::{MELT, Presence, Spring, span};
use khipu_kit::{Button, Dialog, Editor as Field, FieldEvent, Ink, Label, Modal, Notice, Scrolling, TextField, Theme, Tone, Unfold};

use crate::app::draft::{EditState, Problem, Tried, problem_text, problem_with, shadowing_pair};
use crate::app::{AppState, View, words};
use crate::i18n::{Lang, fill};
use crate::screens::{Khipu, keys};
use foot::Foot;
use preview::Preview;
use writing::Writing;

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {
    /// What was answered in the preview.
    tried: Tried,
    scroll: ScrollHandle,
}

/// The widest the form gets: beyond it, lines are too long to read.
const FORM: Pixels = px(880.0);
/// The narrowest it is with the preview beside it.
const FORM_LEAST: Pixels = px(520.0);
const PREVIEW: Pixels = px(300.0);
/// Between the parts of the form, and between it and the preview.
const PART: Pixels = px(28.0);
const DISC: Pixels = px(26.0);
const PREFIX: Pixels = px(72.0);
/// How much there is to see of a question whose turn has not come.
const FAINT: f32 = 0.45;

/// How wide the form is on a page this wide, and the preview if it goes beside it.
fn columns(page: Pixels, cx: &App) -> (Pixels, Option<Pixels>) {
    let [most, least, preview] = [FORM, FORM_LEAST, PREVIEW].map(|width| grown(width, cx));
    let beside = (page >= least + PART + preview).then_some(preview);
    (beside.map_or(page, |preview| page - PART - preview).min(most), beside)
}

/// The draft, while it is what is in front.
fn draft<'a>(khipu: &Khipu, cx: &'a App) -> Option<&'a EditState> {
    match &khipu.model.read(cx).view {
        View::Edit(draft) => Some(draft),
        _ => None,
    }
}

/// Changes the draft, and with it the folder that is still a guess.
fn edit<R>(khipu: &Khipu, cx: &mut App, change: impl FnOnce(&mut EditState) -> R) -> Option<R> {
    khipu.change(cx, |AppState { view, settings, .. }| {
        let View::Edit(draft) = view else { return None };
        let done = change(draft);
        draft.guess_folder(settings);
        Some(done)
    })
}

/// Takes the width of the card it is in, and has no say in how wide that is.
fn flow() -> Div {
    div().w_0().min_w_full()
}

pub struct Editor {
    khipu: Khipu,
    root: FocusHandle,
    prefix: Entity<Field>,
    word: Entity<Field>,
    writing: Entity<Writing>,
    preview: Entity<Preview>,
    foot: Entity<Foot>,
    /// What is wrong with the trigger, and whether it is only that there is none yet.
    problem: Presence<(bool, String)>,
    shadow: Presence<String>,
    /// All of the second question.
    second: FocusHandle,
    /// Somebody has worked in it, before the first or after.
    touched: bool,
    lit: Spring,
    leaving: Modal<()>,
    _watching: [Subscription; 3],
}

impl Editor {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // One that nobody has written in is one that has just been opened.
        if !khipu.model.read(cx).draft_changed() {
            khipu.memory.editor.update(cx, |memory, _| *memory = Memory::default());
        }
        let scroll = khipu.memory.editor.read(cx).scroll.clone();
        let draft = draft(khipu, cx).cloned().unwrap_or_else(|| EditState::new_for_create(""));
        let prefix = cx.new(|cx| Field::line(window, cx).with_text(&draft.prefix));
        let word = cx.new(|cx| Field::line(window, cx).with_text(&draft.word));
        let writing = cx.new(|cx| Writing::new(khipu, &draft, scroll, window, cx));
        if draft.editing_index.is_none() {
            // To the first thing that is missing. A word that was guessed is there to be typed over.
            if draft.word.is_empty() || !draft.replace.is_empty() {
                word.update(cx, |word, cx| {
                    word.focus(window, cx);
                    word.select_all(window, cx);
                });
            } else {
                writing.update(cx, |writing, cx| writing.focus(window, cx));
            }
        }
        let watching = [
            khipu.watch(cx),
            cx.subscribe(&prefix, |page, field, event, cx| {
                if *event == FieldEvent::Changed {
                    let text = field.read(cx).text().to_owned();
                    edit(&page.khipu, cx, |draft| draft.prefix = text);
                }
            }),
            cx.subscribe_in(&word, window, |page, field, event, window, cx| match event {
                FieldEvent::Changed => {
                    let text = field.read(cx).text().to_owned();
                    edit(&page.khipu, cx, |draft| draft.word = text);
                }
                // On to the next question.
                FieldEvent::Enter { .. } => page.writing.update(cx, |writing, cx| writing.focus(window, cx)),
                _ => {}
            }),
        ];
        let (problem, shadow) = trouble(khipu.model.read(cx), &draft);
        Self {
            khipu: khipu.clone(),
            root: cx.focus_handle(),
            prefix,
            word,
            writing,
            preview: cx.new(|cx| Preview::new(khipu, window, cx)),
            foot: cx.new(|cx| Foot::new(khipu, &draft, window, cx)),
            problem: problem.map(Presence::of).unwrap_or_default(),
            shadow: shadow.map(Presence::of).unwrap_or_default(),
            second: cx.focus_handle(),
            touched: false,
            lit: Spring::phase(f32::from(!draft.word.trim().is_empty())),
            leaving: Modal::default(),
            _watching: watching,
        }
    }

    fn save(&mut self, _: &keys::Save, _: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = draft(&self.khipu, cx).cloned() else { return };
        if !self.leaving.is_open() && problem_with(self.khipu.model.read(cx), &draft).is_none() {
            self.khipu.change(cx, |model| model.save_edit(&draft));
        }
    }

    fn back(&mut self, _: &keys::Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.leaving.is_open() {
        } else if self.khipu.model.read(cx).draft_changed() {
            self.leaving.open((), window, cx);
            cx.notify();
        } else {
            self.leave(cx);
        }
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.khipu.change(cx, |model| model.view = View::List);
    }

    /// What you type: the two boxes that make the trigger, and whatever there is to say of it.
    fn trigger(&mut self, draft: &EditState, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let model = self.khipu.model.read(cx);
        let (t, lang) = (model.t(), model.settings.lang);
        let (problem, shadow) = trouble(model, draft);
        let wrong = problem.as_ref().filter(|(empty, _)| !empty).map(|(_, said)| said.clone().into());
        let letters = wrong.is_some() && draft.prefix.trim().chars().any(char::is_alphanumeric);
        match problem {
            Some(problem) => self.problem.show(problem),
            None => self.problem.hide(),
        }
        match shadow {
            Some(shadow) => self.shadow.show(shadow),
            None => self.shadow.hide(),
        }
        let problem = self.problem.frame(window, cx).map(|((empty, said), phase)| {
            unfold("problem", phase, if *empty {
                Label::new(said.clone()).ink(Ink::Secondary).wrap().spoken("why").into_any_element()
            } else {
                Notice::new(Tone::Error).child(Label::new(said.clone()).wrap()).into_any_element()
            })
        });
        let shadow = self.shadow.frame(window, cx).map(|(said, phase)| {
            unfold("shadow", phase, Label::new(said.clone()).ink(Ink::Secondary).wrap().spoken("note"))
        });
        let prefix = TextField::new(&self.prefix, words::in_lang(lang, "Prefijo", "Prefix", "Prefix", "उपसर्ग"))
            .placeholder(t.prefix_field_hint)
            .error(wrong.clone().filter(|_| letters));
        let word = TextField::new(&self.word, words::in_lang(lang, "Activador", "Trigger", "Trigger", "ट्रिगर"))
            .placeholder(t.word_field_hint)
            .error(wrong.filter(|_| !letters));
        let boxes = div()
            .flex()
            .gap(px(8.0))
            .child(div().flex_none().w(grown(PREFIX, cx)).child(prefix))
            .child(div().flex_1().min_w(px(90.0)).child(word));
        div().flex().flex_col().child(boxes).children(problem).children(shadow)
    }

    fn discard(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> Option<Dialog> {
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let stay = |page: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            page.leaving.close(window, cx);
            cx.notify();
        };
        self.leaving.frame(window, cx).map(|(_, stage)| {
            Dialog::new("discard", say("¿Descartar los cambios?", "Discard your changes?", "Itapon ang mga pagbabago?", "बदलाव छोड़ दें?"), stage)
                .width(px(380.0))
                .child(
                    Label::new(say(
                        "Lo que escribiste en este formulario no se guardará.",
                        "What you wrote in this form will not be saved.",
                        "Hindi mase-save ang isinulat mo sa form na ito.",
                        "इस फ़ॉर्म में जो लिखा है वह सहेजा नहीं जाएगा।",
                    ))
                    .ink(Ink::Secondary)
                    .wrap(),
                )
                .action(
                    Button::new("discard", say("Descartar", "Discard", "Itapon", "छोड़ें"))
                        .danger()
                        .on_click(cx.listener(|page, _, _, cx| page.leave(cx))),
                )
                .action(
                    Button::new("stay", say("Seguir editando", "Keep editing", "Ituloy ang pag-edit", "संपादन जारी रखें"))
                        .accent()
                        .on_click(cx.listener(move |page, _, window, cx| stay(page, window, cx))),
                )
                .on_accept(cx.listener(move |page, _, window, cx| stay(page, window, cx)))
                .on_dismiss(cx.listener(move |page, _, window, cx| stay(page, window, cx)))
        })
    }
}

/// What to say of the trigger: the problem that keeps it from being saved, with whether it is only that
/// nothing is written yet, and the note that it will wait for a space.
fn trouble(model: &AppState, draft: &EditState) -> (Option<(bool, String)>, Option<String>) {
    let t = model.t();
    // A list with no options and a date with no pieces are put right in their bubbles.
    let problem = problem_with(model, draft)
        .filter(|problem| !matches!(problem, Problem::EmptyList(_) | Problem::EmptyDate))
        .map(|problem| (matches!(problem, Problem::Empty), problem_text(model, t, &problem)));
    let shadow = shadowing_pair(&model.match_file.entries, draft.editing_index, &draft.trigger())
        .map(|(short, long)| fill(t.trigger_shadow, &[("short", &short), ("long", &long)]));
    (problem, shadow)
}

/// Something said under the boxes, that makes its own room as it comes.
fn unfold(id: &'static str, phase: f32, said: impl IntoElement) -> Unfold {
    Unfold::new(id, phase).child(div().pt(ROW_GAP).opacity(span(phase, 0.3, 1.0)).child(said))
}

/// One question of the form: its number, what it asks, and what answers it.
fn step(number: &'static str, asks: &'static str, body: impl IntoElement, cx: &App) -> Div {
    let size = grown(DISC, cx);
    let disc = div()
        .flex_none()
        .size(size)
        .rounded_full()
        .bg(Theme::of(cx).palette.accent_fill)
        .flex()
        .items_center()
        .justify_center()
        .child(Label::strong(number).silent().ink(Ink::OnAccent));
    // Centred as the number is, so that both round alike on any screen.
    let asks = div().min_w_0().min_h(size).flex().items_center().child(Label::strong(asks).wrap().spoken(asks));
    div()
        .flex()
        .flex_col()
        .gap(ROW_GAP)
        .child(div().flex().items_start().gap(WIDE).child(disc).child(asks))
        .child(div().pl(size + WIDE).child(body))
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().track_focus(&self.root).size_full();
        let Some(draft) = draft(&self.khipu, cx).cloned() else { return root };
        let model = self.khipu.model.read(cx);
        let (t, lang) = (model.t(), model.settings.lang);
        let say = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi);
        let width = window.viewport_size().width;
        let margin = page_margin(width);
        let (form, beside) = columns(width - margin * 2.0, cx);
        let whole = beside.map_or(form, |preview| form + PART + preview);

        self.touched |= self.second.contains_focused(window, cx);
        self.lit.to(f32::from(self.touched || !draft.word.trim().is_empty()), MELT);
        let lit = self.lit.frame(window, cx).clamp(0.0, 1.0);

        let title = if draft.editing_index.is_some() { t.edit_title_existing } else { t.edit_title_new };
        let title = div()
            .id("title")
            .role(Role::Heading)
            .aria_label(title)
            .w_full()
            .flex()
            .justify_center()
            .text_center()
            .child(Label::title(title).silent().wrap());

        let first = say("¿Qué vas a escribir?", "What will you type?", "Ano ang ita-type mo?", "आप क्या लिखेंगे?");
        let second = say("¿Qué quieres que aparezca?", "What do you want to appear?", "Ano ang gusto mong lumabas?", "आप क्या दिखाना चाहते हैं?");
        let boxes = self.trigger(&draft, window, cx);
        let text = div()
            .flex()
            .flex_col()
            .gap(STACK_GAP)
            .child(self.writing.clone())
            .children(beside.is_none().then(|| self.preview.clone()));
        let second = step("2", second, text, cx)
            .track_focus(&self.second)
            .opacity(FAINT + (1.0 - FAINT) * lit)
            .on_any_mouse_down(cx.listener(|page, _, _, cx| {
                page.touched = true;
                cx.notify();
            }));
        self.preview.update(cx, |preview, _| preview.beside = beside.is_some());
        self.foot.update(cx, |foot, _| foot.width = whole);
        let scroll = self.khipu.memory.editor.read(cx).scroll.clone();
        // The bar and the rings of the keyboard go in the margin.
        let form = Scrolling::new("form", &scroll).melting(Theme::of(cx).page()).flex_1().mx(-WIDE).child(
            div().px(WIDE).pt(TIGHT).pb(px(8.0)).flex().flex_col().gap(PART).child(step("1", first, boxes, cx)).child(second),
        );
        let columns = div()
            .w(whole)
            .flex_1()
            .min_h_0()
            .flex()
            .gap(PART)
            .child(form)
            .children(beside.map(|preview| div().flex_none().w(preview).pt(TIGHT).child(self.preview.clone())));

        root.flex()
            .flex_col()
            .items_center()
            .px(margin)
            .py(margin - TIGHT)
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::back))
            .child(title.flex_none().pb(SECTION_GAP - TIGHT))
            .child(columns)
            .child(div().flex_none().w(whole).child(self.foot.clone()))
            .children(self.discard(lang, window, cx))
    }
}
