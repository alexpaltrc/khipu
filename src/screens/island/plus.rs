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

//! The «+»: alone over the list, or small beside a pill that has taken its place. It is one button in
//! two places, with one hover, one press and one hold of the keyboard.
//!
//! **Not here:** its shape ([`super::pill`]) and its strokes ([`super::mark`]).

use gpui::{App, CursorStyle, Context, Div, FocusHandle, MouseButton, MouseUpEvent, Role, Window, div, prelude::*, px};
use khipu_kit::motion::{ARRIVE, BOUNCE, LEAVE, MORPH, Spring};
use khipu_kit::{Tipped, focus_ring, keys as kit_keys};

use super::Island;
use super::pill::{Body, Touch};
use crate::screens::{Khipu, keys};

/// How much it gives under the pointer's press, and grows for a text held over the window.
const GIVES: f32 = 0.08;
const GROWS: f32 = 0.12;

pub struct Plus {
    pub focus: FocusHandle,
    over: bool,
    hover: Spring,
    press: Spring,
    wide: Spring,
}

impl Plus {
    pub fn new(cx: &App) -> Self {
        let none = Spring::phase(0.0);
        Self { focus: cx.focus_handle().tab_stop(true), over: false, hover: none, press: none, wide: none }
    }

    /// `text_over`: a text from another program is held over the window, to become an expansion.
    pub fn frame(&mut self, text_over: bool, window: &Window, cx: &App) -> Touch {
        self.hover.to(f32::from(self.over), if self.over { ARRIVE } else { LEAVE });
        self.wide.to(f32::from(text_over), MORPH);
        let press = self.press.frame(window, cx);
        Touch { hover: self.hover.frame(window, cx), press, grown: GROWS * self.wide.frame(window, cx) - GIVES * press }
    }

    /// It is not under the pointer any more, nor held: it is somewhere else.
    pub fn rest(&mut self) {
        self.over = false;
        self.press.to(0.0, LEAVE);
    }

    fn release(&mut self) {
        if self.press.target() != 0.0 {
            self.press.to(0.0, BOUNCE);
        }
    }

    /// The button on `body`, which is drawn as one.
    pub fn button(&self, khipu: &Khipu, body: &Body, window: &Window, cx: &mut Context<Island>) -> Div {
        let name = khipu.model.read(cx).t().new_expansion;
        let new = khipu.clone();
        let release = |this: &mut Island, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Island>| {
            this.plus.release();
            cx.notify();
        };
        let keyed = kit_keys::is_keyed(&self.focus, window);
        let shortcut = kit_keys::shortcut(&keys::New, cx);
        let button = div()
            .id("plus")
            .relative()
            .size_full()
            .rounded_full()
            .key_context("Button")
            .role(Role::Button)
            .aria_label(name)
            .when_some(shortcut.clone(), |el, keys| el.aria_keyshortcuts(keys))
            .track_focus(&self.focus)
            .cursor(CursorStyle::PointingHand)
            .children(keyed.then(|| focus_ring(px(body.height / 2.0), cx)))
            .on_hover(cx.listener(|this, over, _, cx| {
                this.plus.over = *over;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.plus.press.to(1.0, LEAVE);
                    cx.notify();
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .on_click(move |_, _, cx| new.change(cx, |model| model.start_creating(model.folder.clone())));
        body.shape(cx).block_mouse_except_scroll().child(Tipped::new("plus-tip", name).control(shortcut, &self.focus).absolute().inset_0().child(button))
    }
}
