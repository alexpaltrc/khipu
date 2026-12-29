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

//! What opens over the page: beside the control that asked for it, or where the pointer is.
//!
//! A [`Popup`] is the state of one, kept by the view that opens it, and by [`Flyout`] for a button
//! that opens one. It goes on the side asked for or, if it does not fit, on the other, and never
//! leaves the window; what is taller than the room there is scrolls inside. It unrolls from the edge
//! it hangs from while what it holds stays still, so nothing is read in motion.
//!
//! It takes the keyboard while it is open and gives it back to whoever had it. Esc closes it, and so
//! does a press anywhere else, which does nothing more than that; only a right click goes on, to
//! open the next menu at once. One made with [`Popup::beneath`] leaves the keyboard where it is.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Context, Deferred, Div, Element, ElementId, Entity, FocusHandle, GlobalElementId, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, Pixels, Point, Position, RenderOnce, Role, ScrollEvent, Stateful, Style, Window, canvas,
    deferred, div, point, prelude::*, px, size,
};

use crate::button::Button;
use crate::ground::on_page;
use crate::keys::{Dismiss, keep_tab};
use crate::menu::{Lines, Menu};
use crate::metrics::{GAP, RADIUS_LARGE, TIGHT, WIDE, grown};
use crate::motion::{Presence, span};
use crate::scroll::Scrolling;
use crate::theme::{Theme, faint};
use crate::voice::{self, Words};

/// Above dialogs, below tooltips.
const LAYER: usize = 50;
/// How much of it is there when it starts to unroll.
const FOLDED: f32 = 0.6;

#[derive(Clone, Copy, PartialEq)]
enum Along {
    Start,
    End,
}

#[derive(Clone, Copy, PartialEq)]
enum Width {
    Fixed(Pixels),
    /// As wide as what it holds, and never less than this.
    Content(Pixels),
    /// As wide as what it hangs from.
    Same,
}

/// Where it goes from what it belongs to. Under it, starting where it starts, unless told otherwise.
#[derive(Clone, Copy)]
pub struct Place {
    above: bool,
    along: Along,
    width: Width,
}

impl Default for Place {
    fn default() -> Self {
        Self::below()
    }
}

impl Place {
    pub fn below() -> Self {
        Self { above: false, along: Along::Start, width: Width::Content(px(0.0)) }
    }

    pub fn above() -> Self {
        Self { above: true, ..Self::below() }
    }

    /// Ending where it ends.
    pub fn end(mut self) -> Self {
        self.along = Along::End;
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Width::Fixed(width);
        self
    }

    pub fn at_least(mut self, width: Pixels) -> Self {
        self.width = Width::Content(width);
        self
    }

    pub fn as_wide(mut self) -> Self {
        self.width = Width::Same;
        self
    }
}

/// One thing that opens, and whether it is open.
#[derive(Clone)]
pub struct Popup(pub(crate) Entity<State>);

pub(crate) struct State {
    presence: Presence<()>,
    focus: FocusHandle,
    /// A press outside is heard by what it falls on.
    light: bool,
    /// The keyboard stays with who has it.
    aside: bool,
    /// Who had the keyboard.
    opener: Option<FocusHandle>,
    /// What it hangs from: a control, or a point.
    at: Rc<Cell<Bounds<Pixels>>>,
    /// What a menu remembers while it is open.
    pub lines: Lines,
}

impl State {
    fn new(cx: &App) -> Self {
        Self { presence: Presence::default(), focus: cx.focus_handle(), light: false, aside: false, opener: None, at: Rc::default(), lines: Lines::default() }
    }
}

impl Popup {
    /// For a view that opens it by itself: a context menu, or what a click in a text opens.
    pub fn new<V: 'static>(cx: &mut Context<V>) -> Self {
        let state = cx.new(|cx| State::new(cx));
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self(state)
    }

    /// The same, for something to work with beside what it is about: a press outside closes it too,
    /// and does what it would have done without it.
    pub fn light<V: 'static>(cx: &mut Context<V>) -> Self {
        let popup = Self::new(cx);
        popup.0.update(cx, |state, _| state.light = true);
        popup
    }

    /// The same, for what a field offers while it is written in: the keyboard stays in the field, whose
    /// owner says what the keys do in here and closes it with Esc.
    pub fn beneath<V: 'static>(cx: &mut Context<V>) -> Self {
        let popup = Self::light(cx);
        popup.0.update(cx, |state, _| state.aside = true);
        popup
    }

    pub(crate) fn keyed(id: ElementId, window: &mut Window, cx: &mut App) -> Self {
        Self(window.use_keyed_state((id, "popup"), cx, |_, cx| State::new(cx)))
    }

    pub(crate) fn focus(&self, cx: &App) -> FocusHandle {
        self.0.read(cx).focus.clone()
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.0.read(cx).presence.is_shown()
    }

    /// Marks its parent, which must be `relative()`, as what it hangs from.
    pub fn anchor(&self, cx: &App) -> impl IntoElement + use<> {
        let at = self.0.read(cx).at.clone();
        canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0()
    }

    /// Says what it hangs from where no element can: a word inside a text. Can be called while
    /// drawing, to follow it.
    pub fn beside(&self, bounds: Bounds<Pixels>, cx: &App) {
        self.0.read(cx).at.set(bounds);
    }

    /// Opens it from what it hangs from.
    pub fn open(&self, window: &mut Window, cx: &mut App) {
        let (opener, keyed) = (window.focused(cx), window.last_input_was_keyboard());
        let focus = self.0.update(cx, |state, cx| {
            if !state.presence.is_shown() {
                state.opener = opener;
            }
            state.lines = Lines::opened(keyed);
            state.presence.show(());
            cx.notify();
            (!state.aside).then(|| state.focus.clone())
        });
        if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
    }

    /// Opens it at a point of the window. Open somewhere else, it does not travel: it opens anew.
    pub fn open_at(&self, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        self.close(window, cx);
        self.0.update(cx, |state, _| {
            state.presence = Presence::default();
            state.at.set(Bounds::new(at, size(px(0.0), px(0.0))));
        });
        self.open(window, cx);
    }

    /// Closes it, and gives the keyboard back if it is still in it.
    pub fn close(&self, window: &mut Window, cx: &mut App) {
        let state = self.0.read(cx);
        if !state.presence.is_shown() {
            return;
        }
        let opener = state.opener.clone().filter(|_| state.focus.contains_focused(window, cx));
        self.0.update(cx, |state, cx| {
            state.presence.hide();
            cx.notify();
        });
        if let Some(opener) = opener {
            window.focus(&opener, cx);
        }
    }

    /// Whatever `content` draws, on a card with a margin. Goes anywhere in the view: it finds its
    /// own place, and is nothing while it is closed.
    pub fn card<E: IntoElement>(&self, place: Place, window: &mut Window, cx: &mut App, content: impl FnOnce(&mut Window, &mut App) -> E) -> Option<Deferred> {
        let state = self.0.read(cx);
        let (within, scroll, aside) = (state.focus.clone(), state.lines.scroll.clone(), state.aside);
        self.draw(place, window, cx, |root, window, cx| {
            let content = voice::read(&Words::default(), div().p(WIDE).child(content(window, cx)));
            let content = Scrolling::new("content", &scroll).child(content);
            let root = if aside { root } else { keep_tab(&within, root).key_context("Popup") };
            root.child(content).id("card").role(Role::Group)
        })
    }

    /// A menu.
    pub fn menu(&self, place: Place, window: &mut Window, cx: &mut App, lines: impl FnOnce(Menu, &mut Window, &mut App) -> Menu) -> Option<Deferred> {
        // Like every menu of Windows, it does not stay open behind another window.
        if !window.is_window_active() && self.is_open(cx) {
            let popup = self.clone();
            window.defer(cx, move |window, cx| popup.close(window, cx));
        }
        self.draw(place, window, cx, |root, window, cx| lines(Menu::new(self), window, cx).fill(root.key_context("Popup Menu"), window, cx))
    }

    fn draw(&self, place: Place, window: &mut Window, cx: &mut App, fill: impl FnOnce(Div, &mut Window, &mut App) -> Stateful<Div>) -> Option<Deferred> {
        let (phase, focus) = self.0.update(cx, |state, cx| {
            let phase = state.presence.frame(window, cx).map(|(_, phase)| phase);
            phase.map(|phase| (phase, (!state.aside).then(|| state.focus.clone())))
        })?;
        let open = self.is_open(cx);
        let popup = self.clone();
        let root = div()
            .when_some(focus, |el, focus| el.track_focus(&focus).on_action(move |_: &Dismiss, window, cx| popup.close(window, cx)))
            .w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .text_color(on_page(|| Theme::of(cx).palette.text))
            .opacity(span(phase, 0.2, 0.8));
        let content = on_page(|| fill(root, window, cx).into_any_element());
        let floating = Floating { popup: self.clone(), at: self.0.read(cx).at.clone(), place, phase, open, content };
        Some(deferred(floating).priority(LAYER))
    }
}

/// Finds the place once it knows its size, and draws what is there so far.
struct Floating {
    popup: Popup,
    at: Rc<Cell<Bounds<Pixels>>>,
    place: Place,
    phase: f32,
    open: bool,
    content: AnyElement,
}

impl Floating {
    /// Lays the content out and says where it goes, and whether that is above.
    fn settle(&mut self, window: &mut Window, cx: &mut App) -> (Bounds<Pixels>, bool) {
        let at = self.at.get();
        let view = window.viewport_size();
        let widest = view.width - GAP * 2.0;
        let (width, least) = match self.place.width {
            Width::Fixed(width) => (AvailableSpace::Definite(grown(width, cx).min(widest)), px(0.0)),
            Width::Same => (AvailableSpace::Definite(at.size.width.min(widest)), px(0.0)),
            Width::Content(least) => (AvailableSpace::MaxContent, grown(least, cx).min(widest)),
        };
        let mut wanted = self.content.layout_as_root(size(width, AvailableSpace::MaxContent), window, cx);
        if width == AvailableSpace::MaxContent && (wanted.width < least || wanted.width > widest) {
            let width = AvailableSpace::Definite(wanted.width.max(least).min(widest));
            wanted = self.content.layout_as_root(size(width, AvailableSpace::MaxContent), window, cx);
        }

        let air = if at.is_empty() { px(0.0) } else { TIGHT };
        let below = view.height - GAP - at.bottom() - air;
        let over = at.top() - air - GAP;
        let (first, second) = if self.place.above { (over, below) } else { (below, over) };
        let above = if wanted.height <= first || (wanted.height > second && first >= second) { self.place.above } else { !self.place.above };
        let room = if above { over } else { below };
        if wanted.height > room {
            let room = size(AvailableSpace::Definite(wanted.width), AvailableSpace::Definite(room));
            wanted = self.content.layout_as_root(room, window, cx);
        }

        let x = match self.place.along {
            Along::Start => at.left(),
            Along::End => at.right() - wanted.width,
        };
        let x = x.min(view.width - GAP - wanted.width).max(GAP);
        let y = if above { at.top() - air - wanted.height } else { at.bottom() + air };
        (Bounds::new(point(window.pixel_snap(x), window.pixel_snap(y)), wanted), above)
    }
}

impl Element for Floating {
    type RequestLayoutState = ();
    type PrepaintState = (Bounds<Pixels>, AnyElement);

    /// Each has names of its own, so one can open while another is still leaving.
    fn id(&self) -> Option<ElementId> {
        Some(("popup", self.popup.0.entity_id()).into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (window.request_layout(Style { position: Position::Absolute, ..Style::default() }, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> (Bounds<Pixels>, AnyElement) {
        let (whole, above) = self.settle(window, cx);
        let height = window.pixel_snap(whole.size.height * (FOLDED + (1.0 - FOLDED) * self.phase));
        let top = if above { whole.bottom() - height } else { whole.top() };
        let shape = Bounds::new(point(whole.left(), top), size(whole.size.width, height));

        let p = Theme::of(cx).palette;
        let mut surface = div()
            .size_full()
            .rounded(RADIUS_LARGE)
            .bg(p.card)
            .border_1()
            .border_color(p.hairline)
            // There almost at once, so that what is under it is never read through it, and its shadow
            // once it is, or it would be seen through it.
            .shadow(faint(p.popup_shadow(), span(self.phase, 0.2, 0.7)))
            .opacity(span(self.phase, 0.0, 0.2))
            .into_any_element();
        surface.prepaint_as_root(shape.origin, shape.size.map(AvailableSpace::Definite), window, cx);

        // Closing, it covers what it holds: a second click falls on nothing, neither here nor under it.
        if self.open {
            window.insert_hitbox(shape, HitboxBehavior::BlockMouse);
        }
        window.with_content_mask(Some(ContentMask { bounds: shape }), |window| self.content.prepaint_at(whole.origin, window, cx));
        if !self.open {
            window.insert_hitbox(shape, HitboxBehavior::BlockMouse);
        }
        (shape, surface)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        (shape, surface): &mut (Bounds<Pixels>, AnyElement),
        window: &mut Window,
        cx: &mut App,
    ) {
        surface.paint(window, cx);
        let shape = *shape;
        if self.open {
            // Said before the content, so heard after it: what gets here, nothing inside wanted.
            let (popup, light) = (self.popup.clone(), self.popup.0.read(cx).light);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let inside = shape.contains(&event.position);
                if !inside {
                    popup.close(window, cx);
                }
                if inside || (event.button != MouseButton::Right && !light) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                if phase.bubble() {
                    cx.stop_propagation();
                }
            });
        }
        window.with_content_mask(Some(ContentMask { bounds: shape }), |window| self.content.paint(window, cx));
    }
}

type Content = Box<dyn FnOnce(&Popup, Place, &mut Window, &mut App) -> Option<Deferred>>;

/// A button and what it opens.
#[derive(IntoElement)]
pub struct Flyout {
    button: Button,
    place: Place,
    content: Option<Content>,
}

impl Flyout {
    /// Pressing `button` opens it, instead of whatever it did.
    pub fn new(button: Button) -> Self {
        Self { button, place: Place::below(), content: None }
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    pub fn menu(mut self, lines: impl FnOnce(Menu, &mut Window, &mut App) -> Menu + 'static) -> Self {
        let name = self.button.name().clone();
        self.content = Some(Box::new(move |popup, place, window, cx| popup.menu(place, window, cx, |menu, window, cx| lines(menu.named(name), window, cx))));
        self
    }
}

impl RenderOnce for Flyout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let popup = Popup::keyed(self.button.id().clone(), window, cx);
        let content = self.content.and_then(|content| content(&popup, self.place, window, cx));
        let button = self.button.expanded(popup.is_open(cx));
        div().relative().flex_none().child(popup.anchor(cx)).child(button.on_click(move |_, window, cx| popup.open(window, cx))).children(content)
    }
}
