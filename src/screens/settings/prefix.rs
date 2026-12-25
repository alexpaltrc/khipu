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

//! What goes before every new trigger: one of those offered, or any other in a box beside them.
//!
//! It is kept as it is chosen or typed. Whether the expansions there are change with it is asked once,
//! when whoever is choosing has done so: at once with the pointer, and on leaving the row with the
//! keyboard, which walks over the ones between.
//!
//! **Not here:** what changes and the question itself (`AppState::offer_prefix_rename`,
//! [`super::question`]).

use gpui::{Context, Entity, FocusHandle, Subscription, Window, div, prelude::*, px};
use khipu_kit::metrics::{GAP, WIDE};
use khipu_kit::motion::{Presence, risen};
use khipu_kit::{CardRow, Editor, FieldEvent, Segmented, TextField};

use crate::app::words;
use crate::screens::Khipu;
use crate::settings::PREFIX_SUGGESTIONS;

const FIELD: gpui::Pixels = px(64.0);
const OTHER: usize = PREFIX_SUGGESTIONS.len();

pub struct Prefix {
    khipu: Khipu,
    row: FocusHandle,
    /// «Otro» was chosen: its box is there even with one of those offered in it.
    other: bool,
    field: Entity<Editor>,
    shown: Presence<()>,
    /// There is a new prefix, and the question about it is still to be asked.
    due: bool,
    /// The question was open.
    asking: bool,
    _watching: [Subscription; 3],
}

impl Prefix {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefix = khipu.model.read(cx).settings.prefix.clone();
        let offered = PREFIX_SUGGESTIONS.contains(&prefix.as_str());
        let field = cx.new(|cx| Editor::line(window, cx).with_text(&prefix));
        let row = cx.focus_handle();
        Self {
            _watching: [
                cx.observe(&khipu.model, |prefix, _, cx| prefix.follow(cx)),
                cx.subscribe(&field, |prefix, field, event, cx| match event {
                    FieldEvent::Changed => prefix.type_one(field.read(cx).text().trim().to_owned(), cx),
                    FieldEvent::Enter { .. } => {
                        prefix.ask(cx);
                    }
                    _ => {}
                }),
                cx.on_focus_out(&row, window, |_, _, window, cx| {
                    // Behind another window, whoever was choosing has not finished. This is said in the
                    // middle of a frame, when nobody would be told of a change.
                    if window.is_window_active() {
                        cx.defer_in(window, |prefix, _, cx| {
                            prefix.ask(cx);
                        });
                    }
                }),
            ],
            khipu: khipu.clone(),
            row,
            other: false,
            field,
            shown: if offered { Presence::default() } else { Presence::of(()) },
            due: false,
            asking: false,
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let model = self.khipu.model.read(cx);
        let asking = model.prefix_rename.is_some();
        if std::mem::replace(&mut self.asking, asking) && !asking {
            // Answered, perhaps with the prefix there was.
            let prefix = model.settings.prefix.clone();
            self.other = false;
            self.field.update(cx, |field, cx| field.set_text(&prefix, cx));
        }
    }

    /// Nothing at all is no prefix, and is let be until something is typed or the box is left.
    fn type_one(&mut self, prefix: String, cx: &mut Context<Self>) {
        if !prefix.is_empty() {
            self.due = true;
            self.other = true;
            self.khipu.change(cx, |model| model.set_prefix(prefix));
        }
    }

    fn choose(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let keyed = window.last_input_was_keyboard();
        self.other = place == OTHER;
        if let Some(prefix) = PREFIX_SUGGESTIONS.get(place) {
            self.due = true;
            self.khipu.change(cx, |model| model.set_prefix((*prefix).to_owned()));
            if !keyed {
                self.ask(cx);
            }
        } else {
            let prefix = self.khipu.model.read(cx).settings.prefix.clone();
            self.field.update(cx, |field, cx| {
                field.set_text(&prefix, cx);
                if !keyed {
                    field.focus(window, cx);
                    field.select_all(window, cx);
                }
            });
        }
        cx.notify();
    }

    /// Asks what is still to be asked. Whether there was anything.
    pub fn ask(&mut self, cx: &mut Context<Self>) -> bool {
        let due = std::mem::take(&mut self.due);
        if due {
            self.khipu.change(cx, |model| model.offer_prefix_rename());
        } else if self.field.read(cx).text().trim().is_empty() {
            let prefix = self.khipu.model.read(cx).settings.prefix.clone();
            self.field.update(cx, |field, cx| field.set_text(&prefix, cx));
        }
        due
    }
}

impl Render for Prefix {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.khipu.model.read(cx);
        let (t, prefix) = (model.t(), model.settings.prefix.as_str());
        let offered = PREFIX_SUGGESTIONS.iter().position(|offered| *offered == prefix);
        let chosen = offered.filter(|_| !self.other).unwrap_or(OTHER);
        let other = words::text(model, "Otro", "Other", "Iba", "अन्य");
        let about = words::text(
            model,
            "Lo que escribes antes de la palabra, como «:» en «:hola».",
            "What you type before the word, like “:” in “:hello”.",
            "Ang tine-type mo bago ang salita, gaya ng “:” sa “:kumusta”.",
            "शब्द से पहले जो आप टाइप करते हैं, जैसे “:नमस्ते” में “:”।",
        );
        if chosen == OTHER { self.shown.show(()) } else { self.shown.hide() }
        let options = PREFIX_SUGGESTIONS.into_iter().chain([other]);
        let choices = Segmented::new("prefix", t.prefix_section, options, Some(chosen))
            .codes(OTHER)
            .on_change(cx.listener(|prefix, place: &usize, window, cx| prefix.choose(*place, window, cx)));
        let field = self.shown.frame(window, cx).map(|(_, share)| {
            let field = TextField::new(&self.field, other).placeholder(t.prefix_field_hint).code();
            risen(div().flex_none().w(FIELD).child(field), share)
        });
        let row = div().track_focus(&self.row).flex().flex_wrap().gap_x(WIDE).gap_y(GAP).child(choices).children(field);
        CardRow::new(t.prefix_section).about(about).below(row)
    }
}
