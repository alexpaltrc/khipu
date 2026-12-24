//! The highlight that glides: one shape for a whole surface, travelling under whatever the pointer
//! or the keyboard is on. The list, the menus and the buttons at the top all use this one.
//!
//! What can be highlighted says where it is as it is laid out ([`Glide::target`]); the surface that
//! holds them ([`Glide::under`]) paints the shape beneath them all. Each edge of the shape is its
//! own spring with the app's constants (`src/ui/glide.rs`), so it stretches between things of
//! different sizes, takes a new course mid-flight without a stop, and never trails by more than the
//! thing it is heading for. What moves under it (a list being scrolled) carries it along.
//!
//! It asks for a frame only while something is still moving.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    IntoElement, LayoutId, MouseExitEvent, MouseMoveEvent, Pixels, Styled, Window, canvas, fill, outline, point, px,
};

/// How quickly it closes the distance: about a tenth of a second to arrive.
const OMEGA: f32 = 40.0;
const FADE_IN: f32 = 0.10;
const FADE_OUT: f32 = 0.16;
/// The pointer crossing a gap between two things does not start a fade.
const LINGER: f32 = 0.07;
/// Nearly gone, it lands on the next thing instead of crossing the window to it.
const LAND_BELOW: f32 = 0.35;
/// What counts as gone by when it sets off, so the first picture already shows it moving.
const FIRST: f32 = 1.0 / 120.0;

/// One step of a critically damped spring, `x` being the distance left to go.
fn chase(x: f32, v: f32, reach: f32, dt: f32) -> (f32, f32) {
    // Turning back is immediate: speed away from the target is dropped, not worked off.
    let limit = -OMEGA * x;
    let v = v.clamp(limit.min(0.0), limit.max(0.0));
    let decay = (-OMEGA * dt).exp();
    let b = v + OMEGA * x;
    let (mut nx, mut nv) = ((x + b * dt) * decay, (v - OMEGA * b * dt) * decay);
    if nx.abs() > reach {
        nx = reach.copysign(nx);
        nv = -OMEGA * nx;
    }
    (nx, nv)
}

type Edges = [f32; 4];

fn edges(b: Bounds<Pixels>) -> Edges {
    [b.left(), b.top(), b.right(), b.bottom()].map(f32::from)
}

#[derive(Default)]
struct State {
    targets: Vec<(usize, Bounds<Pixels>)>,
    /// What the keyboard is on, which the shape goes to while nothing is under the pointer.
    keyed: Option<usize>,
    /// What it is on, and where that was in the last frame.
    on: Option<(usize, Edges)>,
    at: Edges,
    speed: Edges,
    alpha: f32,
    last: Option<Instant>,
    left: Option<Instant>,
}

impl State {
    fn at_point(&self, p: gpui::Point<Pixels>) -> Option<usize> {
        self.targets.iter().find(|(_, b)| b.contains(&p)).map(|(k, _)| *k)
    }

    /// Moves everything on to `now`, towards `goal`. True while it is still moving.
    fn step(&mut self, goal: Option<usize>, now: Instant, motion: bool) -> bool {
        let dt = self.last.map_or(FIRST, |last| now.duration_since(last).as_secs_f32().min(0.05));
        // What it is on has moved: go with it before anything else.
        if let Some((key, was)) = self.on
            && let Some(is) = self.targets.iter().find(|(k, _)| *k == key).map(|(_, b)| edges(*b))
        {
            for i in 0..4 {
                self.at[i] += is[i] - was[i];
            }
            self.on = Some((key, is));
        }
        let goal = goal.and_then(|g| self.targets.iter().find(|(k, _)| *k == g)).map(|(k, b)| (*k, edges(*b)));
        let moving = if let Some((key, to)) = goal {
            self.left = None;
            self.on = Some((key, to));
            if !motion || self.alpha < LAND_BELOW {
                self.at = to;
                self.speed = Edges::default();
            }
            let size = [to[2] - to[0], to[3] - to[1]];
            let mut far = false;
            for i in 0..4 {
                let (x, v) = chase(self.at[i] - to[i], self.speed[i], size[i % 2], dt);
                let done = x.abs() < 0.05 && v.abs() < 2.0;
                self.at[i] = if done { to[i] } else { to[i] + x };
                self.speed[i] = if done { 0.0 } else { v };
                far |= !done;
            }
            self.alpha = if motion { (self.alpha + dt / FADE_IN).min(1.0) } else { 1.0 };
            far || self.alpha < 1.0
        } else if self.alpha > 0.0 {
            let left = *self.left.get_or_insert(now);
            if !motion {
                self.alpha = 0.0;
            } else if now.duration_since(left).as_secs_f32() > LINGER {
                self.alpha = (self.alpha - dt / FADE_OUT).max(0.0);
            }
            if self.alpha == 0.0 {
                self.on = None;
            }
            self.alpha > 0.0
        } else {
            self.on = None;
            false
        };
        self.last = moving.then_some(now);
        moving
    }
}

#[derive(Clone, Default)]
pub struct Glide(Rc<RefCell<State>>);

/// How the shape, and the hairlines between rows, are drawn.
#[derive(Clone, Copy)]
pub struct Look {
    pub wash: Hsla,
    pub radius: f32,
    /// A hairline above every target but the first, giving way to the shape as it passes.
    pub hairline: Option<Hsla>,
    /// An outline in place of the wash: in a contrast theme, colours are never mixed.
    pub ring: Option<Hsla>,
}

impl Glide {
    /// Marks its parent, which must be `relative()`, as somewhere the shape can go.
    pub fn target(&self, key: usize) -> impl IntoElement + use<> {
        let state = self.0.clone();
        canvas(move |bounds, _, _| state.borrow_mut().targets.push((key, bounds)), |_, _, _, _| {}).absolute().inset_0()
    }

    pub fn set_key(&self, key: Option<usize>) {
        self.0.borrow_mut().keyed = key;
    }

    /// What is under a point of the window.
    pub fn at(&self, p: gpui::Point<Pixels>) -> Option<usize> {
        self.0.borrow().at_point(p)
    }

    /// Lays `child` over the shape.
    pub fn under(&self, look: Look, child: impl IntoElement) -> Layer {
        Layer { state: self.0.clone(), look, child: child.into_any_element() }
    }
}

pub struct Layer {
    state: Rc<RefCell<State>>,
    look: Look,
    child: AnyElement,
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
        (self.child.request_layout(window, cx), ())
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
        self.child.prepaint(window, cx);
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
        let motion = !cx.reduce_motion();
        let pointer = window.mouse_position();
        // The pointer of a capture is a posted message, not a pointer that is really there.
        let over = hitbox.is_hovered(window) && (cfg!(any(test, feature = "preview")) || window.is_window_hovered());
        let mut state = self.state.borrow_mut();
        let goal = if over { state.at_point(pointer) } else if window.last_input_was_keyboard() { state.keyed } else { None };
        if state.step(goal, Instant::now(), motion) {
            window.request_animation_frame();
        }
        let shape = Bounds::from_corners(
            window.pixel_snap_point(point(px(state.at[0]), px(state.at[1]))),
            window.pixel_snap_point(point(px(state.at[2]), px(state.at[3]))),
        );
        let alpha = state.alpha;
        // A row half scrolled away takes its line and its highlight with it.
        window.with_content_mask(Some(ContentMask { bounds }), |window| window.paint_layer(|window| {
            if let Some(color) = self.look.hairline {
                let line = window.pixel_snap(px(1.0)).max(px(1.0) / window.scale_factor());
                for (key, row) in &state.targets {
                    let near = row.top() >= shape.top() - px(1.0) && row.top() <= shape.bottom() + px(1.0);
                    if *key > 0 {
                        let left = if near { 1.0 - alpha } else { 1.0 };
                        let rule = Bounds::new(row.origin, gpui::size(row.size.width, line));
                        window.paint_quad(fill(rule, color.opacity(left)));
                    }
                }
            }
            if alpha > 0.0 {
                let quad = match self.look.ring {
                    Some(color) => outline(shape, color.opacity(alpha), BorderStyle::Solid).border_widths(px(2.0)),
                    None => fill(shape, self.look.wash.opacity(alpha)),
                };
                window.paint_quad(quad.corner_radii(px(self.look.radius)));
            }
        }));
        drop(state);

        self.child.paint(window, cx);

        // The pointer reaching another target is what starts it; within one, nothing is redrawn.
        let view = window.current_view();
        let state = self.state.clone();
        let hit = hitbox.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                let state = state.borrow();
                let over = hit.is_hovered(window).then(|| state.at_point(event.position)).flatten();
                let on = if state.left.is_some() { None } else { state.on.map(|(k, _)| k) };
                if over != on {
                    cx.notify(view);
                }
            }
        });
        let state = self.state.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
            if phase.bubble() && state.borrow().on.is_some() {
                cx.notify(view);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;
    use std::time::Duration;

    fn row(i: usize) -> (usize, Bounds<Pixels>) {
        (i, Bounds::new(point(px(0.0), px(68.0 * i as f32)), size(px(900.0), px(68.0))))
    }

    /// It arrives, stops exactly on the row, and then asks for nothing more.
    #[test]
    fn it_settles_on_the_row_and_rests() {
        let mut s = State { targets: (0..4).map(row).collect(), ..Default::default() };
        let start = Instant::now();
        s.step(Some(0), start, true);
        let mut frames = 0;
        while s.step(Some(3), start + Duration::from_millis(5 * (frames + 1)), true) {
            frames += 1;
            assert!(frames < 200, "still moving after a second");
        }
        assert_eq!(s.at, edges(row(3).1));
        assert!(s.alpha == 1.0 && s.last.is_none());
    }

    /// Sent back halfway, it never goes on past the point where it was told to turn.
    #[test]
    fn turning_back_is_immediate() {
        let mut s = State { targets: (0..4).map(row).collect(), ..Default::default() };
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        s.step(Some(0), start, true);
        for i in 1..30 {
            s.step(Some(0), at(i * 5), true);
        }
        for i in 30..36 {
            s.step(Some(1), at(i * 5), true);
        }
        let turned = s.at[1];
        assert!(turned > 5.0 && turned < 68.0);
        for i in 36..60 {
            s.step(Some(0), at(i * 5), true);
            assert!(s.at[1] <= turned);
        }
    }

    /// A list scrolled under it takes it along in the same frame.
    #[test]
    fn it_travels_with_what_it_is_on() {
        let mut s = State { targets: (0..4).map(row).collect(), ..Default::default() };
        let start = Instant::now();
        for i in 0..60 {
            s.step(Some(2), start + Duration::from_millis(i * 5), true);
        }
        s.targets = (0..4).map(row).map(|(k, b)| (k, Bounds::new(point(px(0.0), b.top() - px(40.0)), b.size))).collect();
        s.step(Some(2), start + Duration::from_millis(301), true);
        assert_eq!(s.at[1], 68.0 * 2.0 - 40.0);
    }
}
