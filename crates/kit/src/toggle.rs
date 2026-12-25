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

//! What is on or off: [`Switch`], pressed by itself, and [`Tick`], the box drawn in a row that is
//! pressed whole.
//!
//! Both only show what they are told. The knob leans towards the pointer and stretches towards
//! where it will go while it is held; the tick is drawn in one stroke, as a hand would.

use gpui::{
    App, Bounds, CursorStyle, ElementId, FocusHandle, IntoElement, MouseButton, PathBuilder, Pixels, RenderOnce, Role, SharedString, Toggled, Window, canvas,
    div, fill, point, prelude::*, px, size,
};

use crate::keys::{focus_ring, is_keyed};
use crate::metrics::{CHECKBOX, RADIUS};
use crate::motion::{ARRIVE, GLIDE, LEAVE, SETTLE, STRETCH, Spring, span};
use crate::theme::{Palette, Theme};
use crate::voice;

const WIDTH: f32 = 40.0;
const HEIGHT: f32 = 20.0;
/// How far the knob stretches while it is held.
const LEAN: f32 = 3.0;

type OnChange = Box<dyn Fn(&bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    name: SharedString,
    on: bool,
    on_change: Option<OnChange>,
}

struct Knob {
    focus: FocusHandle,
    over: bool,
    on: Spring,
    grown: Spring,
    held: Spring,
}

impl Switch {
    /// `name` is what Narrator calls it; the row it is in says it to everyone else.
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool) -> Self {
        Self { id: id.into(), name: name.into(), on, on_change: None }
    }

    /// Told what it should become.
    pub fn on_change(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let on = self.on;
        let state = window.use_keyed_state((self.id.clone(), "knob"), cx, |_, cx| Knob {
            focus: cx.focus_handle(),
            over: false,
            on: Spring::phase(f32::from(on)),
            grown: Spring::phase(0.0),
            held: Spring::phase(0.0),
        });
        let (focus, share, grown, held) = state.update(cx, |knob, cx| {
            knob.on.to(f32::from(on), SETTLE);
            knob.grown.to(f32::from(knob.over), if knob.over { ARRIVE } else { LEAVE });
            (knob.focus.clone().tab_stop(true), knob.on.frame(window, cx), knob.grown.frame(window, cx), knob.held.frame(window, cx))
        });
        let ring = is_keyed(&focus, window).then(|| focus_ring(px(HEIGHT / 2.0), cx));
        let hold = |to: f32| {
            let state = state.clone();
            move |cx: &mut App| {
                state.update(cx, |knob, cx| {
                    if knob.held.target() != to {
                        knob.held.to(to, if to > 0.0 { GLIDE } else { STRETCH });
                        cx.notify();
                    }
                })
            }
        };
        let (down, up, out) = (hold(1.0), hold(0.0), hold(0.0));
        let hover = state.clone();
        div()
            .relative()
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .child(canvas(|_, _, _| (), move |at, _, window, _| paint_switch(&p, at, on, [share, grown, held], window)).absolute().inset_0())
            .children(ring)
            .id(self.id)
            .role(Role::Switch)
            .aria_label(self.name)
            .when_some(voice::explained(cx), |el, about| el.aria_description(about))
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .track_focus(&focus)
            .cursor(CursorStyle::PointingHand)
            .on_hover(move |over, _, cx| {
                hover.update(cx, |knob, cx| {
                    knob.over = *over;
                    cx.notify();
                })
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| down(cx))
            .on_mouse_up(MouseButton::Left, move |_, _, cx| up(cx))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| out(cx))
            .when_some(self.on_change, |el, change| el.on_click(move |_, window, cx| change(&!on, window, cx)))
    }
}

fn paint_switch(p: &Palette, track: Bounds<Pixels>, on: bool, [share, grown, held]: [f32; 3], window: &mut Window) {
    let ink = share.clamp(0.0, 1.0);
    let body = fill(track, p.melt(p.control, p.accent_fill, ink)).corner_radii(px(HEIGHT / 2.0));
    window.paint_quad(body.border_widths(px(1.0)).border_color(p.melt(p.line_strong, p.accent_fill, ink)));

    // Each size it rests at leaves whole device pixels over and under it, or it could not be centred.
    let fit = |radius: f32| HEIGHT / 2.0 - f32::from(window.pixel_snap(px(HEIGHT / 2.0 - radius)));
    let (small, large, larger) = (fit(5.0), fit(6.0), fit(7.0));
    let radius = small + (large - small) * ink + (larger - large) * grown.clamp(0.0, 1.0);
    // Held, it reaches for the other side.
    let reach = LEAN * held.clamp(-0.5, 1.0);
    let (back, ahead) = if on { (reach, 0.0) } else { (0.0, reach) };
    let middle = (HEIGHT / 2.0 + (WIDTH - HEIGHT) * share).clamp(HEIGHT / 2.0 - 1.0, WIDTH - HEIGHT / 2.0 + 1.0);
    let knob = Bounds::new(
        point(track.left() + px(middle - radius - back), track.top() + px(HEIGHT / 2.0 - radius)),
        size(px(radius * 2.0 + back + ahead), px(radius * 2.0)),
    );
    // It turns from one to the other quickly: halfway it would be lost on a track that is halfway.
    window.paint_quad(fill(knob, p.melt(p.on_control(p.secondary), p.on_accent, span(ink, 0.35, 0.65))).corner_radii(px(radius)));
}

/// The box of a row that can be chosen. It answers nothing itself: the row does, and says it.
#[derive(IntoElement)]
pub struct Tick {
    id: ElementId,
    on: bool,
}

impl Tick {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self { id: id.into(), on }
    }
}

struct Stroke {
    fill: Spring,
    drawn: Spring,
}

impl RenderOnce for Tick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let to = f32::from(self.on);
        let state = window.use_keyed_state((self.id, "tick"), cx, |_, _| Stroke { fill: Spring::phase(to), drawn: Spring::phase(to) });
        let (filled, drawn) = state.update(cx, |stroke, cx| {
            stroke.fill.to(to, if self.on { GLIDE } else { LEAVE });
            stroke.drawn.to(to, if self.on { ARRIVE } else { LEAVE });
            (stroke.fill.frame(window, cx).clamp(0.0, 1.0), stroke.drawn.frame(window, cx).clamp(0.0, 1.0))
        });
        let tick = canvas(|_, _, _| (), move |at, _, window, _| paint_tick(at, drawn, p.on_accent, window));
        div()
            .relative()
            .flex_none()
            .size(CHECKBOX)
            .rounded(RADIUS)
            .bg(p.melt(p.control, p.accent_fill, filled))
            .border_1()
            .border_color(p.melt(p.line_strong, p.accent_fill, filled))
            .child(tick.absolute().inset(px(-1.0)))
    }
}

/// The two strokes, up to where the hand is.
fn paint_tick(at: Bounds<Pixels>, drawn: f32, ink: gpui::Hsla, window: &mut Window) {
    const CORNERS: [(f32, f32); 3] = [(0.24, 0.52), (0.42, 0.70), (0.76, 0.31)];
    /// Where the short stroke ends, of the whole length.
    const TURN: f32 = 0.33;
    if drawn <= 0.0 {
        return;
    }
    let along = |from: usize, share: f32| {
        let ((x0, y0), (x1, y1)) = (CORNERS[from], CORNERS[from + 1]);
        at.origin + point(at.size.width * (x0 + (x1 - x0) * share), at.size.height * (y0 + (y1 - y0) * share))
    };
    let mut path = PathBuilder::stroke(px(1.75));
    path.move_to(along(0, 0.0));
    path.line_to(along(0, (drawn / TURN).min(1.0)));
    if drawn > TURN {
        path.line_to(along(1, (drawn - TURN) / (1.0 - TURN)));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}
