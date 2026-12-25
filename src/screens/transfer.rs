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

//! The two dialogs about what goes in and out: which folders travel (`AppState::pending_transfer`),
//! and what in the library cannot be used (`AppState::review_open`).
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/settings_view.rs`.
//!
//! **Not here:** reading, writing and merging (`crate::transfer`).

use gpui::{Context, Empty, Subscription, Window, prelude::*};

use crate::screens::Khipu;

pub struct Transfer {
    _watching: Subscription,
}

impl Transfer {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { _watching: khipu.watch(cx) }
    }
}

impl Render for Transfer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
