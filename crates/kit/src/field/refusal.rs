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
//! A text too long for a field: how much fits, and saying that it did not.
//!
//! It is turned away whole, never cut: half a text would look like all of it. The field itself says so,
//! in a bubble under it, as there is a field in every window and not all of them have where to put a
//! message. What is typed is never turned away.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Bounds, Context, Global, IntoElement, Pixels, Role, SharedString, Task, Window, accesskit, canvas, div, prelude::*};

use super::Editor;
use crate::ground::plain;
use crate::label::Label;
use crate::motion::Presence;
use crate::tip::bubble;

/// The longest text taken from outside, in bytes: some five hundred pages. It is the one limit there is,
/// and whatever else needs one is measured by it.
pub const LONGEST_TEXT: usize = 1 << 20;

/// Long enough to read it twice.
const SAID: Duration = Duration::from_secs(7);

/// What a field says of a text too long for it. English unless the app says.
#[derive(Clone)]
pub struct TooLong(pub SharedString);

impl Global for TooLong {}

impl Default for TooLong {
    fn default() -> Self {
        Self("That text is too long and was not added.".into())
    }
}

#[derive(Default)]
pub(super) struct Refusal {
    presence: Presence<()>,
    /// Until it goes by itself.
    staying: Option<Task<()>>,
    /// Where the field was drawn last.
    at: Rc<Cell<Bounds<Pixels>>>,
}

impl Refusal {
    pub fn say(&mut self, cx: &mut Context<Editor>) {
        self.presence.show(());
        self.staying = Some(cx.spawn(async move |field, cx| {
            cx.background_executor().timer(SAID).await;
            let _ = field.update(cx, |field, cx| {
                field.refusal.over();
                cx.notify();
            });
        }));
    }

    /// The text changed, or the keyboard went elsewhere.
    pub fn over(&mut self) {
        self.staying = None;
        self.presence.hide();
    }

    #[cfg(test)]
    pub fn is_said(&self) -> bool {
        self.presence.is_shown()
    }

    /// What to lay inside the box, which must be `relative()`.
    pub fn layer(&mut self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let phase = self.presence.frame(window, cx).map(|(_, phase)| phase);
        let at = self.at.clone();
        let measure = canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0();
        let said = phase.map(|phase| {
            plain(|| {
                let words = cx.try_global::<TooLong>().cloned().unwrap_or_default().0;
                let said = div()
                    .id("too-long")
                    .role(Role::Alert)
                    .aria_label(words.clone())
                    .a11y_synthetic_children(|b| b.parent_node().set_live(accesskit::Live::Polite))
                    .child(Label::caption(words).silent().wrap());
                bubble(self.at.get(), phase, said, cx)
            })
        });
        div().absolute().inset_0().child(measure).children(said)
    }
}
