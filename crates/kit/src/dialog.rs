//! A dialog: a card over the dimmed window, which keeps the keyboard until it closes.
//!
//! The view keeps a [`Modal`] with what the dialog is about, and draws a [`Dialog`] while there is
//! one. It arrives in order: the card rises, then what it says, then what can be done; it leaves
//! faster and all together. Its title and its buttons stay put, and what does not fit between them
//! scrolls.
//!
//! Esc and a press outside do the same, and nothing at all if the dialog does not say what that is.
//! Enter does the main thing, unless the keyboard is on a button. The title bar stays above it, so
//! the window can always be moved, put away and closed.

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Hsla, IntoElement, MouseButton, ParentElement, Pixels, Point, RenderOnce, Role, ScrollHandle, SharedString, Window,
    anchored, black, canvas, deferred, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, size,
};

use crate::button::Button;
use crate::frame::BAR;
use crate::keys::{Accept, Dismiss, Trap};
use crate::label::{Face, Ink, Label};
use crate::metrics::{CONTROL, GAP, RADIUS_LARGE, SECTION_GAP, TIGHT};
use crate::motion::{Presence, span};
use crate::scroll::Scrolling;
use crate::theme::{Theme, faint};
use crate::voice::{self, Words};

/// Below menus, which can open from it.
const LAYER: usize = 20;
const PAD: Pixels = px(24.0);
/// Between the card and the edge of the window.
const CLEAR: Pixels = px(36.0);
/// How far in from its edge the body of a dialog melts.
const FADE: Pixels = px(48.0);
const DIM: f32 = 100.0 / 255.0;
const RISE: Pixels = px(14.0);

/// Whether a dialog is open, and what it is about.
pub struct Modal<T> {
    presence: Presence<T>,
    trap: Option<Trap>,
    scroll: ScrollHandle,
}

impl<T> Default for Modal<T> {
    fn default() -> Self {
        Self { presence: Presence::default(), trap: None, scroll: ScrollHandle::new() }
    }
}

impl<T> Modal<T> {
    /// Opens it and takes the keyboard, or changes what an open one is about.
    pub fn open(&mut self, content: T, window: &mut Window, cx: &mut App) {
        if !self.is_open() {
            self.trap = Some(Trap::new(window, cx));
            self.scroll = ScrollHandle::new();
        }
        self.presence.show(content);
    }

    /// Closes it, and gives the keyboard back if it is still in it.
    pub fn close(&mut self, window: &mut Window, cx: &mut App) {
        if !self.is_open() {
            return;
        }
        self.presence.hide();
        if let Some(trap) = self.trap.as_ref().filter(|trap| trap.handle().contains_focused(window, cx)) {
            trap.release(window, cx);
        }
    }

    pub fn is_open(&self) -> bool {
        self.presence.is_shown()
    }

    /// What it is about, on its way out included.
    pub fn content(&self) -> Option<&T> {
        self.presence.content()
    }

    /// What to draw in this frame. `None` when there is nothing left of it.
    pub fn frame(&mut self, window: &Window, cx: &App) -> Option<(&T, Stage)> {
        let open = self.is_open();
        let (content, phase) = self.presence.frame(window, cx)?;
        Some((content, Stage { phase, open, trap: self.trap.clone()?, scroll: self.scroll.clone() }))
    }
}

/// How far a dialog has got, for [`Dialog::new`].
#[derive(Clone)]
pub struct Stage {
    phase: f32,
    open: bool,
    trap: Trap,
    scroll: ScrollHandle,
}

type Run = Box<dyn Fn(&(), &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    title: SharedString,
    stage: Stage,
    face: Face,
    about: Option<SharedString>,
    header: Vec<AnyElement>,
    width: Pixels,
    rise: Pixels,
    fading: bool,
    body: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    over: Vec<AnyElement>,
    on_accept: Option<Run>,
    on_dismiss: Option<Run>,
}

impl Dialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, stage: Stage) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            stage,
            face: Face::STRONG,
            about: None,
            header: Vec::new(),
            width: px(400.0),
            rise: RISE,
            fading: false,
            body: Vec::new(),
            actions: Vec::new(),
            over: Vec::new(),
            on_accept: None,
            on_dismiss: None,
        }
    }

    /// How large the title is.
    pub fn heading(mut self, face: Face) -> Self {
        self.face = face;
        self
    }

    /// Quietly, under the title.
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// Something level with the title, at the other end.
    pub fn header(mut self, element: impl IntoElement) -> Self {
        self.header.push(element.into_any_element());
        self
    }

    /// As wide as this if the window is. 400 unless told otherwise.
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    /// How far below its place it starts.
    pub fn rise(mut self, from: Pixels) -> Self {
        self.rise = from;
        self
    }

    /// What there is to scroll to melts into the card at that edge, instead of being cut.
    pub fn fading(mut self) -> Self {
        self.fading = true;
        self
    }

    /// A button at the foot, in the order they are read. The main one goes first.
    pub fn action(mut self, button: Button) -> Self {
        self.actions.push(button.into_any_element());
        self
    }

    /// Something over the whole card, wherever the page is scrolled to: a message at its foot. Tab
    /// reaches it like the rest, and the pointer goes through what it leaves free.
    pub fn over(mut self, element: impl IntoElement) -> Self {
        self.over.push(element.into_any_element());
        self
    }

    /// What Enter does.
    pub fn on_accept(mut self, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_accept = Some(Box::new(f));
        self
    }

    /// What Esc and a press outside do.
    pub fn on_dismiss(mut self, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(f));
        self
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let Stage { phase, open, trap, scroll } = self.stage;
        let view = window.viewport_size();
        // The card is there almost at once, so that the page is never read through it.
        let part = |from: f32, to: f32| if open { span(phase, from, to) } else { span(phase, 0.3, 0.8) };

        let said = Words::default();
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(TIGHT)
            // Level with what is at the other end.
            .when(!self.header.is_empty(), |el| el.min_h(CONTROL).justify_center())
            .child(Label::new(self.title.clone()).silent().face(self.face).wrap())
            .children(self.about.map(|about| voice::read(&said, Label::new(about).ink(Ink::Secondary).wrap())));
        let header = div().flex_none().flex().items_start().gap(GAP).opacity(part(0.15, 0.7)).child(words);
        let header = header.when(!self.header.is_empty(), |el| el.child(div().flex_none().flex().gap(TIGHT).children(self.header)));
        // The bar goes in the margin of the card, not over what it scrolls.
        let edges = (self.fading && !p.contrast).then(|| edges(&scroll, p.card));
        let body = (!self.body.is_empty()).then(|| {
            let page = div().px(PAD).flex().flex_col().children(self.body);
            let page = Scrolling::new("body", &scroll).child(voice::read(&said, page));
            div().relative().flex().flex_col().min_h_0().mx(-PAD).opacity(part(0.25, 0.85)).child(page).children(edges)
        });
        let actions = (!self.actions.is_empty())
            .then(|| div().flex_none().pt(px(8.0)).flex().justify_end().gap(GAP).opacity(part(0.5, 1.0)).children(self.actions));

        let dismiss = std::rc::Rc::new(self.on_dismiss);
        let outside = dismiss.clone();
        let accept = self.on_accept;
        let card = trap
            .around(div())
            .key_context("Dialog")
            .on_action(move |_: &Dismiss, window, cx| {
                if let Some(dismiss) = dismiss.as_ref().as_ref().filter(|_| open) {
                    dismiss(&(), window, cx);
                }
            })
            .on_action(move |_: &Accept, window, cx| {
                if let Some(accept) = accept.as_ref().filter(|_| open) {
                    accept(&(), window, cx);
                }
            })
            .relative()
            .top(window.pixel_snap(self.rise * (1.0 - phase)))
            .w(self.width.min(view.width - (PAD + CLEAR) * 2.0))
            .max_h(view.height - CLEAR * 2.0)
            .p(PAD)
            .flex()
            .flex_col()
            .gap(SECTION_GAP)
            .rounded(RADIUS_LARGE)
            .bg(p.card)
            .border_1()
            .border_color(p.hairline)
            // Only under a card that is all there: it would be seen through any other.
            .shadow(faint(p.dialog_shadow(), span(phase, 0.3, 0.8)))
            .text_color(p.text)
            .opacity(span(phase, 0.0, 0.3))
            .occlude()
            .child(header)
            .children(body)
            .children(actions)
            .children(self.over.into_iter().map(|over| cover().child(over)))
            // On its way out it answers nothing.
            .when(!open, |el| el.child(cover().occlude()))
            .id(self.id)
            .role(Role::Dialog)
            .aria_label(self.title)
            // Read as it opens, after its title.
            .a11y_synthetic_children(move |b| {
                if let Some(said) = said.whole() {
                    b.parent_node().set_description(said);
                }
            });

        let behind = cover().top(BAR).when(open, |el| {
            el.occlude().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.prevent_default();
                if let Some(dismiss) = outside.as_ref() {
                    dismiss(&(), window, cx);
                }
            })
        });
        let whole = div()
            .w(view.width)
            .h(view.height)
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(cover().bg(black().opacity(DIM * phase)))
            .child(behind)
            .child(card);
        deferred(anchored().position(Point::default()).child(whole)).priority(LAYER)
    }
}

/// The card over each edge that has something beyond it, melting in as the first of it goes out of
/// sight.
fn edges(scroll: &ScrollHandle, card: Hsla) -> impl IntoElement + use<> {
    let scroll = scroll.clone();
    let paint = move |area: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        let above = -scroll.offset().y;
        let below = scroll.max_offset().y - above;
        let size = size(area.size.width, FADE.min(area.size.height / 2.0));
        for (beyond, at, angle) in [(above, area.origin, 180.0), (below, point(area.left(), area.bottom() - size.height), 0.0)] {
            let there = linear_color_stop(card.opacity((beyond / (FADE / 4.0)).clamp(0.0, 1.0)), 0.0);
            window.paint_quad(fill(Bounds::new(at, size), linear_gradient(angle, there, linear_color_stop(card.opacity(0.0), 1.0))));
        }
    };
    canvas(|_, _, _| {}, paint).absolute().top_0().bottom_0().left(PAD).right(PAD)
}

fn cover() -> Div {
    div().absolute().inset_0()
}
