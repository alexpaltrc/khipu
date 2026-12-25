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

//! What can be done to a folder: its name, the prefix of its triggers, exporting it and deleting it.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/folder_view.rs`.
//!
//! **Not here:** what is in it ([`super::library`]), and what a new prefix does to a trigger
//! (`crate::folders`).

use gpui::{App, Context, FocusHandle, Focusable, Subscription, Window, div, prelude::*};

use crate::screens::Khipu;

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {}

pub struct Folder {
    root: FocusHandle,
    _watching: [Subscription; 2],
}

impl Folder {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            root: cx.focus_handle(),
            _watching: [khipu.watch(cx), cx.observe(&khipu.memory.folder, |_, _, cx| cx.notify())],
        }
    }
}

impl Focusable for Folder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Folder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.root).size_full()
    }
}
