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

//! What is drawn: one file or folder for each surface, made with `khipu-kit`.
//!
//! - **The model.** Every screen is given a [`Khipu`]. It reads `khipu.model`, observes it (with
//!   [`Khipu::watch`]) and changes it with [`Khipu::change`]. The list is asked for with
//!   [`Khipu::list`], while drawing too. It never touches the disk, the engine or `crate::shell`:
//!   what only the shell can do, the model asks it for (`AppState::take_asks`).
//! - **What outlives the window.** X closes the window, and the views go with it. What must be there
//!   when it opens again is in the model if a rule needs it (the screen, the draft, the search, the
//!   folder, what is ticked, the messages), and otherwise in the screen's own `Memory` (scroll, a
//!   menu that was open), one entity of [`Memory`] that the screen defines and nobody else reads.
//! - **Keys.** Each is an action of [`keys`], the only place where one is spelled and where it counts.
//!   A page answers them on its root, with `on_action`, and nowhere else has to: from anywhere else in
//!   the window they are brought to it. None is while a dialog of the model covers it, and a
//!   page that opens one of its own answers none while its `khipu_kit::Modal` is open.
//! - **Over the page.** [`main_window`] draws, from the bottom up: the page, the island, and one slot
//!   for each dialog. A dialog is a view that watches the model and draws nothing while the model does
//!   not want it: it keeps a `khipu_kit::Modal`, which it opens and closes from what it observes. One
//!   the model knows of is in `AppState::covered`.
//! - **Focus.** A page is `Focusable`: its handle is that of its root, which it tracks. When it is made
//!   it may focus something in it, and need not. `Modal` gives the keyboard back to whatever opened it;
//!   if that is gone, the frame of the window takes it.
//! - **Shared.** [`trial`] is of Ajustes and the welcome; the picture of the tray in [`tips`], of the welcome too. A text
//!   with its questions as pills is `khipu_kit::Label::pills`, with `crate::app::markers::pill_spans`.
//!
//! **Not here:** opening and closing windows (`crate::shell`), and any rule that can be said without
//! drawing (`crate::app`).

pub mod editor;
pub mod folder;
pub mod island;
#[cfg(test)]
mod journey;
pub mod keys;
pub mod launcher;
pub mod library;
pub mod main_window;
pub mod news;
pub mod questions;
pub mod settings;
#[cfg(test)]
pub mod shots;
pub mod tips;
pub mod tokens;
pub mod transfer;
pub mod trial;
pub mod welcome;

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Context, Div, Entity, Pixels, RenderImage, Subscription, div, prelude::*, px};
use khipu_kit::metrics::{GAP, TIGHT, grown};
use khipu_kit::{Icon, Ink, Label, Theme, glyph};

use crate::app::{AppState, ListCache};

/// The model and what the screens remember. A handle: clones are the same Khipu.
#[derive(Clone)]
pub struct Khipu {
    pub model: Entity<AppState>,
    pub memory: Rc<Memory>,
}

/// What each screen remembers while its window is closed.
pub struct Memory {
    pub library: Entity<library::Memory>,
    pub editor: Entity<editor::Memory>,
    pub folder: Entity<folder::Memory>,
    pub tips: Entity<tips::Memory>,
    pub welcome: Entity<welcome::Memory>,
}

impl Khipu {
    pub fn new(state: AppState, cx: &mut App) -> Self {
        Self {
            model: cx.new(|_| state),
            memory: Rc::new(Memory {
                library: cx.new(|_| Default::default()),
                editor: cx.new(|_| Default::default()),
                folder: cx.new(|_| Default::default()),
                tips: cx.new(|_| Default::default()),
                welcome: cx.new(|_| Default::default()),
            }),
        }
    }

    /// Changes the model, and tells everyone who is looking.
    pub fn change<R>(&self, cx: &mut App, change: impl FnOnce(&mut AppState) -> R) -> R {
        self.model.update(cx, |model, cx| {
            cx.notify();
            change(model)
        })
    }

    /// The expansions as they are drawn. Nobody is told: what is asked for is only kept.
    pub fn list(&self, cx: &mut App) -> Rc<ListCache> {
        self.model.update(cx, |model, _| model.list())
    }

    /// Draws `V` again after every change to the model.
    pub fn watch<V: 'static>(&self, cx: &mut Context<V>) -> Subscription {
        cx.observe(&self.model, |_, _, cx| cx.notify())
    }
}

/// What a date writes today, on a pill led by a clock. The words are the only thing in the line, which
/// so has their baseline.
fn live(words: Label, ink: Ink, matches: Vec<std::ops::Range<usize>>, cx: &App) -> Div {
    // Keep the clock in its usual colour. The matched part needs the accent to itself.
    let text = if ink == Ink::Accent && !matches.is_empty() { Ink::Text } else { ink };
    const CLOCK: Pixels = px(12.0);
    let p = Theme::of(cx).palette;
    // As tall as the pills in a text, which are inside of its line.
    let pill = div().absolute().left_0().right_0().top(px(1.0)).bottom(px(1.0)).rounded_full().bg(p.pill());
    let clock = div().absolute().left(GAP).top_0().bottom_0().flex().items_center().child(Icon::new(glyph::CLOCK).size(CLOCK).ink(ink));
    div()
        .relative()
        .flex_initial()
        .min_w_0()
        .flex()
        .pl(GAP + grown(CLOCK, cx) + TIGHT)
        .pr(GAP)
        .child(pill.when(p.contrast, |el| el.border_1().border_color(p.accent)))
        .child(clock)
        .child(words.ink(text).marked(matches))
}

/// One of Khipu's own icons (`crate::icons`), for `gpui::img`: drawn at the size in pixels it will
/// have on this screen, it is as sharp as the letters round it.
pub fn picture(mut drawn: crate::icons::Image) -> Arc<RenderImage> {
    // The renderer keeps blue first.
    drawn.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    let buffer = image::RgbaImage::from_raw(drawn.width, drawn.height, drawn.rgba).unwrap_or_default();
    Arc::new(RenderImage::new([image::Frame::new(buffer)]))
}
