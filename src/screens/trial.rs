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

//! The box to try a trigger in, inside Khipu: Ajustes has it over the library, and the welcome over
//! the one example it teaches. It gives what is typed to the trial of the model, with what
//! `khipu_kit::Editor` says of each change, and puts back what the trial expands.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/typing_trial.rs`.
//!
//! **Not here:** what expands (`crate::app::trial`).

use gpui::{Context, Empty, Subscription, Window, prelude::*};

use crate::screens::Khipu;

pub struct Trial {
    /// Of `AppState::welcome_trial`, and otherwise of `AppState::typing_trial`.
    #[expect(dead_code, reason = "until the box is drawn")]
    welcome: bool,
    _watching: Subscription,
}

impl Trial {
    pub fn new(khipu: &Khipu, welcome: bool, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { welcome, _watching: khipu.watch(cx) }
    }
}

impl Render for Trial {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
