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

//! The highlight that glides: one shape for a whole group, travelling under whatever the pointer or
//! the keyboard is on. A list, a menu and a row of buttons all use this one.
//!
//! What can be highlighted says where it is as it is laid out ([`Glide::target`]), and the group
//! that holds them ([`Glide::under`]) paints the shape beneath them all. Each edge of the shape is
//! its own spring, so it stretches between things of different sizes and takes a new course
//! mid-flight without a stop. Two rules keep it honest: it never trails by more than the size of
//! what it is heading for, and turning back is immediate. What is being scrolled carries it along.
//!
//! In a contrast theme it does not travel: the words on it change with it, so it is only ever where they
//! were laid out for it. What is on it asks ([`Glide::lit`]) and draws itself on that ground
//! ([`crate::ground`]).
//!
//! It asks for a frame only while something is still moving. The group must not hold a cached view:
//! its targets would not say where they are.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    Instant, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Size, SpringState,
    Styled, Window, canvas, fill, point, px, size,
};

use crate::motion::{GLIDE, elapsed};
use crate::theme::{Palette, Theme};

const FADE_IN: f32 = 0.10;
const FADE_OUT: f32 = 0.16;
/// The pointer crossing a gap between two things does not start a fade.
const LINGER: f32 = 0.07;
/// Nearly gone, it lands on the next thing instead of crossing the window to it.
const LAND_BELOW: f32 = 0.35;
/// See [`Look::mark`].
const MARK: Size<Pixels> = Size { width: px(3.0), height: px(16.0) };

/// One step of an edge towards `to`, never further from it than `reach`.
fn chase(edge: SpringState, to: f32, reach: f32, dt: f32) -> SpringState {
    // Speed away from the target is dropped, not worked off.
    let (omega, _) = GLIDE.canonical();
    let limit = omega * (to - edge.position);
    let velocity = edge.velocity.clamp(limit.min(0.0), limit.max(0.0));
    let next = GLIDE.step(SpringState { velocity, ..edge }, to, dt);
    let left = next.position - to;
    if GLIDE.is_settled(next, to, 0.05) {
        SpringState { position: to, velocity: 0.0 }
    } else if left.abs() > reach {
        SpringState { position: to + reach.copysign(left), velocity: -omega * reach.copysign(left) }
    } else {
        next
    }
}

/// Left, top, right, bottom.
type Edges = [f32; 4];

struct Target {
    key: usize,
    at: Bounds<Pixels>,
    /// Where it can be seen: the shape stays in the part of the group that scrolls, with its lines.
    within: Bounds<Pixels>,
    /// It has a fill of its own.
    filled: bool,
}

fn edges(b: Bounds<Pixels>) -> Edges {
    [b.left(), b.top(), b.right(), b.bottom()].map(f32::from)
}

#[derive(Default)]
struct State {
    targets: Vec<Target>,
    /// What the keyboard is on.
    keyed: Option<usize>,
    /// What is lit, for a group whose owner decides it.
    told: Option<Option<usize>>,
    /// The next place is not reached but taken.
    jumping: bool,
    pressed: bool,
    /// The pointer has left the window, though GPUI still knows where it was.
    outside: bool,
    /// What was told that it is lit when it was laid out, for a contrast theme.
    shown: Option<usize>,
    /// What the shape is on, and where that was in the last frame.
    on: Option<(usize, Edges)>,
    at: [SpringState; 4],
    alpha: f32,
    last: Option<Instant>,
    left: Option<Instant>,
}

impl State {
    fn under(&self, p: Point<Pixels>) -> Option<usize> {
        self.targets.iter().find(|target| target.at.contains(&p) && target.within.contains(&p)).map(|target| target.key)
    }

    /// Where the shape should be, with the pointer over the group at `over`.
    fn goal(&self, over: Option<Point<Pixels>>, keyboard: bool) -> Option<usize> {
        match self.told {
            Some(told) => told,
            None if keyboard => self.keyed,
            None => over.and_then(|p| self.under(p)),
        }
    }

    fn edges_of(&self, key: usize) -> Option<Edges> {
        self.targets.iter().find(|target| target.key == key).map(|target| edges(target.at))
    }

    /// The nearest to `key` in the line above it, or under it.
    fn beside(&self, key: usize, under: bool) -> Option<usize> {
        let from = self.targets.iter().find(|target| target.key == key)?.at;
        let apart = |to: &Target| {
            let (dx, dy) = (to.at.center().x - from.center().x, to.at.center().y - from.center().y);
            (dy.abs(), dx.abs())
        };
        let there = |to: &&Target| if under { to.at.top() >= from.bottom() } else { to.at.bottom() <= from.top() };
        let near = |a: &&Target, b: &&Target| apart(a).partial_cmp(&apart(b)).unwrap_or(std::cmp::Ordering::Equal);
        self.targets.iter().filter(there).min_by(near).map(|target| target.key)
    }

    fn put(&mut self, at: Edges) {
        self.at = at.map(|position| SpringState { position, velocity: 0.0 });
    }

    /// Moves everything on to `now`, towards `goal`. True while it is still moving.
    fn step(&mut self, goal: Option<usize>, now: Instant, motion: bool) -> bool {
        let dt = elapsed(self.last, now);
        // What it is on has moved: go with it before anything else.
        if let Some((key, was)) = self.on
            && let Some(is) = self.edges_of(key)
        {
            for i in 0..4 {
                self.at[i].position += is[i] - was[i];
            }
            self.on = Some((key, is));
        }
        let moving = if let Some((key, to)) = goal.and_then(|key| self.edges_of(key).map(|to| (key, to))) {
            (self.on, self.left) = (Some((key, to)), None);
            if !motion || std::mem::take(&mut self.jumping) || self.alpha < LAND_BELOW {
                self.put(to);
            }
            let size = [to[2] - to[0], to[3] - to[1]];
            for i in 0..4 {
                self.at[i] = chase(self.at[i], to[i], size[i % 2], dt);
            }
            self.alpha = if motion { (self.alpha + dt / FADE_IN).min(1.0) } else { 1.0 };
            self.alpha < 1.0 || self.at.iter().zip(to).any(|(edge, to)| edge.position != to)
        } else {
            let left = *self.left.get_or_insert(now);
            if !motion {
                self.alpha = 0.0;
            } else if now.duration_since(left).as_secs_f32() > LINGER {
                self.alpha = (self.alpha - dt / FADE_OUT).max(0.0);
            }
            if self.alpha == 0.0 {
                (self.on, self.left) = (None, None);
            }
            self.alpha > 0.0
        };
        self.last = moving.then_some(now);
        moving
    }
}

/// How the shape is drawn.
#[derive(Clone, Copy)]
pub struct Look {
    pub wash: Hsla,
    pub pressed: Hsla,
    pub radius: Pixels,
    /// A line above every target but the first, giving way to the shape as it passes.
    pub hairline: Option<Hsla>,
    /// A short upright line where the shape begins, as Windows marks what is chosen in a list.
    pub mark: Option<Hsla>,
    /// An edge around the shape, for one that the wash alone would not tell from what it is on.
    pub edge: Option<Hsla>,
    /// The words change with it, and could not be read halfway.
    pub contrast: bool,
}

impl Look {
    /// The buttons of a bar, the lines of a menu.
    pub fn controls(p: &Palette) -> Self {
        Self { wash: p.selected_hover, pressed: p.hover, radius: crate::metrics::RADIUS, hairline: None, mark: None, edge: None, contrast: p.contrast }
    }

    /// The rows of a list, with a line between them.
    pub fn rows(p: &Palette) -> Self {
        Self { wash: p.hover, pressed: p.selected, hairline: Some(p.hairline), ..Self::controls(p) }
    }
}

/// Kept by the view that draws the group.
#[derive(Clone, Default)]
pub struct Glide(Rc<RefCell<State>>);

impl Glide {
    /// Marks its parent, which must be `relative()`, as somewhere the shape can go.
    pub fn target(&self, key: usize) -> impl IntoElement + use<> {
        self.mark(key, false)
    }

    /// The same for one with a fill of its own, such as a chosen row: no line is drawn against it.
    pub fn filled(&self, key: usize) -> impl IntoElement + use<> {
        self.mark(key, true)
    }

    fn mark(&self, key: usize, filled: bool) -> impl IntoElement + use<> {
        let state = self.0.clone();
        let say = move |at: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let within = window.content_mask().bounds;
            state.borrow_mut().targets.push(Target { key, at, within, filled });
        };
        canvas(say, |_, _, _, _| {}).absolute().inset_0()
    }

    /// Says what the keyboard is on. The shape goes there while the keyboard is what is being used.
    pub fn set_keyed(&self, key: Option<usize>) {
        self.0.borrow_mut().keyed = key;
    }

    /// Says what is lit, whatever the pointer and the keyboard are on: for a group in which what is
    /// seen lit is what Enter does.
    pub fn tell(&self, key: Option<usize>) {
        let mut state = self.0.borrow_mut();
        (state.told, state.shown) = (Some(key), key);
    }

    /// Whether `key` is to be drawn as what is lit: see [`crate::ground`]. Never, unless the theme is one
    /// of contrast.
    pub fn lit(&self, key: usize, cx: &App) -> bool {
        self.0.borrow().shown == Some(key) && Theme::of(cx).palette.contrast
    }

    /// Wherever it goes next, it is there at once: what is lit is another thing, not the next one.
    pub fn jump(&self) {
        self.0.borrow_mut().jumping = true;
    }

    /// The keyboard is no longer on `key`, if that is where it was.
    pub(crate) fn unkey(&self, key: usize) {
        let mut state = self.0.borrow_mut();
        if state.keyed == Some(key) {
            state.keyed = None;
        }
    }

    /// Where a target was drawn last, in the window.
    pub fn bounds(&self, key: usize) -> Option<Bounds<Pixels>> {
        self.0.borrow().targets.iter().find(|target| target.key == key).map(|target| target.at)
    }

    /// The nearest to `key` in the line above it, or `under` it, for a group that is several lines.
    pub fn beside(&self, key: usize, under: bool) -> Option<usize> {
        self.0.borrow().beside(key, under)
    }

    /// Which target is under a point of the window.
    pub fn at(&self, p: Point<Pixels>) -> Option<usize> {
        self.0.borrow().under(p)
    }

    /// Lays `group` over the shape.
    pub fn under(&self, look: Look, group: impl IntoElement) -> impl IntoElement {
        Layer { state: self.0.clone(), look, group: group.into_any_element() }
    }
}

struct Layer {
    state: Rc<RefCell<State>>,
    look: Look,
    group: AnyElement,
}

impl Element for Layer {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.group.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.state.borrow_mut().targets.clear();
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.group.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Nothing lights up under something being dragged: where it can be dropped does.
        let pointed = hitbox.is_hovered(window) && !cx.has_active_drag();
        let mut state = self.state.borrow_mut();
        let over = (pointed && !state.outside).then(|| window.mouse_position());
        let mut goal = state.goal(over, window.last_input_was_keyboard());
        let next = std::mem::replace(&mut state.shown, goal);
        if self.look.contrast && next != goal {
            // The words come first: they are laid out for it in the next frame, and it is under them then.
            goal = next;
            window.request_animation_frame();
        }
        let motion = !cx.reduce_motion() && !self.look.contrast;
        if state.step(goal, cx.background_executor().now(), motion) {
            window.request_animation_frame();
        }
        self.paint_shape(&state, bounds, window);
        drop(state);

        self.group.paint(window, cx);
        self.listen(hitbox, window);
    }
}

impl Layer {
    fn paint_shape(&self, state: &State, bounds: Bounds<Pixels>, window: &mut Window) {
        let [left, top, right, bottom] = state.at.map(|edge| px(edge.position));
        let shape = Bounds::from_corners(point(left, top), point(right, bottom));
        // A row half scrolled away takes its line and its highlight with it.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.paint_layer(|window| {
                if let Some(color) = self.look.hairline {
                    let line = window.pixel_snap(px(1.0)).max(px(1.0) / window.scale_factor());
                    // Nor over the first of those in sight, nor against one with a fill of its own.
                    let filled = |key: usize| state.targets.iter().any(|target| target.key == key && target.filled);
                    let lined = |row: &&Target| row.key > 0 && row.at.top() > row.within.top() && !row.filled && !filled(row.key - 1);
                    for row in state.targets.iter().filter(lined).map(|target| target.at) {
                        let near = row.top() >= shape.top() - line && row.top() <= shape.bottom() + line;
                        let left = if near { 1.0 - state.alpha } else { 1.0 };
                        window.paint_quad(fill(Bounds::new(row.origin, size(row.size.width, line)), color.opacity(left)));
                    }
                }
                if state.alpha > 0.0 {
                    let wash = if state.pressed { self.look.pressed } else { self.look.wash };
                    let mut quad = fill(shape, wash.opacity(state.alpha));
                    if let Some(edge) = self.look.edge {
                        quad = quad.border_widths(px(2.0)).border_color(edge.opacity(state.alpha));
                    }
                    let on = state.on.and_then(|(on, _)| state.targets.iter().find(|target| target.key == on));
                    let within = on.map(|target| ContentMask { bounds: target.within });
                    window.with_content_mask(within, |window| {
                        window.paint_quad(quad.corner_radii(self.look.radius));
                        if let Some(color) = self.look.mark.filter(|_| !self.look.contrast) {
                            let at = point(shape.left(), shape.center().y - MARK.height / 2.0);
                            window.paint_quad(fill(window.pixel_snap_bounds(Bounds::new(at, MARK)), color.opacity(state.alpha)).corner_radii(MARK.width / 2.0));
                        }
                    });
                }
            });
        });
    }

    /// The pointer reaching another target is what starts it; within one, nothing is drawn again.
    fn listen(&self, hitbox: &Hitbox, window: &mut Window) {
        let view = window.current_view();
        let (state, hit) = (self.state.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            let mut state = state.borrow_mut();
            state.outside = false;
            let next = if hit.is_hovered(window) { state.under(event.position) } else { state.told.flatten() };
            let on = if state.left.is_some() { None } else { state.on.map(|(key, _)| key) };
            if phase.bubble() && next != on {
                cx.notify(view);
            }
        });
        let state = self.state.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            state.borrow_mut().outside = true;
            if phase.bubble() && state.borrow().on.is_some() {
                cx.notify(view);
            }
        });
        let (state, hit) = (self.state.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            let mut state = state.borrow_mut();
            if phase.capture() && event.button == MouseButton::Left && hit.is_hovered(window) && state.under(event.position).is_some() {
                state.pressed = true;
                cx.notify(view);
            }
        });
        let state = self.state.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.capture() && std::mem::take(&mut state.borrow_mut().pressed) {
                cx.notify(view);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn list(rows: usize) -> State {
        let row = |key: usize| {
            let at = Bounds::new(point(px(0.0), px(key as f32 * 56.0)), size(px(300.0), px(56.0)));
            Target { key, at, within: at, filled: false }
        };
        State { targets: (0..rows).map(row).collect(), ..State::default() }
    }

    fn run(state: &mut State, goal: Option<usize>, now: &mut Instant, frames: usize) -> usize {
        (0..frames)
            .take_while(|_| {
                *now += Duration::from_millis(5);
                state.step(goal, *now, true)
            })
            .count()
    }

    fn top(state: &State) -> f32 {
        state.at[1].position
    }

    /// It lands exactly, within a fifth of a second, and then asks for nothing more.
    #[test]
    fn it_arrives_and_rests() {
        let (mut state, mut now) = (list(8), Instant::now());
        run(&mut state, Some(0), &mut now, 100);
        assert!(run(&mut state, Some(6), &mut now, 100) < 40);
        assert_eq!((top(&state), state.alpha), (6.0 * 56.0, 1.0));
        assert!(run(&mut state, None, &mut now, 200) < 60);
        assert!(state.on.is_none() && !state.step(None, now, true));
    }

    /// However fast the pointer goes, the shape touches the row it is on by the next frame, and
    /// never passes it.
    #[test]
    fn it_never_trails_by_more_than_a_row() {
        let (mut state, mut now) = (list(40), Instant::now());
        run(&mut state, Some(0), &mut now, 100);
        for row in (0..40).step_by(3) {
            run(&mut state, Some(row), &mut now, 2);
            let behind = row as f32 * 56.0 - top(&state);
            assert!((0.0..=56.0).contains(&behind), "{behind} behind at {row}");
        }
    }

    #[test]
    fn turning_back_is_immediate() {
        let (mut state, mut now) = (list(8), Instant::now());
        run(&mut state, Some(0), &mut now, 100);
        run(&mut state, Some(1), &mut now, 5);
        let at = top(&state);
        run(&mut state, Some(0), &mut now, 1);
        assert!(at > 0.0 && top(&state) < at);
    }

    /// A list that scrolls under a still pointer carries the shape, with no chase.
    #[test]
    fn it_travels_with_what_it_is_on() {
        let (mut state, mut now) = (list(8), Instant::now());
        run(&mut state, Some(2), &mut now, 100);
        for row in &mut state.targets {
            row.at.origin.y -= px(20.0);
        }
        assert!(!state.step(Some(2), now, true));
        assert_eq!(top(&state), 2.0 * 56.0 - 20.0);
    }

    /// Up and down go by where things are and not by their order.
    #[test]
    fn the_line_above_and_the_one_under() {
        let chip = |(key, left, top): (usize, f32, f32)| {
            let at = Bounds::new(point(px(left), px(top)), size(px(80.0), px(32.0)));
            Target { key, at, within: at, filled: false }
        };
        let targets = [(0, 0.0, 0.0), (1, 84.0, 0.0), (2, 168.0, 0.0), (3, 0.0, 36.0), (4, 84.0, 36.0), (5, 0.0, 100.0)].map(chip).into();
        let state = State { targets, ..State::default() };
        assert_eq!([0, 1, 2, 4, 5].map(|key| state.beside(key, true)), [Some(3), Some(4), Some(4), Some(5), None]);
        assert_eq!([1, 4, 5].map(|key| state.beside(key, false)), [None, Some(1), Some(3)]);
    }

    #[test]
    fn without_motion_it_is_simply_there() {
        let (mut state, now) = (list(8), Instant::now());
        for goal in [Some(1), Some(7), None] {
            assert!(!state.step(goal, now, false));
        }
        assert_eq!(state.alpha, 0.0);
    }
}
