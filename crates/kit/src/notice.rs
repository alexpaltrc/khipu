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

//! What the app has to say, in the page: [`InfoBar`] across the top of it, for something that has just
//! happened, and [`Notice`], a block that belongs to what is beside it.
//!
//! The bar opens by pushing the page down and never covers it. How long it stays is the view's to
//! say; here it only tells when the pointer is on it, which is when nothing should take it away.

use std::panic::Location;

use gpui::{AnyElement, App, ElementId, Hsla, IntoElement, ParentElement, RenderOnce, Role, SharedString, Window, accesskit, div, prelude::*, px};

use crate::button::Button;
use crate::glyph;
use crate::icon::Icon;
use crate::label::{Ink, Label};
use crate::metrics::{GAP, SECTION_GAP, TIGHT, WIDE, control_height};
use crate::motion::span;
use crate::theme::{Palette, Theme};
use crate::unfold::Unfold;
use crate::voice::{self, Words};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tone {
    #[default]
    Info,
    Error,
}

impl Tone {
    fn ink(self) -> Ink {
        match self {
            Self::Info => Ink::Accent,
            Self::Error => Ink::Danger,
        }
    }

    fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Info => p.accent,
            Self::Error => p.danger,
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Info => glyph::INFO,
            Self::Error => glyph::ERROR,
        }
    }
}

type OnClose = Box<dyn Fn(&(), &mut Window, &mut App)>;
type OnHold = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// The view keeps a [`crate::motion::Presence`] with the tone and the words, and draws this with
/// its phase while there is one.
#[derive(IntoElement)]
pub struct InfoBar {
    id: ElementId,
    tone: Tone,
    text: SharedString,
    phase: f32,
    close: Option<(SharedString, OnClose)>,
    on_hold: Option<OnHold>,
}

impl InfoBar {
    pub fn new(id: impl Into<ElementId>, tone: Tone, text: impl Into<SharedString>, phase: f32) -> Self {
        Self { id: id.into(), tone, text: text.into(), phase, close: None, on_hold: None }
    }

    /// The × at the end, and what it is called.
    pub fn on_close(mut self, name: impl Into<SharedString>, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.close = Some((name.into(), Box::new(f)));
        self
    }

    /// The pointer has come onto it, or gone.
    pub fn on_hold(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hold = Some(Box::new(f));
        self
    }
}

impl RenderOnce for InfoBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let close = self.close.map(|(name, close)| Button::icon("close", glyph::CLOSE, name).on_click(move |_, window, cx| close(&(), window, cx)));
        // The icon and the buttons stay with the first line when there are more.
        let first = || div().flex_none().h(control_height(cx)).flex().items_center();
        let line = div()
            .flex()
            .items_start()
            .gap(WIDE)
            .pl(SECTION_GAP)
            .pr(GAP)
            .py(GAP)
            .child(first().child(Icon::new(self.tone.glyph()).ink(self.tone.ink())))
            .child(div().flex_1().min_w_0().py(px(6.0)).child(Label::new(self.text.clone()).silent().wrap()))
            .child(first().children(close));
        let bar = div()
            .id(self.id.clone())
            .role(if self.tone == Tone::Info { Role::Status } else { Role::Alert })
            .aria_label(self.text)
            .a11y_synthetic_children(|b| b.parent_node().set_live(accesskit::Live::Polite))
            .bg(p.tint(self.tone.color(&p)))
            .border_b_1()
            .border_color(p.hairline)
            .text_color(p.text)
            .when_some(self.on_hold, |el, hold| el.on_hover(move |over, window, cx| hold(over, window, cx)))
            .child(line.opacity(span(self.phase, 0.3, 1.0)));
        Unfold::new(self.id, self.phase).sliding().child(bar)
    }
}

/// A block with a bar in its colour, for what has to be read before going on.
#[derive(IntoElement)]
pub struct Notice {
    id: ElementId,
    tone: Tone,
    children: Vec<AnyElement>,
}

impl Notice {
    /// Named by where it is written.
    #[track_caller]
    pub fn new(tone: Tone) -> Self {
        Self { id: ElementId::CodeLocation(*Location::caller()), tone, children: Vec::new() }
    }
}

impl ParentElement for Notice {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let color = self.tone.color(&p);
        let said = Words::default();
        let words = voice::read(&said, div().flex().flex_col().gap(TIGHT).children(self.children));
        div()
            .id(self.id)
            .role(if self.tone == Tone::Error { Role::Alert } else { Role::Status })
            .a11y_synthetic_children(move |b| {
                if let Some(said) = said.whole() {
                    b.parent_node().set_label(said);
                }
            })
            .relative()
            .pl(px(17.0))
            .pr(px(14.0))
            .py(WIDE)
            .rounded_r(crate::metrics::RADIUS)
            .bg(p.tint(color))
            .child(div().absolute().left_0().top_0().bottom_0().w(px(3.0)).bg(color))
            .child(words)
    }
}
