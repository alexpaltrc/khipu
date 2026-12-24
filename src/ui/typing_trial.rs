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

//! The box to try a trigger in, for Ajustes and the welcome. It tells what was typed from what was
//! pasted, dictated or moved over; what that expands is [`crate::app::trial`].

use crate::app::trial::{Edit, Source, Trial, restarts};
use crate::yaml::model::MatchFile;
use egui::text::{CCursor, CCursorRange};

impl Trial {
    pub fn show(&mut self, ui: &mut egui::Ui, file: &MatchFile, paused: bool, hint: &str) {
        self.field(ui, Source::Library(file), paused, hint);
    }

    pub fn welcome(
        &mut self,
        ui: &mut egui::Ui,
        lang: crate::i18n::Lang,
        paused: bool,
    ) -> (egui::Response, bool) {
        self.field(
            ui,
            Source::Welcome(lang),
            paused,
            lang.strings().onboarding_try_placeholder,
        )
    }

    fn field(
        &mut self,
        ui: &mut egui::Ui,
        source: Source<'_>,
        paused: bool,
        hint: &str,
    ) -> (egui::Response, bool) {
        let input = ui.input(|i| {
            let mut typed = String::new();
            for event in &i.events {
                match event {
                    egui::Event::Text(text) | egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                        typed.push_str(text)
                    }
                    egui::Event::Paste(_)
                    | egui::Event::Cut
                    | egui::Event::Ime(_)
                    | egui::Event::PointerButton { pressed: true, .. }
                    | egui::Event::WindowFocused(false) => return None,
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if restarts(&key.name().to_lowercase(), modifiers.command) =>
                    {
                        return None;
                    }
                    _ => {}
                }
            }
            Some(typed)
        });
        let welcome = matches!(source, Source::Welcome(_));
        let id = ui.make_persistent_id(if welcome {
            "welcome-trial"
        } else {
            "typing-trial"
        });
        let mut output = if welcome {
            super::controls::text_field(&mut self.text)
                .id(id)
                .desired_width(ui.available_width().min(320.0))
                .hint_text(hint)
                .show(ui)
        } else {
            egui::ScrollArea::vertical()
                .max_height(110.0)
                .show(ui, |ui| {
                    super::controls::multiline_field(&mut self.text)
                        .id(id)
                        .hint_text(hint)
                        .desired_rows(1)
                        .desired_width(ui.available_width())
                        .show(ui)
                })
                .inner
        };
        let response = output.response.response;
        super::controls::say_as(&response, hint);
        let caret = output
            .cursor_range
            .filter(|r| r.is_empty())
            .map(|r| r.primary.index.0);
        let focused = response.has_focus() && ui.input(|i| i.focused);
        let edit = Edit {
            typed: input.as_deref().filter(|_| focused && !paused),
            caret,
            entered: response.gained_focus(),
            changed: response.changed(),
        };
        let landed = self.read(edit, source);
        if let Some(caret) = landed {
            output
                .state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            output.state.store(ui.ctx(), id);
            ui.ctx().request_repaint();
        }
        (response, landed.is_some())
    }
}
