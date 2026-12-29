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

//! The keyboard between controls: Tab, the ring that shows where it is, a dialog that keeps it, the
//! keys that menus, choices and dialogs answer, and how a shortcut is written.
//!
//! GPUI does not bind Tab. [`bind`] does, [`crate::WindowFrame`] answers it for the whole window,
//! and an open dialog answers it first through its [`Trap`]. The other keys bound here count only
//! inside the control that names their context, which is deeper than any screen, so Esc closes what
//! is on top and nothing else. The shortcuts themselves are the app's: here is only how they are
//! printed.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Action, App, Div, FocusHandle, Global, IntoElement, KeyBinding, Pixels, RenderOnce, SharedString, Window, actions, canvas, div, prelude::*, px};

use crate::metrics::RADIUS;
use crate::theme::Theme;

actions!(kit, [NextControl, PreviousControl]);
actions!(kit, [Dismiss, Accept, Up, Down, Left, Right, First, Last, Pick]);

/// Every key the kit answers to. Called once, when the app starts.
pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, None),
        KeyBinding::new("shift-tab", PreviousControl, None),
        KeyBinding::new("escape", Dismiss, Some("Popup || Dialog")),
        // On a button, Enter is the button's; in something open over the dialog, that thing's.
        KeyBinding::new("enter", Accept, Some("Dialog && !Button && !Popup")),
        KeyBinding::new("up", Up, Some("Menu || Select || Choices || Reading")),
        KeyBinding::new("down", Down, Some("Menu || Select || Choices || Reading")),
        KeyBinding::new("left", Left, Some("Menu || Choices")),
        KeyBinding::new("right", Right, Some("Menu || Choices")),
        KeyBinding::new("home", First, Some("Menu || Choices || Reading")),
        KeyBinding::new("end", Last, Some("Menu || Choices || Reading")),
        KeyBinding::new("enter", Pick, Some("Menu")),
        KeyBinding::new("space", Pick, Some("Menu")),
    ]);
    crate::field::bind(cx);
}

/// Whether the keyboard is on this control and is what is being used, which is when a ring shows.
pub fn is_keyed(handle: &FocusHandle, window: &Window) -> bool {
    window.last_input_was_keyboard() && handle.is_focused(window)
}

/// The ring round the control the keyboard is on: 2 px, with 1 px of air. It hangs outside the
/// control, which must be `relative()` and have an id, so nothing in it moves when the ring comes.
/// What scrolls goes to where the ring is as it comes.
pub fn focus_ring(radius: Pixels, cx: &App) -> impl IntoElement + use<> {
    Ring(ring(cx).inset(px(-3.0)).rounded(radius + px(3.0)))
}

/// The same inside the edge of a line, which has others against it.
pub(crate) fn inner_ring(cx: &App) -> impl IntoElement + use<> {
    Ring(ring(cx).inset_0().rounded(RADIUS))
}

fn ring(cx: &App) -> Div {
    div().absolute().border_2().border_color(Theme::of(cx).palette.text)
}

#[derive(IntoElement)]
struct Ring(Div);

impl RenderOnce for Ring {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let come = window.use_keyed_state("ring", cx, |_, _| Rc::new(Cell::new(true))).read(cx).clone();
        let ask = move |at, window: &mut Window, _: &mut App| {
            if come.take() {
                window.request_autoscroll(at);
            }
        };
        self.0.child(canvas(ask, |_, _, _, _| {}).absolute().inset_0())
    }
}

/// Keeps Tab inside a dialog while it is open, and gives the keyboard back when it closes.
#[derive(Clone)]
pub struct Trap {
    handle: FocusHandle,
    opener: Option<FocusHandle>,
}

impl Trap {
    /// Takes the keyboard. The first Tab goes to the dialog's first control.
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let (handle, opener) = (cx.focus_handle(), window.focused(cx));
        window.focus(&handle, cx);
        Self { handle, opener }
    }

    pub fn handle(&self) -> &FocusHandle {
        &self.handle
    }

    /// Gives the keyboard back to whatever opened the dialog.
    pub fn release(&self, window: &mut Window, cx: &mut App) {
        if let Some(opener) = &self.opener {
            window.focus(opener, cx);
        }
    }

    /// Makes `dialog` the place Tab does not leave.
    pub fn around(&self, dialog: Div) -> Div {
        keep_tab(&self.handle, dialog.track_focus(&self.handle))
    }
}

/// Answers Tab for what is in `el`, which has `within`.
pub(crate) fn keep_tab(within: &FocusHandle, el: Div) -> Div {
    let (next, previous) = (within.clone(), within.clone());
    el.on_action(move |_: &NextControl, window, cx| go(&next, Window::focus_next, window, cx))
        .on_action(move |_: &PreviousControl, window, cx| go(&previous, Window::focus_prev, window, cx))
}

/// Goes on until it is inside `within` again, or has been everywhere.
fn go(within: &FocusHandle, step: fn(&mut Window, &mut App), window: &mut Window, cx: &mut App) {
    let mut first = None;
    loop {
        step(window, cx);
        let on = window.focused(cx);
        if on.as_ref().is_none_or(|on| on != within && within.contains(on, window)) {
            return;
        }
        if first == on {
            window.focus(within, cx);
            return;
        }
        first = first.or(on);
    }
}

/// The names printed on the keys, where they depend on the language. English unless the app says.
#[derive(Clone)]
pub struct KeyNames {
    pub shift: SharedString,
    pub delete: SharedString,
    pub enter: SharedString,
    pub space: SharedString,
}

impl Global for KeyNames {}

impl Default for KeyNames {
    fn default() -> Self {
        Self { shift: "Shift".into(), delete: "Del".into(), enter: "Enter".into(), space: "Space".into() }
    }
}

/// The keys that run `action`, written the way Windows writes them in menus: «Ctrl+N», «Supr». They
/// are the same wherever it is asked, whether or not they count there: of several, the last bound.
pub fn shortcut(action: &dyn Action, cx: &App) -> Option<SharedString> {
    let names = cx.try_global::<KeyNames>().cloned().unwrap_or_default();
    let bound = cx.key_bindings();
    let bound = bound.borrow();
    bound.bindings_for_action(action).next_back().map(|binding| written(binding, &names))
}

/// Every way to run `action`, the one [`shortcut`] prints first: for a table of them all.
pub fn shortcuts(action: &dyn Action, cx: &App) -> Vec<SharedString> {
    let names = cx.try_global::<KeyNames>().cloned().unwrap_or_default();
    let bound = cx.key_bindings();
    let bound = bound.borrow();
    bound.bindings_for_action(action).rev().map(|binding| written(binding, &names)).collect()
}

fn written(binding: &KeyBinding, names: &KeyNames) -> SharedString {
    let strokes: Vec<String> = binding
        .keystrokes()
        .iter()
        .map(|stroke| {
            let (held, key) = (stroke.modifiers(), stroke.key());
            let mut out = String::new();
            for (on, name) in [(held.platform, "Win"), (held.control, "Ctrl"), (held.shift, &names.shift), (held.alt, "Alt")] {
                if on {
                    out.push_str(name);
                    out.push('+');
                }
            }
            match key {
                "delete" => out.push_str(&names.delete),
                "enter" => out.push_str(&names.enter),
                "space" => out.push_str(&names.space),
                "escape" => out.push_str("Esc"),
                "tab" => out.push_str("Tab"),
                "up" => out.push('↑'),
                "down" => out.push('↓'),
                "left" => out.push('←'),
                "right" => out.push('→'),
                key => out.push_str(&key.to_uppercase()),
            }
            out
        })
        .collect();
    strokes.join(" ").into()
}
