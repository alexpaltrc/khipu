//! Dev's scratch field for trying saved triggers. Only committed input in this field reaches
//! the matcher. Scratch text belongs to the open Settings dialog and is never saved.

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

impl Trial {
    pub fn invalidate(&mut self) {
        self.index = None;
        self.run.reset();
    }

    pub fn show(&mut self, ui: &mut egui::Ui, file: &MatchFile, paused: bool, hint: &str) {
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
        let id = ui.make_persistent_id("typing-trial");
        let mut output = egui::ScrollArea::vertical()
            .max_height(110.0)
            .show(ui, |ui| {
                super::controls::multiline_field(&mut self.text)
                    .id(id)
                    .hint_text(hint)
                    .desired_rows(1)
                    .desired_width(ui.available_width())
                    .show(ui)
            })
            .inner;
        let response = &output.response.response;
        super::controls::say_as(response, hint);
        let caret = output
            .cursor_range
            .filter(|r| r.is_empty())
            .map(|r| r.primary.index.0);
        let previous = std::mem::replace(&mut self.caret, caret);
        let focused = response.has_focus() && ui.input(|i| i.focused);
        let (Some(typed), Some(caret)) = (input.filter(|_| focused && !paused), caret) else {
            self.run.reset();
            return;
        };
        if previous != caret.checked_sub(typed.chars().count()) || response.gained_focus() {
            self.run.reset();
        }
        if typed.is_empty() || !response.changed() {
            return;
        }
        let end = self
            .text
            .char_indices()
            .nth(caret)
            .map_or(self.text.len(), |(at, _)| at);
        let Some(before) = self.text[..end].strip_suffix(&typed) else {
            self.run.reset();
            return;
        };
        let mut at = before.len();
        let index = self.index.get_or_insert_with(|| {
            Triggers::new(
                file.entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| match e {
                        MatchEntry::Simple(m) if !file.is_off(&m.trigger) => {
                            Some((i, m.trigger.as_str()))
                        }
                        _ => None,
                    }),
            )
        });
        let mut changed = false;
        for c in typed.chars() {
            at += c.len_utf8();
            let Some(hit) = self.run.push(c, index) else {
                continue;
            };
            let Some(MatchEntry::Simple(m)) = file.entries.get(hit.rule) else {
                continue;
            };
            let Some(value) = m.literal_text() else {
                continue;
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml::model::SimpleMatch;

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
