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

//! The tooltip: the name of a control and its keys, under it.
//!
//! It comes after a moment under the pointer, or under the keyboard, and at once when another one
//! has just left, so going along a bar reads every name without waiting again. Pressing the control
//! sends it away until the pointer or the keyboard has been elsewhere.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, Deferred, Div, ElementId, FocusHandle, Global, Instant, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, StyleRefinement,
    Styled, Task, Window, anchored, canvas, deferred, div, point, prelude::*, px,
};

use crate::ground::plain;
use crate::keys::is_keyed;
use crate::label::{Ink, Label};
use crate::metrics::{GAP, RADIUS, grown};
use crate::motion::Presence;
use crate::theme::Theme;

const WAIT: Duration = Duration::from_millis(500);
/// How long after one tooltip has gone the next still comes at once.
const FOLLOWING: Duration = Duration::from_millis(250);
const WIDEST: Pixels = px(320.0);
const RISE: f32 = 4.0;
/// Above menus and dialogs.
const LAYER: usize = 100;

/// When a tooltip was last seen, in any window.
struct LastSeen(Instant);

impl Global for LastSeen {}

#[derive(Default)]
pub(crate) struct Tip {
    /// Something is on the control.
    wanted: bool,
    /// The control was pressed, and nothing has left it since.
    dismissed: bool,
    waiting: Option<Task<()>>,
    presence: Presence<()>,
    /// Where the control was drawn last.
    at: Rc<Cell<Bounds<Pixels>>>,
}

impl Tip {
    /// Says whether the pointer or the keyboard is on the control. `tip` finds this in its owner.
    pub fn want<T: 'static>(&mut self, wanted: bool, tip: fn(&mut T) -> &mut Tip, cx: &mut Context<T>) {
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted;
        self.dismissed &= wanted;
        self.waiting = None;
        if !wanted {
            self.leave(cx);
        } else if !self.dismissed {
            let now = cx.background_executor().now();
            if cx.try_global::<LastSeen>().is_some_and(|seen| now.duration_since(seen.0) < FOLLOWING) {
                self.presence.show(());
                return;
            }
            self.waiting = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                // The control may have gone in the meantime, and its tooltip with it.
                let _ = this.update(cx, |this, cx| {
                    tip(this).presence.show(());
                    cx.notify();
                });
            }));
        }
    }

    pub fn dismiss(&mut self, cx: &mut App) {
        (self.dismissed, self.waiting) = (true, None);
        self.leave(cx);
    }

    fn leave(&mut self, cx: &mut App) {
        if self.presence.is_shown() {
            self.presence.hide();
            let now = cx.background_executor().now();
            cx.set_global(LastSeen(now));
        }
    }

    /// What to lay inside the control, which must be `relative()`.
    pub fn layer(&mut self, name: &SharedString, keys: Option<&SharedString>, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let seen = self.presence.frame(window, cx).map(|(_, phase)| phase);
        let at = self.at.clone();
        let measure = canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0();
        let bubble = seen.map(|phase| {
            plain(|| {
                let words = div()
                    .flex()
                    .items_baseline()
                    .child(Label::caption(name.clone()).silent().wrap())
                    .when_some(keys, |el, keys| el.child(Label::caption(format!(" ({keys})")).silent().ink(Ink::Secondary)));
                bubble(self.at.get(), phase, words, cx)
            })
        });
        div().absolute().inset_0().child(measure).children(bubble)
    }
}

/// Words in a bubble under `at`, in the window. To be called on `plain` ground.
pub(crate) fn bubble(at: Bounds<Pixels>, phase: f32, words: impl IntoElement, cx: &App) -> Deferred {
    let p = Theme::of(cx).palette;
    let bubble = div()
        .max_w(grown(WIDEST, cx))
        .px(GAP)
        .py(px(5.0))
        .rounded(RADIUS)
        .bg(p.card)
        .border_1()
        .border_color(p.hairline)
        .shadow(p.tip_shadow())
        .text_color(p.text)
        .opacity(phase)
        .child(words);
    let place = anchored()
        .attach(at, Anchor::BottomCenter)
        .anchor(Anchor::TopCenter)
        .offset(point(px(0.0), px(6.0 - RISE * (1.0 - phase))))
        .snap_to_window_with_margin(GAP);
    deferred(place.child(bubble)).priority(LAYER)
}

/// A tooltip for what is not a button: words that were cut short, a mark, a sample.
#[derive(IntoElement)]
pub struct Tipped {
    id: ElementId,
    tip: SharedString,
    only: Option<Box<dyn Fn() -> bool>>,
    keys: Option<SharedString>,
    focus: Option<FocusHandle>,
    area: Div,
}

#[derive(Default)]
struct Over {
    over: bool,
    tip: Tip,
}

impl Tipped {
    pub fn new(id: impl Into<ElementId>, tip: impl Into<SharedString>) -> Self {
        Self { id: id.into(), tip: tip.into(), only: None, keys: None, focus: None, area: div() }
    }

    /// For a control that is not one of the kit's: its keys too, as [`crate::keys::shortcut`] writes
    /// them, and shown as well while the keyboard is on `focus`.
    pub fn control(mut self, keys: Option<SharedString>, focus: &FocusHandle) -> Self {
        (self.keys, self.focus) = (keys, Some(focus.clone()));
        self
    }

    /// Not shown unless `needed` says so once the pointer is on it.
    pub(crate) fn only(mut self, needed: impl Fn() -> bool + 'static) -> Self {
        self.only = Some(Box::new(needed));
        self
    }
}

impl Styled for Tipped {
    fn style(&mut self) -> &mut StyleRefinement {
        self.area.style()
    }
}

impl ParentElement for Tipped {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.area.extend(elements);
    }
}

impl RenderOnce for Tipped {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state((self.id.clone(), "tip"), cx, |_, _| Over::default());
        let layer = state.update(cx, |state, cx| {
            let keyed = self.focus.as_ref().is_some_and(|focus| is_keyed(focus, window) && window.is_window_active());
            let wanted = (state.over || keyed) && self.only.as_ref().is_none_or(|needed| needed());
            state.tip.want(wanted, |state: &mut Over| &mut state.tip, cx);
            state.tip.layer(&self.tip, self.keys.as_ref(), window, cx)
        });
        let pressed = state.clone();
        self.area
            .relative()
            .child(layer)
            .id(self.id)
            .on_hover(move |over, _, cx| {
                state.update(cx, |state, cx| {
                    state.over = *over;
                    cx.notify();
                })
            })
            .on_any_mouse_down(move |_, _, cx| {
                pressed.update(cx, |state, cx| {
                    state.tip.dismiss(cx);
                    cx.notify();
                })
            })
    }
}
