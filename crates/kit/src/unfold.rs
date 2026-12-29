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

//! What opens in the page and pushes what is under it: [`Unfold`], the way there, and [`Expander`],
//! a title that shows and hides what it is about.
//!
//! Open and still, what is inside is laid out like anything else, so it grows and wraps by itself.
//! Only on its way does it have a height of its own.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, CursorStyle, ElementId, FocusHandle, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, Window, canvas, div,
    prelude::*, px,
};

use crate::glide::Glide;
use crate::ground::on;
use crate::icon::Icon;
use crate::keys::{inner_ring, is_keyed};
use crate::label::{Face, Ink, Label};
use crate::metrics::{GAP, ROW_GAP, TIGHT, WIDE, grown};
use crate::motion::{LEAVE, SETTLE, Spring, span};
use crate::theme::Theme;
use crate::voice::{self, Words};

/// Takes a share of the height of what it holds, from 0 to 1, and shows that much of it.
#[derive(IntoElement)]
pub struct Unfold {
    id: ElementId,
    share: f32,
    slides: bool,
    children: Vec<AnyElement>,
}

impl Unfold {
    pub fn new(id: impl Into<ElementId>, share: f32) -> Self {
        Self { id: id.into(), share: share.max(0.0), slides: false, children: Vec::new() }
    }

    /// What it holds comes down with its edge, instead of being uncovered.
    pub fn sliding(mut self) -> Self {
        self.slides = true;
        self
    }
}

impl ParentElement for Unfold {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Unfold {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let height = window.use_keyed_state((self.id.clone(), "height"), cx, |_, _| Rc::new(Cell::new(px(0.0)))).read(cx).clone();
        let (at, say) = (height.get(), height);
        let content = div().relative().w_full().flex().flex_col().children(self.children);
        let measure = canvas(move |bounds, _, _| say.set(bounds.size.height), |_, _, _, _| {}).absolute().inset_0();
        let content = content.child(measure);
        // With its name, so that what is inside is its own.
        let whole = div().id((self.id, "unfold")).relative().flex_none().w_full();
        if self.share == 1.0 {
            return whole.child(content);
        }
        let content = content.absolute().left_0().map(|el| if self.slides { el.bottom_0() } else { el.top_0() });
        whole.overflow_hidden().h(window.pixel_snap(at * self.share)).child(content)
    }
}

const HEADER: Pixels = px(42.0);
/// Where the title starts, and what is under it with it.
const INDENT: Pixels = px(30.0);
const CHEVRON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M4.25 2l4 4-4 4" fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

type OnToggle = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// A title across the page that opens what it is about. Several, one after another, are a list with
/// a line between them.
#[derive(IntoElement)]
pub struct Expander {
    id: ElementId,
    title: SharedString,
    open: bool,
    glide: (Glide, usize),
    children: Vec<AnyElement>,
    on_toggle: Option<OnToggle>,
}

impl Expander {
    /// Number `key` of the list that shares this highlight, from 0.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, open: bool, glide: &Glide, key: usize) -> Self {
        Self { id: id.into(), title: title.into(), open, glide: (glide.clone(), key), children: Vec::new(), on_toggle: None }
    }

    /// Told whether it should be open.
    pub fn on_toggle(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl ParentElement for Expander {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct Fold {
    focus: FocusHandle,
    share: Spring,
}

impl RenderOnce for Expander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let open = self.open;
        let state = window.use_keyed_state((self.id.clone(), "fold"), cx, |_, cx| Fold { focus: cx.focus_handle(), share: Spring::phase(f32::from(open)) });
        let (focus, share) = state.update(cx, |fold, cx| {
            fold.share.to(f32::from(open), if open { SETTLE } else { LEAVE });
            (fold.focus.clone().tab_stop(true), fold.share.frame(window, cx))
        });
        let (glide, key) = self.glide;
        let line = (key > 0).then(|| div().absolute().top_0().left(grown(INDENT, cx)).right(GAP).h(px(1.0)).bg(p.hairline));
        let header = on(glide.lit(key, cx), || {
            div()
                .relative()
                .text_color(Theme::of(cx).palette.text)
                .h(Face::STRONG.around(HEADER, cx))
                .pl(GAP)
                .pr(GAP)
                .flex()
                .items_center()
                .gap(ROW_GAP)
                .child(glide.target(key))
                .child(Icon::svg(CHEVRON).size(px(12.0)).turned(share * 0.25).ink(Ink::Secondary))
                .child(Label::new(self.title.clone()).silent().face(Face::STRONG).truncate())
                .id(self.id.clone())
                .children(is_keyed(&focus, window).then(|| inner_ring(cx)))
                .key_context("Button")
                .role(Role::Button)
                .aria_label(self.title)
                .aria_expanded(open)
                .track_focus(&focus)
                .cursor(CursorStyle::PointingHand)
                .when_some(self.on_toggle, |el, toggle| el.on_click(move |_, window, cx| toggle(&!open, window, cx)))
        });
        let body = (share > 0.0).then(|| {
            // The title has air of its own under it; the line of the next topic has none over it.
            let body = div().pl(grown(INDENT, cx)).pb(WIDE).flex().flex_col().gap(TIGHT).opacity(span(share, 0.2, 0.9)).children(self.children);
            Unfold::new(self.id, share).child(voice::read(&Words::default(), body))
        });
        div().relative().flex().flex_col().children(line).child(header).children(body)
    }
}
