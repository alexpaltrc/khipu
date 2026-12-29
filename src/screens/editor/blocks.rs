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

//! A date format as blocks: the row of what it is made of, and the pieces to put in it. A press on a
//! piece adds it at the end; carried, it goes where the line shows between two others, and so do those
//! already in the row. The format in the draft is all there is: the blocks are read from it each time.
//!
//! [`super::date`] draws the two halves with the language of the month between them.
//!
//! **Not here:** which formats can be blocks, and which slot a point is nearest to
//! (`crate::yaml::date_blocks`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, CursorStyle, Div, DragMoveEvent, FocusHandle, Pixels, Point, Role, SharedString, Stateful, Window, canvas, div, point,
    prelude::*, px,
};
use khipu_kit::keys::{focus_ring, is_keyed};
use khipu_kit::metrics::{GAP, RADIUS_LARGE, ROW_GAP, TIGHT, WIDE, grown};
use khipu_kit::motion::Presence;
use khipu_kit::{Face, Icon, Ink, Label, Theme, glyph};

use super::{draft, edit};
use crate::i18n::Strings;
use crate::screens::Khipu;
use crate::yaml::date_blocks::{Block, Drawn, FIELDS, SEPARATORS, insert_index, reordered};

const CORNER: Pixels = px(6.0);
const BETWEEN: Pixels = px(6.0);
const CARET: Pixels = px(2.0);
/// How much is left of a block in the row while it is carried.
const LIFTED: f32 = 0.35;

/// What is being carried: a piece from below, or the block at a place of the row.
#[derive(Clone, Copy)]
struct Carried {
    block: Block,
    from: Option<usize>,
}

/// The chip under the pointer while it is carried.
struct Ghost {
    block: Block,
    label: SharedString,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Solid under its wash: it passes over the others.
        div()
            .rounded(CORNER)
            .bg(Theme::of(cx).palette.paper)
            .shadow(Theme::of(cx).palette.popup_shadow())
            .child(chip(self.block, self.label.clone(), cx).cursor(CursorStyle::ClosedHand))
    }
}

pub struct Blocks {
    khipu: Khipu,
    /// Where the row was last drawn, and each block of it.
    room: Rc<Cell<Bounds<Pixels>>>,
    placed: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Where what is carried would go, and where the line that says so is.
    slot: usize,
    /// The place in the row of the block that is being carried.
    lifted: Option<usize>,
    caret: Presence<Point<Pixels>>,
    /// The cross of each block, and each piece.
    crosses: Vec<FocusHandle>,
    pieces: Vec<FocusHandle>,
}

fn chip_height(cx: &App) -> Pixels {
    Face::BODY.around(px(28.0), cx)
}

fn chip(block: Block, label: SharedString, cx: &App) -> Div {
    let p = Theme::of(cx).palette;
    let field = !block.is_separator();
    let label = Label::new(label).silent();
    div()
        .flex_none()
        .h(chip_height(cx))
        .flex()
        .items_center()
        .px(ROW_GAP)
        .rounded(CORNER)
        .border_1()
        .border_color(if field { p.accent } else { p.line_strong })
        .bg(if field { p.pill() } else { p.control })
        .text_color(if field { p.text } else { p.on_control(p.text) })
        .child(if field { label } else { label.face(Face::CODE) })
}

impl Blocks {
    pub fn new(khipu: &Khipu, cx: &mut Context<Self>) -> Self {
        Self {
            khipu: khipu.clone(),
            room: Rc::default(),
            placed: Rc::default(),
            slot: 0,
            lifted: None,
            caret: Presence::default(),
            crosses: Vec::new(),
            pieces: (0..FIELDS.len() + SEPARATORS.len()).map(|_| cx.focus_handle().tab_stop(true)).collect(),
        }
    }

    fn blocks(&self, cx: &App) -> Vec<Block> {
        draft(&self.khipu, cx).and_then(|draft| draft.date.blocks()).unwrap_or_default()
    }

    fn build(&self, blocks: &[Block], cx: &mut Context<Self>) {
        edit(&self.khipu, cx, |draft| draft.date.build_from(blocks));
    }

    fn append(&self, block: Block, cx: &mut Context<Self>) {
        let mut blocks = self.blocks(cx);
        blocks.push(block);
        self.build(&blocks, cx);
    }

    /// The keyboard goes to the one that takes its place, to the last, or to the pieces.
    fn remove(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut blocks = self.blocks(cx);
        if at < blocks.len() {
            blocks.remove(at);
            self.build(&blocks, cx);
            let next = blocks.len().checked_sub(1).map_or(self.pieces.first(), |last| self.crosses.get(at.min(last)));
            if let Some(next) = next {
                window.focus(next, cx);
            }
        }
    }

    fn carry(&mut self, event: &DragMoveEvent<Carried>, cx: &mut Context<Self>) {
        self.lifted = event.drag(cx).from;
        let at = event.event.position;
        if !event.bounds.contains(&at) {
            self.caret.hide();
            return cx.notify();
        }
        let caret = {
            let (row, chips) = (self.room.get(), self.placed.borrow());
            let drawn = |chip: &Bounds<Pixels>| Drawn { top: chip.top().into(), bottom: chip.bottom().into(), middle: chip.center().x.into() };
            let drawn: Vec<_> = chips.iter().map(drawn).collect();
            self.slot = insert_index(&drawn, at.x.into(), at.y.into());
            let after = self.slot.checked_sub(1).and_then(|before| chips.get(before));
            let before = chips.get(self.slot);
            // Between two lines, on the one the pointer is on.
            let after = after.filter(|chip| before.is_none_or(|next| next.top() == chip.top() || at.y <= chip.bottom()));
            let place = match (after, before) {
                (Some(chip), _) => point(chip.right() + (BETWEEN - CARET) / 2.0, chip.top()),
                (None, Some(chip)) => point(chip.left() - (BETWEEN + CARET) / 2.0, chip.top()),
                (None, None) => row.origin + point(ROW_GAP, GAP),
            };
            place - row.origin
        };
        self.caret.show(caret);
        cx.notify();
    }

    fn put(&mut self, carried: &Carried, cx: &mut Context<Self>) {
        self.caret.hide();
        let mut blocks = self.blocks(cx);
        match carried.from {
            Some(from) => blocks = reordered(&blocks, from, self.slot).unwrap_or(blocks),
            None => blocks.insert(self.slot.min(blocks.len()), carried.block),
        }
        self.build(&blocks, cx);
        cx.notify();
    }

    fn carried(el: Stateful<Div>, carried: Carried, label: SharedString) -> Stateful<Div> {
        el.cursor(CursorStyle::OpenHand).on_drag(carried, move |carried, _, _, cx| {
            let (block, label) = (carried.block, label.clone());
            cx.new(|_| Ghost { block, label })
        })
    }

    /// What the format is made of so far.
    pub fn row(&mut self, t: &'static Strings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = Theme::of(cx).palette;
        let blocks = self.blocks(cx);
        while self.crosses.len() < blocks.len() {
            self.crosses.push(cx.focus_handle().tab_stop(true));
        }
        self.placed.borrow_mut().resize(blocks.len(), Bounds::default());
        if !cx.has_active_drag() {
            self.lifted = None;
            self.caret.hide();
        }
        let over = self.caret.is_shown();
        let caret = self.caret.frame(window, cx).map(|(at, share)| {
            div().absolute().left(at.x).top(at.y).w(CARET).h(chip_height(cx)).rounded_full().bg(p.accent).opacity(share)
        });
        let chips: Vec<_> = blocks.iter().enumerate().map(|(i, &block)| self.placed_chip(i, block, t, window, cx)).collect();
        let room = self.room.clone();
        let measure = canvas(move |bounds, _, _| room.set(bounds), |_, _, _, _| {}).absolute().inset_0();
        let empty = blocks.is_empty().then(|| Label::new(t.blocks_empty).ink(Ink::Tertiary));
        let row = div()
            .id("row")
            .role(Role::List)
            .aria_label(t.preset_custom)
            .relative()
            .min_h(chip_height(cx) + GAP * 2.0 + px(2.0))
            .px(ROW_GAP)
            .py(GAP)
            .rounded(RADIUS_LARGE)
            .border_1()
            .border_color(if over { p.accent } else { p.line_strong })
            .bg(p.control)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(BETWEEN)
            .child(measure)
            .children(empty)
            .children(chips)
            .children(caret)
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Carried>, _, cx| this.carry(event, cx)))
            .on_drop(cx.listener(|this, carried: &Carried, _, cx| this.put(carried, cx)));
        let utc = blocks.contains(&Block::HourUtc).then(|| Label::caption(t.blocks_utc_note).ink(Ink::Secondary).wrap());
        div()
            .flex()
            .flex_col()
            .gap(GAP)
            .child(Label::caption(t.blocks_hint).ink(Ink::Tertiary).wrap())
            .child(row)
            .children(utc)
    }

    fn placed_chip(&self, i: usize, block: Block, t: &'static Strings, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = Theme::of(cx).palette;
        let label: SharedString = block.label(t).into();
        let placed = self.placed.clone();
        let measure = move |bounds, _: &mut Window, _: &mut App| {
            if let Some(chip) = placed.borrow_mut().get_mut(i) {
                *chip = bounds;
            }
        };
        let cross = &self.crosses[i];
        let cross = div()
            .id(("cross", i))
            .relative()
            .w(grown(px(26.0), cx))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded_r(CORNER)
            .cursor_pointer()
            .hover(|el| if p.contrast { el.bg(p.accent_fill).text_color(p.on_accent) } else { el.bg(p.tint(p.danger)) })
            .track_focus(cross)
            .role(Role::Button)
            .aria_label(format!("{} {label}", t.blocks_remove_tip))
            .children(is_keyed(cross, window).then(|| focus_ring(CORNER, cx)))
            .map(|el| {
                let close = Icon::new(glyph::CLOSE).size(px(10.0));
                // In a contrast theme it takes the ink of whatever is under it.
                el.child(if p.contrast { close } else { close.ink(Ink::Danger) })
            })
            .on_click(cx.listener(move |this, _, window, cx| this.remove(i, window, cx)));
        let line = if block.is_separator() { p.line_strong } else { p.accent };
        let chip = chip(block, label.clone(), cx)
            .pr_0()
            .gap(ROW_GAP)
            .id(("block", i))
            .role(Role::ListItem)
            .aria_label(label.clone())
            .relative()
            .when(self.lifted == Some(i), |el| el.opacity(LIFTED))
            .child(div().flex().items_center().h_full().child(div().w(px(1.0)).h(px(16.0)).bg(line)).child(cross))
            .child(canvas(measure, |_, _, _, _| {}).absolute().inset(px(-1.0)));
        Self::carried(chip, Carried { block, from: Some(i) }, label)
    }

    /// Everything a format can be made of.
    pub fn pieces(&self, t: &'static Strings, window: &Window, cx: &mut Context<Self>) -> Div {
        let mut pieces = FIELDS.iter().chain(&SEPARATORS).zip(&self.pieces).enumerate().map(|(i, (&block, focus))| {
            let label: SharedString = block.label(t).into();
            let p = Theme::of(cx).palette;
            let piece = chip(block, label.clone(), cx)
                .id(("piece", i))
                .relative()
                .hover(|el| if p.contrast { el.bg(p.accent_fill).border_color(p.accent_fill).text_color(p.on_accent) } else { el.border_color(p.text) })
                .track_focus(focus)
                .role(Role::Button)
                .aria_label(label.clone())
                .children(is_keyed(focus, window).then(|| focus_ring(CORNER, cx)))
                .on_click(cx.listener(move |this, _, _, cx| this.append(block, cx)));
            Self::carried(piece, Carried { block, from: None }, label)
        });
        let group = |name: &'static str, pieces: Vec<Stateful<Div>>| {
            let pieces = div().flex().flex_wrap().gap(BETWEEN).children(pieces);
            div().flex().flex_col().gap(BETWEEN).child(Label::caption(name).ink(Ink::Secondary).wrap()).child(pieces)
        };
        let fields = group(t.blocks_fields, pieces.by_ref().take(FIELDS.len()).collect());
        let separators = group(t.blocks_separators, pieces.collect());
        div().flex().flex_col().gap(WIDE).pb(TIGHT).child(fields).child(separators)
    }
}
