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

//! The box to try a trigger in, inside Khipu: Ajustes has it over the library, and the welcome over
//! the one example it teaches. It gives what is typed to the trial of the model, with what
//! `khipu_kit::Editor` says of each change, and puts back what the trial expands, which one Ctrl+Z
//! undoes.
//!
//! **Not here:** what expands (`crate::app::trial`), and what the welcome says of it: the model keeps
//! the text of the box, and `AppState::onboarding_expanded`.

use gpui::{App, Context, Entity, FocusHandle, Focusable, InputPreference, KeystrokeEvent, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::grown;
use khipu_kit::{Editor, FieldEvent, TextField};

use crate::app::AppState;
use crate::app::trial::{self, Edit, Source, restarts};
use crate::app::words::text;
use crate::screens::Khipu;

/// How wide the box of the welcome gets.
const WIDEST: f32 = 320.0;
/// How many lines the one of Ajustes shows before it scrolls.
const LINES: usize = 5;

pub struct Trial {
    khipu: Khipu,
    /// Of `AppState::welcome_trial`, and otherwise of `AppState::typing_trial`.
    welcome: bool,
    editor: Entity<Editor>,
    _watching: [Subscription; 4],
}

impl Trial {
    pub fn new(khipu: &Khipu, welcome: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let held = held(khipu.model.read(cx), welcome).to_owned();
        let editor = cx.new(|cx| if welcome { Editor::line(window, cx) } else { Editor::area(window, cx) }.with_text(&held));
        let watching = [
            cx.observe(&khipu.model, Self::follow),
            cx.subscribe_in(&editor, window, Self::hear),
            cx.on_focus(&editor.focus_handle(cx), window, |_, window, cx| cx.defer_in(window, |trial, _, cx| trial.start_over(cx))),
            cx.observe_keystrokes(Self::pressed),
        ];
        Self { khipu: khipu.clone(), welcome, editor, _watching: watching }
    }

    /// Emptied by the model, as when Ajustes closes, the box is empty too.
    fn follow(&mut self, model: Entity<AppState>, cx: &mut Context<Self>) {
        let held = held(model.read(cx), self.welcome).to_owned();
        self.editor.update(cx, |editor, cx| {
            if editor.text() != held {
                editor.set_text(&held, cx);
            }
        });
        cx.notify();
    }

    fn hear(&mut self, editor: &Entity<Editor>, event: &FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        if *event != FieldEvent::Changed {
            return;
        }
        let typed = editor.read(cx).typed().map(str::to_owned);
        let Some((text, caret)) = self.read(typed.as_deref(), cx) else { return };
        editor.update(cx, |editor, cx| {
            let old = editor.text();
            let same = |(a, b): &(char, char)| a == b;
            let before: usize = old.chars().zip(text.chars()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
            let after: usize = old[before..].chars().rev().zip(text[before..].chars().rev()).take_while(same).map(|(c, _)| c.len_utf8()).sum();
            editor.replace(before..old.len() - after, &text[before..text.len() - after], window, cx);
            let caret = text.char_indices().nth(caret).map_or(text.len(), |(at, _)| at);
            editor.select(caret..caret, window, cx);
        });
    }

    fn pressed(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        // AltGr is a Ctrl that writes.
        let ctrl = event.keystroke.modifiers.control && event.input_preference != InputPreference::CharacterInput;
        if self.editor.focus_handle(cx).is_focused(window) && restarts(&event.keystroke.key, ctrl) {
            self.start_over(cx);
        }
    }

    /// Whatever was half typed is no longer on its way to a trigger.
    fn start_over(&mut self, cx: &mut Context<Self>) {
        self.read(None, cx);
    }

    /// Tells the model what the box holds and what was `typed` last. If that expanded anything, the
    /// text there is now and where in it the caret goes, in chars.
    fn read(&self, typed: Option<&str>, cx: &mut Context<Self>) -> Option<(String, usize)> {
        let editor = self.editor.read(cx);
        let (text, selected) = (editor.text().to_owned(), editor.selection());
        let caret = selected.is_empty().then(|| text[..selected.end].chars().count());
        self.khipu.model.update(cx, |model, cx| {
            let edit = Edit { typed: typed.filter(|_| !model.paused), caret, entered: false, changed: typed.is_some() };
            let (trial, source) = match self.welcome {
                true => (&mut model.welcome_trial, Source::Welcome(model.settings.lang)),
                false => (&mut model.typing_trial, Source::Library(&model.match_file)),
            };
            let another = trial.text != text;
            trial.text = text;
            let landed = trial.read(edit, source).map(|caret| (trial.text.clone(), caret));
            // The welcome has something to say of what is in its box; nobody else looks at the other.
            if self.welcome && another {
                model.onboarding_expanded |= landed.is_some();
                cx.notify();
            }
            landed
        })
    }
}

/// What a box holds.
fn held(model: &AppState, welcome: bool) -> &str {
    let trial: &trial::Trial = if welcome { &model.welcome_trial } else { &model.typing_trial };
    &trial.text
}

impl Focusable for Trial {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for Trial {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.khipu.model.read(cx);
        let ask = match self.welcome {
            true => state.settings.lang.strings().onboarding_try_placeholder,
            false => text(
                state,
                "Prueba un activador de texto o fecha",
                "Try a text or date trigger",
                "Subukan ang isang trigger ng teksto o petsa",
                "टेक्स्ट या तारीख़ का ट्रिगर आज़माएँ",
            ),
        };
        let field = TextField::new(&self.editor, ask).placeholder(ask);
        div()
            .w_full()
            .when(self.welcome, |el| el.max_w(grown(px(WIDEST), cx)))
            .capture_any_mouse_down(cx.listener(|trial, _, _, cx| trial.start_over(cx)))
            .child(if self.welcome { field } else { field.rows(1, LINES) })
    }
}

#[cfg(test)]
mod tests;
