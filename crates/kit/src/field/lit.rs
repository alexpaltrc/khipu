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

//! What Narrator is told of a list whose keyboard is in the field over it.
//!
//! Assistive tools follow a line only from inside of what has the keyboard, and here the list is
//! beside it. So the field holds a line that nobody sees, which says what the one that is lit says.

use gpui::{App, IntoElement, RenderOnce, Role, SharedString, Window, div, prelude::*};

/// The line that is lit: its name, and which it is of how many.
#[derive(Clone, PartialEq, IntoElement)]
pub struct Lit {
    name: SharedString,
    place: usize,
    count: usize,
}

impl Lit {
    /// `place` is counted from 0.
    pub fn new(name: impl Into<SharedString>, place: usize, count: usize) -> Self {
        Self { name: name.into(), place, count }
    }
}

impl RenderOnce for Lit {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            // Another line is another thing, or it would not be said again.
            .id((self.name.clone(), self.place))
            .role(Role::ListBoxOption)
            .aria_label(self.name)
            .aria_position_in_set(self.place + 1)
            .aria_size_of_set(self.count)
            .aria_selected(true)
            .aria_active_descendant()
    }
}
