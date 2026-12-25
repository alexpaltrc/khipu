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

//! The launcher: the search that opens over any program, and the questions or the notice that take
//! its place.
//!
//! It draws a [`Session`] and changes it. What is decided is emitted from it, as an [`Outcome`]; the
//! shell hears it, follows it, and closes the window when it is time. [`size`] is how large the
//! window is for what the session holds: it grows and shrinks downwards, so the search stays still.
//!
//! The keyboard has to be in the field from the first frame, focused here in `new`: what was typed
//! while the window opened arrives the moment it is active.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/search_view.rs`.
//!
//! **Not here:** what a search finds and what a choice leads to (`crate::app::launcher`), and where
//! the window stands and when it goes (`crate::shell`).

use gpui::{Context, Entity, EventEmitter, FocusHandle, Pixels, Size, Subscription, Window, div, prelude::*, px, size as area};
use khipu_kit::Theme;

use super::questions::Questions;
use crate::app::launcher::{Outcome, Session};

const WIDTH: Pixels = px(480.0);
const PAD: f32 = 8.0;
const FIELD: f32 = 37.0;
const UNDER_FIELD: f32 = 6.0;
const ROW: f32 = 36.0;
const MOST_ROWS: usize = 5;
const NOTICE: f32 = 120.0;

impl EventEmitter<Outcome> for Session {}

pub fn size(session: &Session) -> Size<Pixels> {
    let height = if session.notice.is_some() {
        NOTICE
    } else if let Some(form) = &session.form {
        (218.0 + 88.0 * form.spec.fields.len() as f32).clamp(306.0, 520.0)
    } else {
        // The empty line, and the one that offers to create, are as tall as a row.
        let rows = session.hits().len().clamp(1, MOST_ROWS);
        PAD * 2.0 + FIELD + UNDER_FIELD + ROW * rows as f32
    };
    area(WIDTH, px(height))
}

pub struct Launcher {
    session: Entity<Session>,
    focus: FocusHandle,
    questions: Option<Entity<Questions>>,
    _watching: Subscription,
}

impl Launcher {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let watching = cx.observe_in(&session, window, |launcher: &mut Self, _, window, cx| launcher.follow(window, cx));
        let mut launcher = Self { session, focus, questions: None, _watching: watching };
        launcher.follow(window, cx);
        launcher
    }

    /// The questions come in place of the search, whether it opened with them or was led to them.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.questions.is_none() && self.session.read(cx).form.is_some() {
            let session = self.session.clone();
            self.questions = Some(cx.new(|cx| Questions::new(session, window, cx)));
        }
        cx.notify();
    }
}

impl Render for Launcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Theme::of(cx).palette;
        div().key_context("Launcher").track_focus(&self.focus).size_full().bg(palette.window).text_color(palette.text).children(self.questions.clone())
    }
}
