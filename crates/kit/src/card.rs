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

//! What groups things on a page: a [`Card`] of rows under its heading, the frames for a section, a
//! sample and a tag, and the [`Badge`] that says how many or in what state.
//!
//! A row says what it is on the left and has its control on the right, or under it when the control
//! needs the whole width.

use gpui::{AnyElement, App, Div, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, Window, div, prelude::*, px};

use crate::label::{Ink, Label};
use crate::metrics::{CARD_X, CARD_Y, GAP, RADIUS, RADIUS_LARGE, ROW_GAP, SECTION_PAD, WIDE, control_height};
use crate::theme::Theme;
use crate::voice;

/// The title of a group, which Narrator can jump to.
pub fn heading(text: impl Into<SharedString>) -> impl IntoElement {
    let text = text.into();
    div().id(text.clone()).role(Role::Heading).aria_label(text.clone()).flex().child(Label::strong(text).silent().truncate())
}

fn frame(cx: &App) -> Div {
    let p = Theme::of(cx).palette;
    div().flex().flex_col().rounded(RADIUS_LARGE).border_1().border_color(p.hairline)
}

/// A part of a page with a box of its own.
pub fn section(cx: &App) -> Div {
    let theme = Theme::of(cx);
    frame(cx).bg(theme.laid(theme.palette.card)).p(SECTION_PAD)
}

/// A sample, sunk into what it is in.
pub fn inset(cx: &App) -> Div {
    let theme = Theme::of(cx);
    let p = theme.palette;
    div().rounded(RADIUS).bg(theme.laid(p.sunken)).border_1().border_color(p.hairline).px(WIDE).py(ROW_GAP)
}

/// A few words in a box, such as the way to somewhere.
pub fn tag(cx: &App) -> Div {
    inset(cx).flex().items_center().px(GAP).py(px(3.0))
}

/// Rows with a line between each two.
#[derive(IntoElement, Default)]
pub struct Card {
    title: Option<SharedString>,
    rows: Vec<AnyElement>,
}

impl Card {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self { title: Some(title.into()), rows: Vec::new() }
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let p = theme.palette;
        let rows = self.rows.into_iter().enumerate().map(|(i, row)| div().when(i > 0, |el| el.border_t_1().border_color(p.hairline)).child(row));
        div().flex().flex_col().gap(GAP).children(self.title.map(heading)).child(frame(cx).bg(theme.laid(p.paper)).children(rows))
    }
}

#[derive(IntoElement)]
pub struct CardRow {
    title: SharedString,
    about: Option<SharedString>,
    about_ink: Ink,
    control: Option<AnyElement>,
    below: Option<AnyElement>,
}

impl CardRow {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self { title: title.into(), about: None, about_ink: Ink::Secondary, control: None, below: None }
    }

    /// Explained in a line or two under its title.
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// The same, for what has to be read before touching the control.
    pub fn warning(mut self, about: impl Into<SharedString>) -> Self {
        self.about_ink = Ink::Danger;
        self.about(about)
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// A control that takes the whole width, under the words.
    pub fn below(mut self, control: impl IntoElement) -> Self {
        self.below = Some(control.into_any_element());
        self
    }
}

impl RenderOnce for CardRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        // The control is called like the row and says what is said here of it.
        let named = self.control.is_some() || self.below.is_some();
        let label = |label: Label| if named { label.silent() } else { label };
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(label(Label::new(self.title)).wrap())
            .children(self.about.clone().map(|about| label(Label::caption(about)).ink(self.about_ink).wrap()));
        let line = div().flex().items_center().gap(WIDE).child(words).children(self.control.map(|control| div().flex_none().child(control)));
        let line = line.when(self.below.is_none(), |el| el.min_h(control_height(cx)));
        voice::about(self.about, div().px(CARD_X).py(CARD_Y).flex().flex_col().gap(ROW_GAP).child(line).children(self.below))
    }
}

const DOT: Pixels = px(8.0);

/// A dot.
#[derive(IntoElement)]
pub struct Badge {
    ink: Ink,
    hollow: bool,
}

impl Badge {
    /// Something is there, or is on.
    pub fn dot(ink: Ink) -> Self {
        Self { ink, hollow: false }
    }

    /// Only its ring: it is off.
    pub fn hollow(mut self) -> Self {
        self.hollow = true;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let dot = div().flex_none().size(DOT).rounded_full();
        let color = self.ink.color(cx);
        if self.hollow { dot.border_1().border_color(color) } else { dot.bg(color) }
    }
}
