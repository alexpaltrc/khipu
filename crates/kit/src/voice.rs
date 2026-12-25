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

//! What Narrator reads of words that are not the name of anything: what a dialog says, a notice, what
//! is under a title, and the explanation beside a control.
//!
//! Words are seen without anyone saying so, and heard only if something says them. Here a container
//! says so once for everything in it ([`read`]): each [`Label`](crate::Label) laid out in it can be
//! read by itself, and the container knows all of them, to be read whole as it opens. An explanation
//! goes to the control it is about ([`about`]). What a control already says as its name stays out
//! ([`Label::silent`](crate::Label::silent)).
//!
//! While nothing is there to listen, none of this is done.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Global, InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, Window,
};

/// The words of a container, known once it has been laid out.
#[derive(Clone, Default)]
pub(crate) struct Words(Rc<RefCell<Vec<SharedString>>>);

impl Words {
    /// All of them, if there are any.
    pub fn whole(&self) -> Option<String> {
        let words = self.0.borrow();
        (!words.is_empty()).then(|| words.join("\n"))
    }
}

/// What is being laid out right now.
#[derive(Default)]
struct Voice {
    /// Whoever wants to know what is said, from the outside in.
    listening: Vec<Words>,
    /// How many labels have been told apart since the outermost of them.
    said: usize,
    about: Option<SharedString>,
}

impl Global for Voice {}

/// Lays out `child` with every word in it to be read, and kept in `words`. It has to be inside
/// something with an id.
pub(crate) fn read(words: &Words, child: impl IntoElement) -> Said {
    Said { wrap: Wrap::Words(words.clone()), child: child.into_any_element() }
}

/// Lays out `child` with `text` as the explanation of the control in it.
pub(crate) fn about(text: Option<SharedString>, child: impl IntoElement) -> Said {
    Said { wrap: Wrap::About(text), child: child.into_any_element() }
}

/// The explanation of the control that is being laid out.
pub(crate) fn explained(cx: &App) -> Option<SharedString> {
    cx.try_global::<Voice>()?.about.clone()
}

/// Says some words, if there is anything to say them. The name to tell them apart by comes back.
pub(crate) fn say(text: &SharedString, cx: &mut App) -> Option<ElementId> {
    if text.is_empty() || cx.try_global::<Voice>()?.listening.is_empty() {
        return None;
    }
    let voice = cx.global_mut::<Voice>();
    voice.said += 1;
    voice.listening.iter().for_each(|words| words.0.borrow_mut().push(text.clone()));
    Some(("words", voice.said).into())
}

enum Wrap {
    Words(Words),
    About(Option<SharedString>),
}

pub(crate) struct Said {
    wrap: Wrap,
    child: AnyElement,
}

impl Element for Said {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        if !window.is_a11y_active() {
            return (self.child.request_layout(window, cx), ());
        }
        let layout = match &mut self.wrap {
            Wrap::Words(words) => {
                let voice = cx.default_global::<Voice>();
                if voice.listening.is_empty() {
                    voice.said = 0;
                }
                voice.listening.push(words.clone());
                let layout = self.child.request_layout(window, cx);
                cx.default_global::<Voice>().listening.pop();
                layout
            }
            Wrap::About(text) => {
                let before = std::mem::replace(&mut cx.default_global::<Voice>().about, text.take());
                let layout = self.child.request_layout(window, cx);
                cx.default_global::<Voice>().about = before;
                layout
            }
        };
        (layout, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
