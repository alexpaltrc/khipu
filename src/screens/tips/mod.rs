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

//! Consejos: how each thing is done, with the shortcuts as [`super::keys`] has them. The arrows
//! pressed here can lead to the hidden theme.
//!
//! The picture of the tray is drawn here, and the welcome draws it too.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/tips_view.rs`.
//!
//! **Not here:** which arrows (`crate::app::secret`).

use gpui::{App, Context, FocusHandle, Focusable, Subscription, Window, div, prelude::*};

use crate::app::View;
use crate::screens::{Khipu, keys};

/// What is kept while the window is closed.
#[derive(Default)]
pub struct Memory {}

pub struct Tips {
    khipu: Khipu,
    root: FocusHandle,
    _watching: [Subscription; 2],
}

impl Tips {
    pub fn new(khipu: &Khipu, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            khipu: khipu.clone(),
            root: cx.focus_handle(),
            _watching: [khipu.watch(cx), cx.observe(&khipu.memory.tips, |_, _, cx| cx.notify())],
        }
    }
}

impl Focusable for Tips {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.root.clone()
    }
}

impl Render for Tips {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let khipu = self.khipu.clone();
        div().track_focus(&self.root).size_full().on_action(move |_: &keys::Back, _, cx| khipu.change(cx, |model| model.view = View::List))
    }
}
