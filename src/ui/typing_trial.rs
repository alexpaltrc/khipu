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

//! Local trials for Settings and first run. Only committed input reaches the matcher.
//! The greeting is never published to other applications or written to the library.

use crate::yaml::model::{MatchEntry, MatchFile};
use egui::text::{CCursor, CCursorRange};
use khipu_typing::{Run, Triggers};

#[derive(Default)]
pub struct Trial {
    text: String,
    caret: Option<usize>,
    run: Run,
    index: Option<Triggers>,
}

enum Source<'a> {
    Library(&'a MatchFile),
    Welcome(crate::i18n::Lang),
}

impl Trial {
    pub fn invalidate(&mut self) {
        self.index = None;
        self.run.reset();
    }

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

    pub fn text(&self) -> &str {
        &self.text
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
                    } if modifiers.command
                        || matches!(
                            key,
                            egui::Key::ArrowLeft
                                | egui::Key::ArrowRight
                                | egui::Key::ArrowUp
                                | egui::Key::ArrowDown
                                | egui::Key::Home
                                | egui::Key::End
                                | egui::Key::Backspace
                                | egui::Key::Delete
                                | egui::Key::Tab
                                | egui::Key::Enter
                        ) =>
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
        let previous = std::mem::replace(&mut self.caret, caret);
        let focused = response.has_focus() && ui.input(|i| i.focused);
        let (Some(typed), Some(caret)) = (input.filter(|_| focused && !paused), caret) else {
            self.run.reset();
            return (response, false);
        };
        if previous != caret.checked_sub(typed.chars().count()) || response.gained_focus() {
            self.run.reset();
        }
        if typed.is_empty() || !response.changed() {
            return (response, false);
        }
        let end = self
            .text
            .char_indices()
            .nth(caret)
            .map_or(self.text.len(), |(at, _)| at);
        let Some(before) = self.text[..end].strip_suffix(&typed) else {
            self.run.reset();
            return (response, false);
        };
        let mut at = before.len();
        let index = self.index.get_or_insert_with(|| match source {
            Source::Welcome(_) => Triggers::new([(0, super::onboarding_view::PROBE_TRIGGER)]),
            Source::Library(file) => Triggers::new(file.entries.iter().enumerate().filter_map(
                |(i, e)| match e {
                    MatchEntry::Simple(m)
                        if !file.is_off(&m.trigger) && m.literal_text().is_some() =>
                    {
                        Some((i, m.trigger.as_str()))
                    }
                    _ => None,
                },
            )),
        });
        let mut changed = false;
        for c in typed.chars() {
            at += c.len_utf8();
            let Some(hit) = self.run.push(c, index) else {
                continue;
            };
            let value = match source {
                Source::Welcome(lang) => super::onboarding_view::probe_reply(lang).to_owned(),
                Source::Library(file) => {
                    let Some(MatchEntry::Simple(m)) = file.entries.get(hit.rule) else {
                        continue;
                    };
                    let Some(text) = m.literal_text() else {
                        continue;
                    };
                    text
                }
            };
            let value = crate::native_insert::expansion_lines(&value);
            if value.is_empty() {
                continue;
            }
            let stop = at - hit.separator_bytes;
            let Some(prefix) = self.text[..stop].strip_suffix(&hit.original) else {
                continue;
            };
            let start = prefix.len();
            self.text.replace_range(start..stop, &value);
            at = start + value.len() + hit.separator_bytes;
            changed = true;
        }
        if changed {
            let caret = self.text[..at].chars().count();
            self.caret = Some(caret);
            output
                .state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            output.state.store(ui.ctx(), id);
            ui.ctx().request_repaint();
        }
        (response, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::SimpleMatch;

    #[test]
    fn welcome_expands_only_committed_input_in_each_language() {
        use crate::ui::onboarding_view::{PROBE_TRIGGER, probe_reply};
        for lang in crate::i18n::Lang::ALL {
            let ctx = egui::Context::default();
            crate::fonts::install(&ctx, true);
            let mut trial = Trial::default();
            let mut frame = |events, paused| {
                let mut changed = false;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let id = ui.make_persistent_id("welcome-trial");
                        ui.memory_mut(|m| m.request_focus(id));
                        changed |= trial.welcome(ui, lang, paused).1;
                    },
                );
                out.textures_delta.clear();
                changed
            };
            frame(vec![], false);
            assert!(!frame(
                vec![egui::Event::Paste(PROBE_TRIGGER.into())],
                false
            ));
            assert!(!frame(vec![egui::Event::Text(PROBE_TRIGGER.into())], true));
            assert!(!frame(vec![egui::Event::Text(";khi".into())], false));
            assert!(frame(vec![egui::Event::Text("pu".into())], false));
            assert_eq!(
                trial.text(),
                format!("{PROBE_TRIGGER}{PROBE_TRIGGER}{}", probe_reply(lang))
            );
        }
    }

    #[test]
    fn committed_text_expands_once_and_paste_and_pause_leave_it_alone() {
        let ctx = egui::Context::default();
        let mut trial = Trial::default();
        let replacement = format!(";x\n{}", "á🦜".repeat(1500));
        let file = MatchFile {
            entries: vec![MatchEntry::Simple(SimpleMatch {
                trigger: ";x".into(),
                replace: replacement.clone(),
                vars: vec![],
                label: None,
            })],
            ..Default::default()
        };
        let mut frame = |events, paused| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let id = ui.make_persistent_id("typing-trial");
                ui.memory_mut(|m| m.request_focus(id));
                trial.show(ui, &file, paused, "Try");
            });
            output.textures_delta.clear();
            trial.text.clone()
        };
        frame(vec![], false);
        assert_eq!(frame(vec![egui::Event::Paste(";x".into())], false), ";x");
        assert_eq!(frame(vec![egui::Event::Text(";x".into())], true), ";x;x");
        assert_eq!(frame(vec![egui::Event::Text(";".into())], false), ";x;x;");
        assert_eq!(
            frame(vec![egui::Event::Text("x!".into())], false),
            format!(";x;x{replacement}!")
        );
    }
}
