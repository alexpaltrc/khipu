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

//! The questions of an expansion, in place of the search in the launcher's window: a field or a
//! choice for each, what the text will say, «Insertar» and «Cancelar».
//!
//! The answers are the session's (`Session::form`), and go with it. The fields, and the text with the
//! answers in it, are drawn here for the preview of the editor too.
//!
//! Its words, until it is written: `git show 2ed8ddd:src/ui/form_view.rs`.
//!
//! **Not here:** what a question is and where its answer goes (`crate::yaml::form`).

use gpui::{Context, Empty, Entity, Subscription, Window, prelude::*};

use crate::app::launcher::Session;

pub struct Questions {
    _watching: Subscription,
}

impl Questions {
    pub fn new(session: Entity<Session>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { _watching: cx.observe(&session, |_, _, cx| cx.notify()) }
    }
}

impl Render for Questions {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
