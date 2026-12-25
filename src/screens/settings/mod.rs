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

//! Ajustes, a dialog over whatever is behind it: open while `AppState::settings_open`. What is said
//! while it is open is said inside it (`AppState::note(true)`), and the question about a new prefix
//! (`AppState::prefix_rename`) is asked over it.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/settings_view.rs`.
//!
//! **Not here:** the review of a transfer or of the library ([`super::transfer`]).

use gpui::{Context, Entity, Subscription, Window, div, prelude::*};

use crate::screens::{Khipu, trial::Trial};

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {}

pub struct Settings {
    trial: Entity<Trial>,
    _watching: [Subscription; 2],
}

impl Settings {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            trial: cx.new(|cx| Trial::new(khipu, false, window, cx)),
            _watching: [khipu.watch(cx), cx.observe(&khipu.memory.settings, |_, _, cx| cx.notify())],
        }
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.trial.clone())
    }
}
