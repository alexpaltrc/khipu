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

//! Windows' own dialogs: choosing a file, which belongs to the main window, and the one message that
//! has to be said without any.
//!
//! **Not here:** what is read or written once there is a file (`AppState::picked`).

use gpui::Context;

use super::Shell;
use crate::app::{FileFor, words};
use crate::{install, support};

impl Shell {
    /// Asks for a file and gives it to the model. Khipu goes on while the dialog is open.
    pub(super) fn choose_file(&mut self, file: FileFor, cx: &mut Context<Self>) {
        let model = self.khipu.model.read(cx);
        let t = model.t();
        let dialog = rfd::AsyncFileDialog::new();
        let dialog = match &file {
            FileFor::Export { folder, .. } => dialog
                .set_title(t.export_button)
                .set_file_name(t.export_filename(folder.as_deref()))
                .add_filter(t.transfer_file_kind, &["yml", "yaml"]),
            FileFor::Import => dialog.set_title(t.import_button).add_filter(t.transfer_file_kind, &["yml", "yaml"]),
            FileFor::Logs => {
                let word = words::text(model, "registros", "logs", "mga log", "लॉग");
                dialog.set_file_name(support::suggested_filename(word)).add_filter("Text", &["txt"])
            }
        };
        let owned = self.main.handle().and_then(|main| main.update(cx, |_, window, _| dialog.clone().set_parent(window)).ok());
        let dialog = owned.unwrap_or(dialog);
        let khipu = self.khipu.clone();
        cx.spawn(async move |_, cx| {
            let chosen = if matches!(file, FileFor::Import) { dialog.pick_file().await } else { dialog.save_file().await };
            if let Some(chosen) = chosen {
                cx.update(|cx| khipu.change(cx, |model| model.picked(file, chosen.path())));
            }
        })
        .detach();
    }

    /// No window at all, as on a machine whose graphics driver is broken: said, not swallowed.
    pub(super) fn say_no_window(&self, cx: &mut Context<Self>) {
        let said = rfd::AsyncMessageDialog::new()
            .set_title(install::app_name())
            .set_description(self.khipu.model.read(cx).t().window_failed)
            .set_level(rfd::MessageLevel::Error)
            .show();
        cx.spawn(async move |_, _| drop(said.await)).detach();
    }
}
