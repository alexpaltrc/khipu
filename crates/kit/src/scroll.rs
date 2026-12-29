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

//! Scrolling: the bar Windows 11 draws, and a wheel that glides.
//!
//! The bar is a thread of 2 px that comes when something moves and goes when nothing does. Under the
//! pointer it grows to 6 to be taken; beside the thumb, a press goes a page. A wheel that counts
//! lines sends the page on a spring instead of a jump. A touchpad already says every pixel, so it is
//! left as it is.
//!
//! GPUI scrolls first and this makes the way there smooth, so what scrolls and how far is GPUI's
//! word, for a plain area and for its two kinds of list. The innermost area that moved keeps the
//! wheel, and at its end the one around it goes on.
//!
//! When the keyboard comes to something out of sight, the page goes to it, with some of what is next.
//! After that the page is whoever moves it.
//!
//! At rest there is no frame and no timer.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Div, ElementId, Entity, Hitbox, HitboxBehavior, Hsla, Instant, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce, Role, ScrollEvent, ScrollHandle, SharedString, SpringConfig, StyleRefinement,
    Styled, Task, UniformList, UniformListScrollHandle, Window, canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, size,
};

use crate::keys::{Down, First, Last, Up, inner_ring, is_keyed};
use crate::motion::{ARRIVE, GLIDE, LEAVE, Spring};
use crate::theme::Theme;

/// The strip along the edge that answers the pointer.
const LANE: Pixels = px(12.0);
/// From the edge to the thumb.
const EDGE: Pixels = px(3.0);
const THIN: f32 = 2.0;
const WIDE: f32 = 6.0;
const SHORTEST: Pixels = px(30.0);
/// What a page keeps of the one before.
const KEPT: f32 = 40.0;
/// What stays in sight past the control the keyboard has come to.
const AROUND: f32 = 24.0;
/// How long the bar stays once nothing moves.
const LINGER: Duration = Duration::from_millis(1000);
const WHEEL: SpringConfig = ARRIVE;
/// How far an arrow goes.
const STEP: f32 = 48.0;

/// What is being scrolled.
#[derive(Clone)]
pub(crate) enum Scroll {
    Area(ScrollHandle),
    /// And how high a row is, if the wheel has to stop at one.
    Rows(UniformListScrollHandle, Option<Pixels>),
    Text(Reel),
}

impl Scroll {
    /// How far down it is.
    fn top(&self) -> f32 {
        match self {
            Self::Area(handle) => -f32::from(handle.offset().y),
            Self::Rows(handle, _) => -f32::from(handle.0.borrow().base_handle.offset().y),
            Self::Text(reel) => reel.top().into(),
        }
    }

    /// How far down it can be.
    fn most(&self) -> f32 {
        let most = match self {
            Self::Area(handle) => handle.max_offset().y,
            Self::Rows(handle, _) => handle.0.borrow().base_handle.max_offset().y,
            Self::Text(reel) => reel.most(),
        };
        most.into()
    }

    fn page(&self) -> f32 {
        let page = match self {
            Self::Area(handle) => handle.bounds().size.height,
            Self::Rows(handle, _) => handle.0.borrow().base_handle.bounds().size.height,
            Self::Text(reel) => reel.0.get().page,
        };
        page.into()
    }

    fn go(&self, top: f32) {
        let top = px(top.clamp(0.0, self.most().max(0.0)));
        let area = |handle: &ScrollHandle| handle.set_offset(point(handle.offset().x, -top));
        match self {
            Self::Area(handle) => area(handle),
            Self::Rows(handle, _) => area(&handle.0.borrow().base_handle),
            Self::Text(reel) => reel.go(top),
        }
    }

    /// Where a wheel that counts lines stops on its way to `to`: a text, never in the middle of a row, nor
    /// a list that asked for it.
    fn stop(&self, to: f32, down: bool) -> f32 {
        let row = match self {
            Self::Text(reel) => reel.0.get().row.into(),
            Self::Rows(_, Some(row)) => f32::from(*row),
            _ => 0.0,
        };
        if row <= 0.0 {
            return to;
        }
        let rows = to / row;
        row * if down { (rows - 0.01).ceil() } else { (rows + 0.01).floor() }
    }
}

/// How far down a text is, for the field that lays it out and for its bar.
#[derive(Clone, Default)]
pub(crate) struct Reel(Rc<Cell<Rows>>);

#[derive(Clone, Copy, Default)]
struct Rows {
    top: Pixels,
    whole: Pixels,
    page: Pixels,
    row: Pixels,
}

impl Reel {
    pub fn top(&self) -> Pixels {
        self.0.get().top
    }

    pub fn most(&self) -> Pixels {
        let Rows { whole, page, .. } = self.0.get();
        (whole - page).max(px(0.0))
    }

    pub fn go(&self, top: Pixels) {
        self.0.set(Rows { top: top.clamp(px(0.0), self.most()), ..self.0.get() });
    }

    /// So much text, in rows this high, and so much of it in sight.
    pub fn fit(&self, whole: Pixels, page: Pixels, row: Pixels) {
        self.0.set(Rows { whole, page, row, ..self.0.get() });
        self.go(self.top());
    }
}

/// What an area remembers between frames.
struct Bar {
    scroll: Scroll,
    /// The way to where the wheel sent it, and where this last left it: anywhere else, something
    /// else has moved it, and that wins.
    way: Spring,
    left_at: f32,
    before: f32,
    shown: Spring,
    wide: Spring,
    over: bool,
    /// Where on the thumb it was taken.
    held: Option<Pixels>,
    last_top: Option<f32>,
    moved: Option<Instant>,
    resting: Option<Task<()>>,
}

impl Bar {
    fn new(scroll: Scroll) -> Self {
        Self {
            scroll,
            way: Spring::length(0.0),
            left_at: 0.0,
            before: 0.0,
            shown: Spring::phase(0.0),
            wide: Spring::phase(0.0),
            over: false,
            held: None,
            last_top: None,
            moved: None,
            resting: None,
        }
    }

    fn frame(&mut self, window: &Window, cx: &App) -> (f32, f32) {
        if !self.way.at_rest() {
            if (self.scroll.top() - self.left_at).abs() > 0.5 {
                self.way.jump(self.scroll.top());
            } else {
                let at = self.way.frame(window, cx);
                self.leave_at(at);
            }
        }
        (self.shown.frame(window, cx).clamp(0.0, 1.0), self.wide.frame(window, cx).clamp(0.0, 1.0))
    }

    fn leave_at(&mut self, top: f32) {
        self.scroll.go(top);
        self.left_at = self.scroll.top();
    }

    fn send(&mut self, to: f32) {
        if self.way.at_rest() {
            self.left_at = self.scroll.top();
            self.way.jump(self.left_at);
        }
        self.way.to(to.clamp(0.0, self.scroll.most()), WHEEL);
    }

    /// Where it is going, or where it is.
    fn heading(&self) -> f32 {
        if self.way.at_rest() { self.scroll.top() } else { self.way.target() }
    }

    /// Goes just far enough for `at` to be seen in `area`, and says where it will be.
    fn reveal(&mut self, at: Bounds<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
        let (from, page) = (self.heading(), f32::from(area.size.height));
        let top = f32::from(at.top() - area.top()) + self.scroll.top();
        let height = f32::from(at.size.height);
        let around = AROUND.min((page - height) / 2.0).max(0.0);
        let (first, last) = (top - around, top + height + around - page);
        let to = if first < from { first } else { from.max(last.min(first)) }.clamp(0.0, self.scroll.most().max(0.0));
        if to != from {
            self.send(to);
        }
        Bounds::new(point(at.left(), area.top() + px(top - to)), at.size).intersect(&area)
    }

    /// After GPUI has scrolled: whether it did, and if it was by lines, the way there from where it
    /// was. Another turn the same way adds up; the other way starts from what is seen.
    fn wheel(&mut self, event: &ScrollEvent, motion: bool) -> bool {
        let moved = self.scroll.top() - self.before;
        if moved.abs() < 0.01 {
            return false;
        }
        if motion && !event.delta.precise() {
            let ahead = self.way.target() - self.before;
            let from = if !self.way.at_rest() && ahead * moved > 0.0 { self.way.target() } else { self.before };
            self.leave_at(self.before);
            self.send(self.scroll.stop(from + moved, moved > 0.0));
        } else {
            if !event.delta.precise() {
                self.scroll.go(self.scroll.stop(self.scroll.top(), moved > 0.0));
            }
            self.way.jump(self.scroll.top());
        }
        true
    }

    /// Something moved: the bar comes, and goes again a moment after the last time.
    fn stir(&mut self, cx: &mut Context<Self>) {
        self.moved = Some(cx.background_executor().now());
        self.shown.to(1.0, ARRIVE);
        if self.resting.is_none() {
            self.resting = Some(cx.spawn(async move |this, cx| {
                while let Ok(Some(wait)) = this.update(cx, Self::rest) {
                    cx.background_executor().timer(wait).await;
                }
            }));
        }
    }

    /// How much longer to wait, or nothing once the bar is on its way out.
    fn rest(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let gone_by = self.moved.map_or(LINGER, |moved| cx.background_executor().now().duration_since(moved));
        if gone_by < LINGER {
            return Some(LINGER - gone_by);
        }
        self.resting = None;
        if !self.over && self.held.is_none() {
            self.shown.to(0.0, LEAVE);
            cx.notify();
        }
        None
    }

}

enum Content {
    Children(Vec<AnyElement>),
    List(AnyElement),
}

/// An area that scrolls up and down, with its bar over its right edge. It takes the room its style
/// gives it and, without a height of its own, that of its content up to what there is.
#[derive(IntoElement)]
pub struct Scrolling {
    id: ElementId,
    scroll: Scroll,
    area: Div,
    content: Content,
    always: bool,
    reading: Option<SharedString>,
    melting: Option<Hsla>,
}

impl Scrolling {
    /// Whatever is put in it. `handle` counts its children.
    pub fn new(id: impl Into<ElementId>, handle: &ScrollHandle) -> Self {
        Self::of(id.into(), Scroll::Area(handle.clone()), Content::Children(Vec::new()))
    }

    /// A list whose rows are all as high as each other.
    pub fn rows(id: impl Into<ElementId>, handle: &UniformListScrollHandle, list: UniformList) -> Self {
        let list = list.track_scroll(handle).flex_grow_1().min_h_0().into_any_element();
        Self::of(id.into(), Scroll::Rows(handle.clone(), None), Content::List(list))
    }

    fn of(id: ElementId, scroll: Scroll, content: Content) -> Self {
        Self { id, scroll, area: div(), content, always: false, reading: None, melting: None }
    }

    /// The wheel leaves no row of [`Scrolling::rows`] cut, `row` being how high each one is.
    pub fn by_rows(mut self, row: Pixels) -> Self {
        if let Scroll::Rows(_, by) = &mut self.scroll {
            *by = Some(row);
        }
        self
    }

    /// For what is only read, where Tab has nowhere to stop: Tab stops at the whole while there is more
    /// than fits, and the arrows, Home and End scroll it. `name` is what Narrator calls it.
    pub fn reading(mut self, name: impl Into<SharedString>) -> Self {
        self.reading = Some(name.into());
        self
    }

    /// What there is beyond an edge melts there into what is behind, of this colour, instead of being
    /// cut. Over Mica, which has no colour to paint, a line says that there is more. For an area; not in
    /// a contrast theme, which has no colours in between.
    pub fn melting(mut self, into: Hsla) -> Self {
        self.melting = Some(into);
        self
    }

    /// Never hides its bar, where nothing else says that there is more.
    pub fn always(mut self) -> Self {
        self.always = true;
        self
    }
}

impl Styled for Scrolling {
    fn style(&mut self) -> &mut StyleRefinement {
        self.area.style()
    }
}

impl ParentElement for Scrolling {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        if let Content::Children(children) = &mut self.content {
            children.extend(elements);
        }
    }
}

impl RenderOnce for Scrolling {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (wheel, thumb) = rail((self.id.clone(), "bar"), self.scroll.clone(), self.always, window, cx);
        let id = self.id.clone();
        let edges = match (self.melting, &self.scroll) {
            (Some(into), Scroll::Area(handle)) if !Theme::of(cx).palette.contrast => Some(edges(handle.clone(), into, Theme::of(cx).palette.hairline)),
            _ => None,
        };
        let content = match (self.content, &self.scroll) {
            (Content::Children(children), Scroll::Area(handle)) => {
                div().id(self.id).flex_grow_1().min_h_0().overflow_y_scroll().track_scroll(handle).children(children).into_any_element()
            }
            (Content::Children(children), _) => div().children(children).into_any_element(),
            (Content::List(list), _) => list,
        };
        let area = self.area.relative().flex().flex_col().min_w_0().min_h_0().child(wheel).child(content).children(edges).child(thumb);
        let Some(name) = self.reading else {
            return area.into_any_element();
        };
        let focus = window.use_keyed_state((id.clone(), "reading"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let focus = focus.tab_stop(self.scroll.most() > 0.5);
        let bar = window.use_keyed_state((id.clone(), "bar"), cx, |_, _| Bar::new(self.scroll));
        let go = |to: fn(f32) -> f32| {
            let bar = bar.clone();
            move |cx: &mut App| {
                bar.update(cx, |bar, cx| {
                    bar.send(to(bar.heading()));
                    cx.notify();
                })
            }
        };
        let (up, down, first, last) = (go(|at| at - STEP), go(|at| at + STEP), go(|_| 0.0), go(|_| f32::MAX));
        area.id((id, "area"))
            .role(Role::Document)
            .aria_label(name)
            .key_context("Reading")
            .track_focus(&focus)
            .on_action(move |_: &Up, _, cx| up(cx))
            .on_action(move |_: &Down, _, cx| down(cx))
            .on_action(move |_: &First, _, cx| first(cx))
            .on_action(move |_: &Last, _, cx| last(cx))
            .children(is_keyed(&focus, window).then(|| inner_ring(cx)))
            .into_any_element()
    }
}

/// `into` over each edge that has something beyond it, coming in as the first of it goes out of sight.
/// As high as what the keyboard keeps in sight, so nothing it comes to is ever under one. Where there is
/// nothing to melt into, a line of `hairline`.
fn edges(scroll: ScrollHandle, into: Hsla, hairline: Hsla) -> impl IntoElement {
    // As much of it as a capital is high: of a line that only peeks in, no stray tips are seen.
    const SOLID: f32 = 0.4;
    let paint = move |area: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        // What is cut is cut at a whole pixel of the screen, which may be one further.
        let area = area.dilate(px(1.0 / window.scale_factor()));
        let above = -scroll.offset().y;
        let below = scroll.max_offset().y - above;
        let size = size(area.size.width, px(AROUND).min(area.size.height / 2.0));
        for (beyond, at, angle) in [(above, area.origin, 180.0), (below, point(area.left(), area.bottom() - size.height), 0.0)] {
            let share = (beyond / px(4.0)).clamp(0.0, 1.0);
            if into.a == 0.0 {
                let line = Bounds::new(at, gpui::size(size.width, px(1.0)));
                let line = if angle == 0.0 { line + point(px(0.0), size.height - px(1.0)) } else { line };
                window.paint_quad(fill(line, hairline.opacity(share)));
                continue;
            }
            let there = into.opacity(share);
            let shade = linear_gradient(angle, linear_color_stop(there, SOLID), linear_color_stop(into.opacity(0.0), 1.0));
            window.paint_quad(fill(Bounds::new(at, size), shade));
        }
    };
    canvas(|_, _, _| {}, paint).absolute().inset_0()
}

/// The wheel and the bar of what scrolls inside a relative box, over the box's right edge: the first
/// goes in it before what scrolls, and the second after everything.
pub(crate) fn rail(
    id: impl Into<ElementId>,
    scroll: Scroll,
    always: bool,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, AnyElement) {
    let bar = window.use_keyed_state(id, cx, |_, _| Bar::new(scroll.clone()));
    let (shown, wide) = bar.update(cx, |bar, cx| {
        bar.scroll = scroll.clone();
        bar.frame(window, cx)
    });
    let shown = if always { 1.0 } else { shown };
    let (wheel, follower) = (bar.clone(), bar.clone());
    // What something before this has asked to be shown is not for this to answer.
    let before = Rc::new(Cell::new(None));
    let others = before.clone();
    // First, so that in the way back up it is told last, after whatever scrolls inside.
    let wheel = canvas(move |_, window, _| before.set(window.take_autoscroll()), move |_, _, window, _| listen_to_wheel(wheel, window));
    let thumb = canvas(
        move |area, window, cx| {
            let inside = window.take_autoscroll().map(|at| {
                window.request_animation_frame();
                follower.update(cx, |bar, _| bar.reveal(at, area))
            });
            // Whatever this is in may have to go to it too.
            if let Some(at) = inside.or(others.take()) {
                window.request_autoscroll(at);
            }
            let place = Thumb::place(&scroll, area)?;
            let kind = if shown > 0.0 { HitboxBehavior::BlockMouseExceptScroll } else { HitboxBehavior::Normal };
            Some((place, window.insert_hitbox(area, HitboxBehavior::Normal), window.insert_hitbox(place.lane, kind)))
        },
        move |_, placed, window, cx| {
            if let Some((thumb, area, lane)) = placed {
                thumb.paint(shown, wide, window, cx);
                thumb.listen(bar, area, lane, window, cx);
            } else {
                bar.update(cx, |bar, _| {
                    bar.last_top = None;
                    bar.held = None;
                });
            }
        },
    );
    (wheel.absolute().size_0().into_any_element(), thumb.absolute().inset_0().into_any_element())
}

fn listen_to_wheel(bar: Entity<Bar>, window: &mut Window) {
    window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
        let motion = !cx.reduce_motion();
        let scrolled = bar.update(cx, |bar, cx| {
            if phase == DispatchPhase::Capture {
                bar.before = bar.scroll.top();
                return false;
            }
            let scrolled = bar.wheel(event, motion);
            if scrolled {
                cx.notify();
            }
            scrolled
        });
        if scrolled {
            cx.stop_propagation();
        }
    });
}

#[derive(Clone, Copy)]
struct Thumb {
    lane: Bounds<Pixels>,
    top: Pixels,
    height: Pixels,
    /// How far the page goes for each pixel of the thumb.
    ratio: f32,
}

impl Thumb {
    fn place(scroll: &Scroll, area: Bounds<Pixels>) -> Option<Self> {
        let (most, page) = (scroll.most(), scroll.page());
        if most < 1.0 || page <= 0.0 {
            return None;
        }
        let lane = Bounds::new(point(area.right() - LANE, area.top() + EDGE), size(LANE, (area.size.height - EDGE * 2.0).max(px(0.0))));
        let height = (lane.size.height * (page / (page + most))).max(SHORTEST).min(lane.size.height);
        let room = f32::from(lane.size.height - height).max(1.0);
        Some(Self { lane, top: lane.top() + px(room * (scroll.top() / most).clamp(0.0, 1.0)), height, ratio: most / room })
    }

    fn paint(&self, shown: f32, wide: f32, window: &mut Window, cx: &App) {
        let p = Theme::of(cx).palette;
        let width = px(THIN + (WIDE - THIN) * wide);
        let at = Bounds::new(point(self.lane.right() - EDGE - width, self.top), size(width, self.height));
        let ink = p.melt(p.tertiary.opacity(if p.contrast { 1.0 } else { 0.8 }), p.tertiary, wide);
        window.paint_quad(fill(at, ink.opacity(shown)).corner_radii(width / 2.0));
    }

    fn listen(self, bar: Entity<Bar>, area: Hitbox, lane: Hitbox, window: &mut Window, cx: &mut App) {
        // Whatever moved the page, a key included, brings the bar.
        bar.update(cx, |bar, cx| {
            let top = bar.scroll.top();
            if bar.last_top.replace(top) != Some(top) {
                bar.stir(cx);
                window.request_animation_frame();
            }
        });

        let on = bar.clone();
        let near = lane.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if !phase.capture() {
                return;
            }
            let (inside, over) = (area.is_hovered(window), near.is_hovered(window));
            let held = on.update(cx, |bar, cx| {
                // Let go where nobody could say so.
                if event.pressed_button != Some(MouseButton::Left) {
                    bar.held = None;
                }
                if let Some(grip) = bar.held {
                    let top = f32::from(event.position.y - grip - self.lane.top()) * self.ratio;
                    bar.way.jump(top);
                    bar.leave_at(top);
                    cx.notify();
                    return true;
                }
                if inside || over {
                    if bar.shown.target() != 1.0 {
                        cx.notify();
                    }
                    bar.stir(cx);
                }
                if std::mem::replace(&mut bar.over, over) != over {
                    bar.wide.to(f32::from(over), if over { GLIDE } else { ARRIVE });
                    bar.stir(cx);
                    cx.notify();
                }
                false
            });
            if held {
                cx.stop_propagation();
            }
        });

        let on = bar.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || event.button != MouseButton::Left || !lane.is_hovered(window) {
                return;
            }
            on.update(cx, |bar, cx| {
                let on_thumb = event.position.y - self.top;
                if on_thumb >= px(0.0) && on_thumb < self.height {
                    bar.held = Some(on_thumb);
                } else {
                    let page = (bar.scroll.page() - KEPT).max(KEPT).copysign(on_thumb.into());
                    bar.send(bar.heading() + page);
                }
                cx.notify();
            });
            // The keyboard stays where it was.
            window.prevent_default();
            cx.stop_propagation();
        });

        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
            if phase.capture() && bar.read(cx).held.is_some() {
                let over = self.lane.contains(&window.mouse_position());
                bar.update(cx, |bar, cx| {
                    bar.held = None;
                    bar.over = over;
                    bar.wide.to(f32::from(over), ARRIVE);
                    bar.stir(cx);
                    cx.notify();
                });
            }
        });
    }
}
