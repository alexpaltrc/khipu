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

//! Everything that is pressed: one button with several looks.
//!
//! A button always has a name, which Narrator reads and an icon shows as its tooltip; the keys of
//! its action follow in brackets. Its colours melt with springs, its icon sinks under the finger
//! and springs back, and none of that moves anything around it: the box, its edge and the ring of
//! the keyboard are laid over one another, not beside.
//!
//! In a group with a [`Glide`] the group's highlight is the button's, and it draws none of its own.

use gpui::{
    Action, App, ClickEvent, CursorStyle, ElementId, Entity, FocusHandle, Hsla, IntoElement, MouseButton, MouseUpEvent, Pixels, RenderOnce, Role,
    SharedString, Toggled, Window, div, prelude::*, px,
};

use crate::glide::Glide;
use crate::glyph;
use crate::ground::{self, turned};
use crate::icon::Icon;
use crate::keys::{focus_ring, is_keyed, shortcut};
use crate::label::{Face, Ink, Label};
use crate::metrics::{GAP, RADIUS, ROW_GAP, TIGHT, WIDE, control_height, grown};
use crate::motion::{ARRIVE, BOUNCE, LEAVE, Spring, span};
use crate::theme::{Palette, Theme, mix};
use crate::tip::Tip;
use crate::voice;

/// How much smaller an icon is drawn while it is held: 14 in place of 16.
const SINK: f32 = 0.125;
/// The push an icon gets when it is let go, and when it turns on.
const PULSE: f32 = -30.0;
const POP: f32 = -75.0;
/// How small an icon is as it goes or comes, by when the one is gone, and from when the other shows.
const SMALL: f32 = 0.55;
const GOES: f32 = 0.55;
const COMES: f32 = 0.35;
/// How high a token is: one line of text and a little air.
const TOKEN: Pixels = px(24.0);
/// Round an icon that is alone.
const ICON_PAD: Pixels = px(8.0);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Standard,
    Accent,
    Subtle,
    Danger,
    Token,
    Icon(&'static str),
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    name: SharedString,
    kind: Kind,
    leading: Option<Icon>,
    trailing: Option<Icon>,
    on: Option<bool>,
    tip: Option<SharedString>,
    action: Option<Box<dyn Action>>,
    disabled: bool,
    glide: Option<(Glide, usize)>,
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
    /// Whether what it opens is open.
    expanded: Option<bool>,
    /// Shown in place of the name, along the whole width: the face of a drop-down.
    value: Option<SharedString>,
    /// How much of its words is out of its icon, and how wide they may be.
    words: Option<(f32, Pixels)>,
    round: bool,
    erases: bool,
    offers: bool,
    /// As wide as where it is, with its words in the middle.
    fills: bool,
    /// Whether its icon gives way to the next one, instead of being replaced.
    turning: bool,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: Kind::Standard,
            leading: None,
            trailing: None,
            on: None,
            tip: None,
            action: None,
            disabled: false,
            glide: None,
            focus: None,
            on_click: None,
            expanded: None,
            value: None,
            words: None,
            round: false,
            erases: false,
            offers: false,
            fills: false,
            turning: false,
        }
    }

    /// Only an icon. Its name is its tooltip.
    pub fn icon(id: impl Into<ElementId>, glyph: &'static str, name: impl Into<SharedString>) -> Self {
        Self::new(id, name).kind(Kind::Icon(glyph))
    }

    fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// The one thing to do here. One to a page.
    pub fn accent(self) -> Self {
        self.kind(Kind::Accent)
    }

    /// No box until the pointer is on it.
    pub fn subtle(self) -> Self {
        self.kind(Kind::Subtle)
    }

    /// Erases something.
    pub fn danger(self) -> Self {
        self.kind(Kind::Danger)
    }

    /// Something that was chosen and can be let go of, small enough to go inside a field.
    pub fn token(self) -> Self {
        self.kind(Kind::Token).round().trailing(Icon::new(glyph::CLOSE).size(px(8.0)))
    }

    /// How wide a token is with this much of its name.
    pub fn token_width(name: Pixels, cx: &App) -> Pixels {
        let pad = if name > px(0.0) { ROW_GAP + GAP } else { ICON_PAD + TIGHT };
        pad * 2.0 + grown(px(16.0 + 8.0), cx) + name
    }

    pub fn token_height(cx: &App) -> Pixels {
        Face::BODY.around(TOKEN, cx)
    }

    /// With round ends, inside something that has them.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// For an icon that erases something: it turns red under the pointer.
    pub fn erases(mut self) -> Self {
        self.erases = true;
        self
    }

    /// What a message offers to do about what it says: its words stand out from the message's.
    pub fn offers(mut self) -> Self {
        self.offers = true;
        self
    }

    /// For an icon that says which of several things is on: when it is another, the one there was goes
    /// as the new one comes.
    pub fn turning(mut self) -> Self {
        self.turning = true;
        self
    }

    pub fn leading(mut self, icon: Icon) -> Self {
        self.leading = Some(icon);
        self
    }

    pub fn trailing(mut self, icon: Icon) -> Self {
        self.trailing = Some(icon);
        self
    }

    /// Makes it one that stays on. An icon takes the accent while it is, and pops as it turns on.
    pub fn toggled(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }

    /// A tooltip for a button with words, or a longer one than the name of an icon.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    /// What it runs, unless [`Self::on_click`] says otherwise. Its keys show in the tooltip.
    pub fn action(mut self, action: impl Action) -> Self {
        self.action = Some(Box::new(action));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shares the highlight of its group, in which it is `key`.
    pub fn glide(mut self, glide: &Glide, key: usize) -> Self {
        self.glide = Some((glide.clone(), key));
        self
    }

    /// The view's own handle, to send the keyboard here.
    pub fn focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    pub(crate) fn id(&self) -> &ElementId {
        &self.id
    }

    pub(crate) fn name(&self) -> &SharedString {
        &self.name
    }

    /// For one with a leading icon, its words come out of it: at 0 there is only the icon, and at 1
    /// they are all there, or as many as fit in `most`.
    pub fn words(mut self, share: f32, most: Pixels) -> Self {
        self.words = Some((share, most));
        self
    }

    /// Says that it opens something, and whether that is open. [`crate::Flyout`] says it by itself.
    pub fn expanded(mut self, open: bool) -> Self {
        self.expanded = Some(open);
        self
    }

    /// As wide as where it is, with its words in the middle.
    pub(crate) fn filling(mut self) -> Self {
        self.fills = true;
        self
    }

    /// How wide it has to be for all of its words.
    pub(crate) fn least(&self, window: &Window, cx: &App) -> Pixels {
        self.face().measure(self.name.clone(), Pixels::MAX, window, cx).width + WIDE * 2.0
    }

    fn face(&self) -> Face {
        if self.kind == Kind::Accent || self.offers { Face::STRONG } else { Face::BODY }
    }

    pub(crate) fn value(mut self, value: SharedString) -> Self {
        self.value = Some(value);
        self
    }
}

/// What a button remembers between frames.
struct Control {
    focus: FocusHandle,
    over: bool,
    on: Option<bool>,
    hover: Spring,
    /// 1 while held. Below 0 it is springing back.
    press: Spring,
    tip: Tip,
    turn: Turn,
}

/// An icon giving way to another.
struct Turn {
    now: Option<&'static str>,
    /// The one that goes, and how much of it there was.
    before: Option<(&'static str, f32)>,
    share: Spring,
}

impl Turn {
    /// Each icon to draw, with how large it is and how much of it there is.
    fn frame(&mut self, glyph: &'static str, window: &Window, cx: &App) -> Vec<(&'static str, f32, f32)> {
        if let Some(was) = self.now.replace(glyph).filter(|was| *was != glyph) {
            self.before = Some((was, span(self.share.value(), COMES, 1.0)));
            self.share.jump(0.0);
            self.share.to(1.0, BOUNCE);
        }
        let share = self.share.frame(window, cx);
        if self.share.at_rest() {
            self.before = None;
        }
        let gone = span(share, 0.0, GOES).powi(2);
        let before = self.before.filter(|_| gone < 1.0).map(|(glyph, there)| (glyph, 1.0 - (1.0 - SMALL) * gone, there * (1.0 - gone)));
        before.into_iter().chain([(glyph, SMALL + (1.0 - SMALL) * share, span(share, COMES, 1.0))]).collect()
    }
}

impl Control {
    fn new(cx: &App) -> Self {
        Self { focus: cx.focus_handle(), over: false, on: None, hover: Spring::phase(0.0), press: Spring::phase(0.0), tip: Tip::default(), turn: Turn { now: None, before: None, share: Spring::phase(1.0) } }
    }
}

/// The colours of a button in one moment.
struct Paint {
    fill: Option<Hsla>,
    edge: Option<Hsla>,
    ink: Ink,
}

impl Kind {
    fn paint(self, p: &Palette, hover: f32, press: f32, disabled: bool, on: bool) -> Paint {
        let melt = |rest: Hsla, over: Hsla, held: Hsla| Some(mix(mix(rest, over, hover), held, press));
        let ink = match self {
            _ if disabled => Ink::Disabled,
            Self::Accent => Ink::OnAccent,
            Self::Danger => Ink::Danger,
            Self::Icon(_) if on => Ink::Accent,
            Self::Token => Ink::Accent,
            Self::Standard | Self::Subtle | Self::Icon(_) => Ink::Text,
        };
        let (fill, edge) = match self {
            Self::Accent if !disabled => {
                let toward = |share: f32| if p.contrast { p.accent_fill } else { mix(p.accent_fill, p.window, share) };
                (melt(p.accent_fill, toward(0.1), toward(0.2)), None)
            }
            Self::Token if p.contrast => (Some(p.paper), Some(p.accent)),
            Self::Token => (melt(p.pill(), p.pill().alpha(p.pill().a * 1.5), p.pill().alpha(p.pill().a * 2.0)), None),
            Self::Standard | Self::Danger | Self::Accent if disabled => (Some(p.control_pressed), Some(if p.contrast { p.disabled } else { p.hairline })),
            Self::Standard | Self::Danger | Self::Accent => (melt(p.control, p.control_hover, p.control_pressed), Some(p.line_strong)),
            Self::Subtle | Self::Icon(_) if !disabled && !p.contrast => (melt(p.selected_hover.alpha(0.0), p.selected_hover, p.hover), None),
            Self::Subtle | Self::Icon(_) => (None, None),
        };
        Paint { fill, edge, ink }
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let face = self.face();
        let control = window.use_keyed_state(self.id.clone(), cx, |_, cx| Control::new(cx));
        let is_icon = matches!(self.kind, Kind::Icon(_));
        let keys = self.action.as_deref().and_then(|action| shortcut(action, cx));
        let tip = self.tip.or_else(|| (is_icon || keys.is_some()).then(|| self.name.clone()));
        let on = self.on.unwrap_or_default();
        let enabled = !self.disabled;

        let (focus, hover, press, layer, icons) = control.update(cx, |control, cx| {
            if let Some(handle) = &self.focus {
                control.focus = handle.clone();
            }
            if control.on.replace(on).is_some_and(|was| !was) && on {
                control.press.kick(POP, BOUNCE);
            }
            // Behind another window, a tooltip that nobody can send away would stay.
            let keyed = is_keyed(&control.focus, window) && window.is_window_active();
            control.hover.to(f32::from(control.over && enabled), if control.over { ARRIVE } else { LEAVE });
            // Turned off while it was held, nobody will say that it was let go.
            if !enabled && control.press.target() != 0.0 {
                control.press.to(0.0, LEAVE);
            }
            let (hover, press) = (control.hover.frame(window, cx), control.press.frame(window, cx));
            control.tip.want(tip.is_some() && (control.over || keyed), |control: &mut Control| &mut control.tip, cx);
            let layer = tip.map(|tip| control.tip.layer(&tip, keys.as_ref(), window, cx));
            let icons = match self.kind {
                Kind::Icon(glyph) if self.turning => control.turn.frame(glyph, window, cx),
                Kind::Icon(glyph) => vec![(glyph, 1.0, 1.0)],
                _ => Vec::new(),
            };
            (control.focus.clone().tab_stop(enabled), hover, press, layer, icons)
        });
        let keyed = is_keyed(&focus, window);
        if let Some((glide, key)) = &self.glide {
            // In a contrast theme the keyboard has its ring, and the colour of what is pointed at is the pointer's.
            if keyed && !p.contrast { glide.set_keyed(Some(*key)) } else { glide.unkey(*key) }
        }

        let own = self.glide.is_none();
        // There or not, and never halfway: that would be a colour the user did not choose.
        let over = p.contrast && enabled && self.glide.as_ref().map_or(hover >= 0.5, |(glide, key)| glide.lit(*key, cx));
        let height = if self.kind == Kind::Token { Self::token_height(cx) } else { control_height(cx) };
        let radius = if self.round { height / 2.0 } else { RADIUS };
        let ring = keyed.then(|| focus_ring(radius, cx));
        let main = self.kind == Kind::Accent;
        let build = || {
            let edge = p.accent_fill;
            let p = Theme::of(cx).palette;
            let paint = if over { Paint { fill: Some(p.window), edge: main.then_some(edge), ink: Ink::Text } } else { self.kind.paint(&p, hover.clamp(0.0, 1.0), press.clamp(0.0, 1.0), self.disabled, on) };
            let boxed = matches!(self.kind, Kind::Standard | Kind::Danger) && enabled;
            let ink = paint.ink.color(cx);
            let ink = match () {
                () if self.erases && enabled => p.melt(ink, p.danger, hover),
                () if self.offers && enabled => p.accent_text,
                () => ink,
            };
            let ink = if boxed { p.on_control(ink) } else { ink };
            // In a contrast theme, what is in the box is in the only ink that can be read there.
            let inside = |icon: Icon| if boxed && p.contrast { icon.plain() } else { icon };
            let surface = own.then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .when_some(paint.fill, |el, fill| el.bg(fill))
                    .when_some(paint.edge, |el, edge| if over { el.border_2() } else { el.border_1() }.border_color(edge))
            });
            let target = self.glide.filter(|_| enabled).map(|(glide, key)| glide.target(key));
            let button = div().relative().flex().flex_none().items_center().justify_center().gap(GAP).children(surface).children(target);
            let button = match self.kind {
                Kind::Icon(_) => button.size(control_height(cx)).children(icons.into_iter().map(|(glyph, large, there)| {
                    let icon = Icon::new(glyph).drawn(large * (1.0 - SINK * press));
                    div().absolute().inset_0().flex().items_center().justify_center().opacity(there).child(icon)
                })),
                kind => {
                    let (share, most) = self.words.unwrap_or((1.0, Pixels::MAX));
                    // As an icon alone, it has the margin of one.
                    let pad = if matches!(kind, Kind::Subtle | Kind::Token) { ROW_GAP } else { WIDE };
                    let pad = ICON_PAD + (pad - ICON_PAD) * share;
                    // With no words, there are still the two sides of where they were.
                    let least = if kind == Kind::Token { TIGHT } else { px(0.0) };
                    button
                        .h(height)
                        .px(pad)
                        .when(self.fills, |el| el.w_full())
                        .gap(least + (GAP - least) * share)
                        .children(self.leading.map(inside))
                        .map(|el| match &self.value {
                            Some(value) => el.w_full().child(div().flex_1().min_w_0().child(Label::new(value.clone()).silent().truncate())),
                            None => {
                                let label = Label::new(self.name.clone()).silent().face(face);
                                if self.words.is_none() {
                                    return el.child(label);
                                }
                                let whole = face.measure(self.name.clone(), Pixels::MAX, window, cx).width.min(most);
                                let label = div().flex().w(whole).child(label.truncate());
                                el.child(div().flex_none().w(window.pixel_snap(whole * share)).overflow_x_hidden().opacity(span(share, 0.3, 1.0)).child(label))
                            }
                        })
                        .children(self.trailing.map(inside))
                }
            };
            let (run, action) = (self.on_click, self.action);
            let role = if self.value.is_some() { Role::ComboBox } else { Role::Button };
            button
                .id(self.id)
                .key_context("Button")
                .role(role)
                .aria_label(self.name)
                .when_some(voice::explained(cx), |el, about| el.aria_description(about))
                .when_some(self.value, |el, value| el.aria_value(value))
                .when_some(self.expanded, |el, open| el.aria_expanded(open))
                .aria_disabled(self.disabled)
                .when_some(self.on, |el, on| el.aria_toggled(if on { Toggled::True } else { Toggled::False }))
                .when_some(keys, |el, keys| el.aria_keyshortcuts(keys))
                .text_color(ink)
                .children(ring)
                .children(layer)
                .on_hover({
                    let control = control.clone();
                    move |over, _, cx| {
                        control.update(cx, |control, cx| {
                            control.over = *over;
                            cx.notify();
                        })
                    }
                })
                .when(enabled, |el| {
                    let (held, let_go, dropped) = (control.clone(), control.clone(), control.clone());
                    let release = |control: Entity<Control>| {
                        move |_: &MouseUpEvent, _: &mut Window, cx: &mut App| {
                            control.update(cx, |control, cx| {
                                if control.press.target() != 0.0 {
                                    control.press.to(0.0, BOUNCE);
                                    cx.notify();
                                }
                            })
                        }
                    };
                    el.track_focus(&focus)
                        .cursor(CursorStyle::PointingHand)
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            held.update(cx, |control, cx| {
                                control.press.to(1.0, LEAVE);
                                control.tip.dismiss(cx);
                                cx.notify();
                            })
                        })
                        .on_mouse_up(MouseButton::Left, release(let_go))
                        .on_mouse_up_out(MouseButton::Left, release(dropped))
                        .on_click(move |event, window, cx| {
                            control.update(cx, |control, cx| {
                                control.press.kick(PULSE, BOUNCE);
                                control.tip.dismiss(cx);
                                cx.notify();
                            });
                            match (&run, &action) {
                                (Some(run), _) => run(event, window, cx),
                                (None, Some(action)) => window.dispatch_action(action.boxed_clone(), cx),
                                (None, None) => {}
                            }
                        })
                })
        };
        if main { turned(over, build) } else { ground::on(over, build) }
    }
}
