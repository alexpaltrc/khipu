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

//! A number that rolls to the next: up when there are more, down when there are fewer.
//!
//! Each number is one place further along a strip, up or down, and a spring goes after the last. So
//! ticking one row after another is a strip that keeps rolling, and a change of mind rolls back the
//! way it came. At rest there is one label and nothing else.

use std::collections::HashMap;

use gpui::{App, ElementId, IntoElement, RenderOnce, Window, div, prelude::*, px};

use crate::label::{Face, Label};
use crate::motion::{SETTLE, Spring, span};

/// Between a number and the next on the strip: no less, or they are written one over the other.
const APART: f32 = 12.0;

/// How many. In the ink of whatever holds it, and silent: what they are is for that to say.
#[derive(IntoElement)]
pub struct Count {
    id: ElementId,
    number: usize,
    face: Face,
}

impl Count {
    pub fn new(id: impl Into<ElementId>, number: usize) -> Self {
        Self { id: id.into(), number, face: Face::BODY }
    }

    pub fn face(mut self, face: Face) -> Self {
        self.face = face;
        self
    }
}

struct Strip {
    numbers: HashMap<i32, usize>,
    /// The place of the last one, and the way there.
    last: i32,
    way: Spring,
}

impl Strip {
    fn new(number: usize) -> Self {
        Self { numbers: HashMap::from([(0, number)]), last: 0, way: Spring::phase(0.0) }
    }

    /// What there is of the strip in this frame: each number and how far it is from its place.
    fn frame(&mut self, number: usize, window: &Window, cx: &App) -> Vec<(usize, f32)> {
        let now = self.numbers.get(&self.last).copied().unwrap_or(number);
        if now != number {
            self.last += if number > now { 1 } else { -1 };
            self.numbers.insert(self.last, number);
            self.way.to(self.last as f32, SETTLE);
        }
        let at = self.way.frame(window, cx);
        if self.way.at_rest() {
            *self = Self::new(number);
            return vec![(number, 0.0)];
        }
        self.numbers.retain(|place, _| (*place as f32 - at).abs() < 1.0 || *place == self.last);
        self.numbers.iter().map(|(place, number)| (*number, *place as f32 - at)).collect()
    }
}

impl RenderOnce for Count {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let strip = window.use_keyed_state(self.id, cx, |_, _| Strip::new(self.number));
        let seen = strip.update(cx, |strip, cx| strip.frame(self.number, window, cx));
        let label = |number: usize| Label::new(number.to_string()).face(self.face).silent();
        let at_rest = seen.len() == 1 && seen[0].1 == 0.0;
        // It has the room of the number it is going to, all the way.
        let room = div().child(label(self.number)).when(!at_rest, |el| el.invisible());
        let rolling = seen.into_iter().filter(|_| !at_rest).map(|(number, off)| {
            div().absolute().left_0().top(px(APART * off)).opacity(span(1.0 - off.abs(), 0.25, 1.0)).child(label(number))
        });
        div().relative().flex_none().child(room).children(rolling)
    }
}
