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
//! What is shown is `AppState::list`, cut by `AppState::folder` and `AppState::favorites_only`. It
//! names the context `Library`, where the bare keys of [`super::keys`] count.
//!
//! **Not here:** the options of one folder ([`super::folder`]), and the messages at the foot
//! ([`super::island`]).

use gpui::{Context, Empty, Subscription, Window, prelude::*};

use crate::screens::Khipu;

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {}

pub struct Library {
    _watching: [Subscription; 2],
}

impl Library {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { _watching: [khipu.watch(cx), cx.observe(&khipu.memory.library, |_, _, cx| cx.notify())] }
    }
}

impl Render for Library {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
