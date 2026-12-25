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

//! The library: the bar with the folder, the search and the look, and the expansions as rows or as
//! cards; ticking, dragging, their menus and the dialogs about a folder.
//!
//! What is shown is [`Khipu::list`], cut by `AppState::folder` and `AppState::favorites_only`. The
//! search is written with `AppState::search_for`, and a drag begins with `AppState::grab`. The row in
//! `AppState::saved` is taken once, gone to and lit.
//!
//! The dialogs about a folder are drawn here, whoever asks for them: moving (`AppState::moving`, also
//! from the island) and renaming (`AppState::renaming_folder`). While one is open, and so while its
//! `khipu_kit::Modal` is, no shortcut is answered.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/list_view.rs` and `list_view/`.
//!
//! **Not here:** the options of one folder ([`super::folder`]), and the messages at the foot
//! ([`super::island`]).

use gpui::{App, Context, FocusHandle, Focusable, Subscription, Window, div, prelude::*};

use crate::screens::{Khipu, keys};

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {}

pub struct Library {
    khipu: Khipu,
    root: FocusHandle,
    _watching: [Subscription; 2],
}

impl Library {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            khipu: khipu.clone(),
            root: cx.focus_handle(),
            _watching: [khipu.watch(cx), cx.observe(&khipu.memory.library, |_, _, cx| cx.notify())],
        }
    }
}

impl Focusable for Library {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Library {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let khipu = self.khipu.clone();
        div()
            .track_focus(&self.root)
            .size_full()
            .on_action(move |_: &keys::New, _, cx| khipu.change(cx, |model| model.start_creating(model.folder.clone())))
    }
}
