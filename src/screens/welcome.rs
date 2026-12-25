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

//! The first time: what Khipu does, shown typing by itself, and a box to try it in.
//!
//! **Not here:** what the demonstration types (`crate::app::welcome`), and what the box does with
//! what is typed in it (`crate::app::trial`).

use gpui::{Context, Empty, Subscription, Window, prelude::*};

use crate::screens::Khipu;

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {}

pub struct Welcome {
    _watching: [Subscription; 2],
}

impl Welcome {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { _watching: [khipu.watch(cx), cx.observe(&khipu.memory.welcome, |_, _, cx| cx.notify())] }
    }
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
