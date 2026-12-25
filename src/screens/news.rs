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

//! «Novedades», the card over the list after an update: open while `AppState::news_in_front`.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/whats_new_view.rs`.
//!
//! **Not here:** what it says, and of which release (`crate::app::news`).

use gpui::{Context, Empty, Subscription, Window, prelude::*};

use crate::screens::Khipu;

pub struct News {
    _watching: Subscription,
}

impl News {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { _watching: khipu.watch(cx) }
    }
}

impl Render for News {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
