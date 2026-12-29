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

//! What is drawn on the colour of what is chosen, in a contrast theme.
//!
//! Those themes come in pairs: a ground and the only ink sure to be read on it. So what is selected or
//! has the pointer on it changes both at once, and all of it, down to the last icon. Whatever is built
//! or drawn inside [`on`] is told so by [`Theme::of`], and nothing in it has to know. Something lit
//! inside something lit takes the same pair the other way round.
//!
//! What floats over the page from in there, a tooltip or a menu, stands on a ground of its own:
//! [`plain`].
//!
//! [`Theme::of`]: crate::Theme::of

use std::cell::Cell;

use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ground {
    Page,
    Lit,
    /// The pair of what is lit, the other way round.
    Turned,
}

thread_local! {
    static GROUND: Cell<Ground> = const { Cell::new(Ground::Page) };
}

/// The ground of what is being built or drawn right now.
pub(crate) fn now() -> Ground {
    GROUND.get()
}

#[derive(Clone, Copy)]
enum Step {
    Stay,
    Lit,
    Turned,
    Page,
}

impl Step {
    fn within<R>(self, f: impl FnOnce() -> R) -> R {
        /// Puts it back even if `f` never returns, so that one test cannot colour the next.
        struct Back(Ground);
        impl Drop for Back {
            fn drop(&mut self) {
                GROUND.set(self.0);
            }
        }
        let was = now();
        let _back = Back(was);
        GROUND.set(match (self, was) {
            (Self::Stay, was) => was,
            (Self::Page, _) => Ground::Page,
            (Self::Lit, Ground::Lit) | (Self::Turned, Ground::Page | Ground::Turned) => Ground::Turned,
            (Self::Lit, _) | (Self::Turned, Ground::Lit) => Ground::Lit,
        });
        f()
    }
}

/// What is chosen or pointed at, if `lit`. Only a contrast theme draws it any differently.
pub fn on<E: IntoElement>(lit: bool, build: impl FnOnce() -> E) -> Grounded {
    Grounded::new(if lit { Step::Lit } else { Step::Stay }, build)
}

/// The pair the other way round, if `lit`: for what is already in the colours of what is chosen.
pub(crate) fn turned<E: IntoElement>(lit: bool, build: impl FnOnce() -> E) -> Grounded {
    Grounded::new(if lit { Step::Turned } else { Step::Stay }, build)
}

/// What floats over the page, whatever it came from.
pub(crate) fn plain<E: IntoElement>(build: impl FnOnce() -> E) -> Grounded {
    Grounded::new(Step::Page, build)
}

/// Builds something that is not drawn from here, on the page's own ground.
pub(crate) fn on_page<R>(f: impl FnOnce() -> R) -> R {
    Step::Page.within(f)
}

/// An element and the ground it is on. It takes no room of its own.
pub struct Grounded {
    step: Step,
    element: AnyElement,
}

impl Grounded {
    fn new<E: IntoElement>(step: Step, build: impl FnOnce() -> E) -> Self {
        Self { step, element: step.within(|| build().into_any_element()) }
    }
}

impl Element for Grounded {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.step.within(|| self.element.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.step.within(|| self.element.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.step.within(|| self.element.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_ground_is_told_from_the_one_around_it() {
        Step::Lit.within(|| {
            assert_eq!(now(), Ground::Lit);
            Step::Lit.within(|| assert_eq!(now(), Ground::Turned));
            Step::Stay.within(|| assert_eq!(now(), Ground::Lit));
            Step::Page.within(|| assert_eq!(now(), Ground::Page));
            assert_eq!(now(), Ground::Lit);
        });
        Step::Turned.within(|| assert_eq!(now(), Ground::Turned));
        assert_eq!(now(), Ground::Page);
    }
}
