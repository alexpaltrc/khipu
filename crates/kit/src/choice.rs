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

//! One among several: [`Select`] when there are many or their names are long, [`Segmented`] when all
//! of them fit in sight, and [`Chip`] for each of those a field offers while it is written in.
//!
//! The first two are a single stop for Tab, and the arrows go from one choice to the next without
//! opening anything; the chips are none, since the keyboard stays in their field. What is chosen
//! belongs to the view: these say what was asked for, and draw what they are told.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, ElementId, FocusHandle, IntoElement, Pixels, RenderOnce, Role, SharedString, Toggled, Window, canvas, div, fill, prelude::*, px,
};

use crate::button::Button;
use crate::glide::{Glide, Look};
use crate::glyph;
use crate::ground::{on, turned};
use crate::icon::Icon;
use crate::keys::{Down, First, Last, Left, Right, Up, focus_ring, is_keyed};
use crate::label::{Face, Ink, Label};
use crate::menu::Item;
use crate::metrics::{GAP, RADIUS, WIDE, control_height};
use crate::motion::{ARRIVE, GLIDE, LEAVE, Spring};
use crate::popover::{Flyout, Place};
use crate::theme::Theme;
use crate::voice;

type OnChange = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

type OnPick = Box<dyn Fn(&(), &mut Window, &mut App)>;

/// One of several things to choose from that go one after another and on to the next line. It is lit by
/// the [`Glide`] of its group, in which it is `key`.
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    name: SharedString,
    glide: Glide,
    key: usize,
    icon: Option<Icon>,
    detail: Option<SharedString>,
    boxed: bool,
    lit: bool,
    chosen: bool,
    off: bool,
    /// What Narrator says of it that is only seen.
    said: Option<SharedString>,
    on_pick: Option<OnPick>,
}

impl Chip {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, glide: &Glide, key: usize) -> Self {
        Self { id: id.into(), name: name.into(), glide: glide.clone(), key, icon: None, detail: None, boxed: true, lit: false, chosen: false, off: false, said: None, on_pick: None }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Small and after the name, such as how many there are.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// No box: it does something instead of being chosen.
    pub fn plain(mut self) -> Self {
        self.boxed = false;
        self
    }

    /// What Enter takes.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// The one there is already. `said` is what Narrator says for the accent.
    pub fn chosen(mut self, said: impl Into<SharedString>) -> Self {
        (self.chosen, self.said) = (true, Some(said.into()));
        self
    }

    /// What it stands for is switched off, and it can be picked all the same. `said` is what Narrator
    /// says for the pale ink.
    pub fn off(mut self, said: impl Into<SharedString>) -> Self {
        let said = said.into();
        self.said = Some(self.said.map_or(said.clone(), |before| format!("{before}, {said}").into()));
        self.off = true;
        self
    }

    pub fn on_pick(mut self, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let lit = self.lit;
        on(self.glide.lit(self.key, cx), || {
            let p = Theme::of(cx).palette;
            let ink = if self.off {
                Ink::Disabled
            } else if self.boxed {
                Ink::Text
            } else {
                Ink::Secondary
            };
            let icon = if self.chosen {
                Ink::Accent
            } else if self.off {
                Ink::Disabled
            } else {
                Ink::Secondary
            };
            let edge = if self.chosen { p.accent } else { p.line_strong };
            let about: Vec<_> = self.detail.iter().chain(&self.said).map(SharedString::to_string).collect();
            div()
                .relative()
                .flex_none()
                .max_w_full()
                .h(control_height(cx))
                .px(WIDE)
                .flex()
                .items_center()
                .gap(GAP)
                .rounded(RADIUS)
                .when(self.boxed, |el| el.border_1().border_color(edge))
                .child(self.glide.target(self.key))
                .children(self.icon.map(|drawn| drawn.ink(icon)))
                .child(div().min_w_0().child(Label::new(self.name.clone()).silent().ink(ink).truncate()))
                .children(self.detail.clone().map(|detail| Label::caption(detail).silent().ink(Ink::Tertiary)))
                .id(self.id)
                .role(Role::ListBoxOption)
                .aria_label(self.name)
                .when(!about.is_empty(), |el| el.aria_description(about.join(", ")))
                .aria_selected(lit)
                .when(lit, |el| el.aria_active_descendant())
                .cursor(CursorStyle::PointingHand)
                .when_some(self.on_pick, |el, run| el.on_click(move |_, window, cx| run(&(), window, cx)))
        })
    }
}

/// A box, as wide as what it is in, that says what is chosen, and opens the rest as wide as itself.
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    name: SharedString,
    options: Vec<SharedString>,
    chosen: Option<usize>,
    on_change: Option<OnChange>,
}

impl Select {
    /// `name` is what Narrator calls it; a label beside it says it to everyone else.
    pub fn new<T: Into<SharedString>>(id: impl Into<ElementId>, name: impl Into<SharedString>, options: impl IntoIterator<Item = T>, chosen: Option<usize>) -> Self {
        let options = options.into_iter().map(Into::into).collect();
        Self { id: id.into(), name: name.into(), options, chosen, on_change: None }
    }

    pub fn on_change(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Select {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (chosen, count) = (self.chosen, self.options.len());
        let value = chosen.and_then(|chosen| self.options.get(chosen)).cloned().unwrap_or_default();
        let chevron = Icon::new(glyph::CHEVRON_DOWN).size(px(12.0)).ink(Ink::Secondary);
        let face = Button::new(self.id, self.name).value(value).trailing(chevron);
        let change = self.on_change;

        // The arrows on the closed box, as Windows does it.
        let step = |by: isize| {
            let change = change.clone();
            move |window: &mut Window, cx: &mut App| {
                let to = chosen.map_or(Some(0), |chosen| chosen.checked_add_signed(by)).filter(|to| *to < count);
                if let (Some(change), Some(to)) = (&change, to) {
                    change(&to, window, cx);
                }
            }
        };
        let (up, down) = (step(-1), step(1));
        let picked = change.clone();
        let options = self.options;
        let list = Flyout::new(face).place(Place::below().as_wide()).menu(move |menu, _, _| {
            let items = options.into_iter().enumerate().map(|(i, option)| {
                let change = picked.clone();
                Item::new(option).checked(chosen == Some(i)).on_pick(move |_, window, cx| {
                    if let Some(change) = change.as_ref().filter(|_| chosen != Some(i)) {
                        change(&i, window, cx);
                    }
                })
            });
            menu.choices().items(items).scrolling(px(320.0)).start(chosen)
        });
        div()
            .key_context("Select")
            .w_full()
            .on_action(move |_: &Up, window, cx| up(window, cx))
            .on_action(move |_: &Down, window, cx| down(window, cx))
            .child(list)
    }
}

/// Inside the edge of the track, whose line is one more.
const INSET: Pixels = px(1.0);
const SEGMENT: Pixels = px(28.0);
const CHOSEN_RADIUS: Pixels = px(3.0);

/// All of them side by side in one track, with the mark sliding to the chosen one.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    name: SharedString,
    options: Vec<SharedString>,
    chosen: Option<usize>,
    codes: usize,
    on_change: Option<OnChange>,
}

impl Segmented {
    /// None of them may be the chosen one.
    pub fn new<T: Into<SharedString>>(id: impl Into<ElementId>, name: impl Into<SharedString>, options: impl IntoIterator<Item = T>, chosen: Option<usize>) -> Self {
        let options = options.into_iter().map(Into::into).collect();
        Self { id: id.into(), name: name.into(), options, chosen, codes: 0, on_change: None }
    }

    /// The first ones are something to type.
    pub fn codes(mut self, first: usize) -> Self {
        self.codes = first;
        self
    }

    pub fn on_change(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

/// The mark, between the places of two segments.
struct Mark {
    on: Option<usize>,
    left: Spring,
    right: Spring,
    shown: Spring,
    /// Where each segment is in the window. Said again in every frame.
    places: Vec<Bounds<Pixels>>,
}

impl Mark {
    fn new(shown: bool) -> Self {
        Self { on: None, left: Spring::length(0.0), right: Spring::length(0.0), shown: Spring::phase(f32::from(shown)), places: Vec::new() }
    }

    /// Goes to where the chosen one is. The edge that leads is the faster, so it stretches on its
    /// way. When it is the page that moves, or it does not `glide`, the mark is already there.
    fn follow(&mut self, chosen: Option<usize>, track: Bounds<Pixels>, glide: bool) {
        self.shown.to(f32::from(chosen.is_some()), if chosen.is_some() { ARRIVE } else { LEAVE });
        let Some((on, place)) = chosen.and_then(|on| Some((on, *self.places.get(on)?))) else {
            self.on = None;
            return;
        };
        // From the start of the track, so that it does not notice when the page moves.
        let (left, right) = ((place.left() - track.left()).into(), (place.right() - track.left()).into());
        let moved = self.on.replace(on);
        let resting = self.left.at_rest() && self.right.at_rest();
        if moved.is_none() || (moved == Some(on) && resting) || !glide {
            self.left.jump(left);
            self.right.jump(right);
        } else {
            let ahead = left > self.left.value();
            self.left.to(left, if ahead { ARRIVE } else { GLIDE });
            self.right.to(right, if ahead { GLIDE } else { ARRIVE });
        }
    }
}

struct Choices {
    focus: FocusHandle,
    glide: Glide,
    mark: Rc<RefCell<Mark>>,
    inks: Vec<Spring>,
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let (chosen, count) = (self.chosen.filter(|chosen| *chosen < self.options.len()), self.options.len());
        let state = window.use_keyed_state((self.id.clone(), "choices"), cx, |_, cx| Choices {
            focus: cx.focus_handle(),
            glide: Glide::default(),
            mark: Rc::new(RefCell::new(Mark::new(chosen.is_some()))),
            inks: Vec::new(),
        });
        let (focus, glide, mark, inks) = state.update(cx, |state, cx| {
            let mut inks = Vec::with_capacity(count);
            for i in 0..count {
                let share = f32::from(chosen == Some(i));
                if i == state.inks.len() {
                    state.inks.push(Spring::phase(share));
                }
                if p.contrast { state.inks[i].jump(share) } else { state.inks[i].to(share, ARRIVE) }
                inks.push(state.inks[i].frame(window, cx));
            }
            (state.focus.clone().tab_stop(true), state.glide.clone(), state.mark.clone(), inks)
        });
        let change = self.on_change;
        let go = |to: fn(Option<usize>, usize) -> usize| {
            let change = change.clone();
            move |window: &mut Window, cx: &mut App| {
                let to = to(chosen, count);
                if let Some(change) = change.as_ref().filter(|_| to < count && chosen != Some(to)) {
                    change(&to, window, cx);
                }
            }
        };
        let back = |on: Option<usize>, count: usize| on.map_or(0, |on| (on + count - 1) % count);
        let on = |on: Option<usize>, count: usize| on.map_or(0, |on| (on + 1) % count);
        let (left, up, right, down) = (go(back), go(back), go(on), go(on));
        let (first, last) = (go(|_, _| 0), go(|_, count| count.saturating_sub(1)));

        let (fill_chosen, ink_chosen) = p.selection();
        let ink_chosen = ink_chosen.unwrap_or(p.text);
        let sliding = mark.clone();
        let slide = canvas(
            |_, _, _| (),
            move |track: Bounds<Pixels>, _, window, cx| {
                let mut mark = sliding.borrow_mut();
                // In a contrast theme the words change with it, and could not be read halfway.
                mark.follow(chosen, track, !p.contrast);
                let (left, right, shown) = (mark.left.frame(window, cx), mark.right.frame(window, cx), mark.shown.frame(window, cx).clamp(0.0, 1.0));
                if shown > 0.0 && right > left {
                    let mut at = track;
                    at.origin.x = window.pixel_snap(track.left() + px(left));
                    at.size.width = window.pixel_snap(px(right - left));
                    let quad = fill(at, fill_chosen.opacity(shown)).corner_radii(CHOSEN_RADIUS);
                    window.paint_quad(quad.border_widths(px(1.0)).border_color(p.accent.opacity(shown)));
                }
            },
        );
        let measured = mark.clone();
        // Before any segment says where it is.
        let clear = canvas(move |_, _, _| measured.borrow_mut().places.clear(), |_, _, _, _| {}).absolute().size_0();

        let segments = self.options.into_iter().enumerate().map(|(i, option)| {
            let here = chosen == Some(i);
            let say = mark.clone();
            let measure = canvas(move |at, _, _| say.borrow_mut().places.push(at), |_, _, _, _| {});
            let words = if i < self.codes { Label::code(option.clone()) } else { Label::new(option.clone()) }.silent();
            let change = change.clone();
            // The one that is chosen has the pair already: this takes it the other way round.
            let over = !here && glide.lit(i, cx);
            turned(over, || {
                div()
                    .relative()
                    .h(Face::BODY.around(SEGMENT, cx))
                    .min_w(SEGMENT)
                    .px(WIDE)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(if over { p.accent_fill } else { p.melt(p.on_control(p.secondary), ink_chosen, inks[i]) })
                    .child(measure.absolute().inset_0())
                    .children((!here).then(|| glide.target(i)))
                    // Body letters with no width, and their height, so that something to type stands on
                    // the line of the words beside it.
                    .child(div().min_w_0().h(Face::BODY.line_height(cx)).flex().items_baseline().child(Label::new("\u{200B}").silent()).child(words.truncate()))
                    .id(i)
                    .role(Role::RadioButton)
                    .aria_label(option)
                    .aria_toggled(if here { Toggled::True } else { Toggled::False })
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    // The keyboard is on the whole, and Narrator on what is chosen.
                    .when(here, |el| el.aria_active_descendant())
                    .on_click(move |_, window, cx| {
                        if let Some(change) = change.as_ref().filter(|_| !here) {
                            change(&i, window, cx);
                        }
                    })
            })
        });
        let look = Look { radius: CHOSEN_RADIUS, ..Look::controls(&p) };
        let look = if p.contrast { Look { wash: p.on_accent, pressed: p.on_accent, edge: Some(p.accent_fill), ..look } } else { look };
        let row = div().relative().min_w_0().flex().gap(px(2.0)).child(clear).child(slide.absolute().inset_0()).children(segments);
        div()
            .id(self.id)
            .key_context("Choices")
            .role(Role::RadioGroup)
            .aria_label(self.name)
            .when_some(voice::explained(cx), |el, about| el.aria_description(about))
            .track_focus(&focus)
            .on_action(move |_: &Left, window, cx| left(window, cx))
            .on_action(move |_: &Up, window, cx| up(window, cx))
            .on_action(move |_: &Right, window, cx| right(window, cx))
            .on_action(move |_: &Down, window, cx| down(window, cx))
            .on_action(move |_: &First, window, cx| first(window, cx))
            .on_action(move |_: &Last, window, cx| last(window, cx))
            .flex()
            .flex_none()
            .self_start()
            .max_w_full()
            .h(control_height(cx))
            .p(INSET)
            .rounded(RADIUS)
            .bg(p.control)
            .border_1()
            .border_color(p.line_strong)
            .relative()
            .children(is_keyed(&focus, window).then(|| div().absolute().inset(px(-1.0)).child(focus_ring(RADIUS, cx))))
            .child(glide.under(look, row))
    }
}
