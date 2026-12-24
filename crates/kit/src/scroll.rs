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
//! At rest there is no frame and no timer.

use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Div, ElementId, Entity, Hitbox, HitboxBehavior, Instant, IntoElement, List, ListState,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce, ScrollEvent, ScrollHandle, SpringConfig, StyleRefinement,
    Styled, Task, UniformList, UniformListScrollHandle, Window, canvas, div, fill, point, prelude::*, px, size,
};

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
/// How long the bar stays once nothing moves.
const LINGER: Duration = Duration::from_millis(1000);
const WHEEL: SpringConfig = ARRIVE;

/// What is being scrolled.
#[derive(Clone)]
enum Scroll {
    Area(ScrollHandle),
    Rows(UniformListScrollHandle),
    List(ListState),
}

impl Scroll {
    fn handle<R>(&self, area: impl FnOnce(&ScrollHandle) -> R, list: impl FnOnce(&ListState) -> R) -> R {
        match self {
            Self::Area(handle) => area(handle),
            Self::Rows(handle) => area(&handle.0.borrow().base_handle),
            Self::List(state) => list(state),
        }
    }

    /// How far down it is.
    fn top(&self) -> f32 {
        -f32::from(self.handle(ScrollHandle::offset, ListState::scroll_px_offset_for_scrollbar).y)
    }

    /// How far down it can be.
    fn most(&self) -> f32 {
        self.handle(ScrollHandle::max_offset, ListState::max_offset_for_scrollbar).y.into()
    }

    fn page(&self) -> f32 {
        self.handle(ScrollHandle::bounds, ListState::viewport_bounds).size.height.into()
    }

    fn go(&self, top: f32) {
        let y = px(-top.clamp(0.0, self.most().max(0.0)));
        self.handle(|area| area.set_offset(point(area.offset().x, y)), |list| list.set_offset_from_scrollbar(point(px(0.0), y)));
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
            self.send(from + moved);
        } else {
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

    fn drop_thumb(&mut self) {
        self.held = None;
        if let Scroll::List(list) = &self.scroll {
            list.scrollbar_drag_ended();
        }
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
}

impl Scrolling {
    /// Whatever is put in it. `handle` counts its children.
    pub fn new(id: impl Into<ElementId>, handle: &ScrollHandle) -> Self {
        Self::of(id.into(), Scroll::Area(handle.clone()), Content::Children(Vec::new()))
    }

    /// A list whose rows are all as high as each other.
    pub fn rows(id: impl Into<ElementId>, handle: &UniformListScrollHandle, list: UniformList) -> Self {
        let list = list.track_scroll(handle).flex_grow_1().min_h_0().into_any_element();
        Self::of(id.into(), Scroll::Rows(handle.clone()), Content::List(list))
    }

    /// The list whose state this is.
    pub fn list(id: impl Into<ElementId>, state: &ListState, list: List) -> Self {
        Self::of(id.into(), Scroll::List(state.clone()), Content::List(list.flex_grow_1().min_h_0().into_any_element()))
    }

    fn of(id: ElementId, scroll: Scroll, content: Content) -> Self {
        Self { id, scroll, area: div(), content, always: false }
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
        let bar = window.use_keyed_state((self.id.clone(), "bar"), cx, |_, _| Bar::new(self.scroll.clone()));
        let (shown, wide) = bar.update(cx, |bar, cx| {
            bar.scroll = self.scroll.clone();
            bar.frame(window, cx)
        });
        let shown = if self.always { 1.0 } else { shown };
        let content = match (self.content, &self.scroll) {
            (Content::Children(children), Scroll::Area(handle)) => {
                div().id(self.id).flex_grow_1().min_h_0().overflow_y_scroll().track_scroll(handle).children(children).into_any_element()
            }
            (Content::Children(children), _) => div().children(children).into_any_element(),
            (Content::List(list), _) => list,
        };
        let wheel = bar.clone();
        // First, so that in the way back up it is told last, after whatever scrolls inside.
        let wheel = canvas(|_, _, _| (), move |_, _, window, _| listen_to_wheel(wheel, window)).absolute().size_0();
        let thumb = canvas(
            move |area, window, _| {
                let place = Thumb::place(&self.scroll, area)?;
                let kind = if shown > 0.0 { HitboxBehavior::BlockMouseExceptScroll } else { HitboxBehavior::Normal };
                Some((place, window.insert_hitbox(area, HitboxBehavior::Normal), window.insert_hitbox(place.lane, kind)))
            },
            move |_, placed, window, cx| {
                if let Some((thumb, area, lane)) = placed {
                    thumb.paint(shown, wide, window, cx);
                    thumb.listen(bar, area, lane, window, cx);
                } else {
                    bar.update(cx, |bar, _| bar.last_top = None);
                }
            },
        );
        self.area.relative().flex().flex_col().min_w_0().min_h_0().child(wheel).child(content).child(thumb.absolute().inset_0())
    }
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
                    if let Scroll::List(list) = &bar.scroll {
                        list.scrollbar_drag_started();
                    }
                } else {
                    let page = (bar.scroll.page() - KEPT).max(KEPT).copysign(on_thumb.into());
                    let from = if bar.way.at_rest() { bar.scroll.top() } else { bar.way.target() };
                    bar.send(from + page);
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
                    bar.drop_thumb();
                    bar.over = over;
                    bar.wide.to(f32::from(over), ARRIVE);
                    bar.stir(cx);
                    cx.notify();
                });
            }
        });
    }
}
