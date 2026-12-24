//! The tooltip: the name of a control and its keys, under it.
//!
//! It comes after a moment under the pointer, or under the keyboard, and at once when another one
//! has just left, so going along a bar reads every name without waiting again. Pressing the control
//! sends it away until the pointer or the keyboard has been elsewhere.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Anchor, App, Bounds, Context, Global, Instant, Pixels, SharedString, Task, Window, anchored, canvas, deferred, div, point, prelude::*, px};

use crate::label::{Ink, Label};
use crate::metrics::{GAP, RADIUS};
use crate::motion::Presence;
use crate::theme::Theme;

const WAIT: Duration = Duration::from_millis(500);
/// How long after one tooltip has gone the next still comes at once.
const FOLLOWING: Duration = Duration::from_millis(250);
const WIDEST: Pixels = px(320.0);
const RISE: f32 = 4.0;
/// Above menus and dialogs.
const LAYER: usize = 100;

/// When a tooltip was last seen, in any window.
struct LastSeen(Instant);

impl Global for LastSeen {}

#[derive(Default)]
pub(crate) struct Tip {
    /// Something is on the control.
    wanted: bool,
    /// The control was pressed, and nothing has left it since.
    dismissed: bool,
    waiting: Option<Task<()>>,
    presence: Presence<()>,
    /// Where the control was drawn last.
    at: Rc<Cell<Bounds<Pixels>>>,
}

impl Tip {
    /// Says whether the pointer or the keyboard is on the control. `tip` finds this in its owner.
    pub fn want<T: 'static>(&mut self, wanted: bool, tip: fn(&mut T) -> &mut Tip, cx: &mut Context<T>) {
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted;
        self.dismissed &= wanted;
        self.waiting = None;
        if !wanted {
            self.leave(cx);
        } else if !self.dismissed {
            let now = cx.background_executor().now();
            if cx.try_global::<LastSeen>().is_some_and(|seen| now.duration_since(seen.0) < FOLLOWING) {
                self.presence.show(());
                return;
            }
            self.waiting = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WAIT).await;
                // The control may have gone in the meantime, and its tooltip with it.
                let _ = this.update(cx, |this, cx| {
                    tip(this).presence.show(());
                    cx.notify();
                });
            }));
        }
    }

    pub fn dismiss(&mut self, cx: &mut App) {
        (self.dismissed, self.waiting) = (true, None);
        self.leave(cx);
    }

    fn leave(&mut self, cx: &mut App) {
        if self.presence.is_shown() {
            self.presence.hide();
            let now = cx.background_executor().now();
            cx.set_global(LastSeen(now));
        }
    }

    /// What to lay inside the control, which must be `relative()`.
    pub fn layer(&mut self, name: &SharedString, keys: Option<&SharedString>, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let seen = self.presence.frame(window, cx).map(|(_, phase)| phase);
        let (at, theme) = (self.at.clone(), Theme::of(cx));
        let measure = canvas(move |bounds, _, _| at.set(bounds), |_, _, _, _| {}).absolute().inset_0();
        let bubble = seen.map(|phase| {
            let p = theme.palette;
            let words = div()
                .flex()
                .items_baseline()
                .child(Label::caption(name.clone()).wrap())
                .when_some(keys, |el, keys| el.child(Label::caption(format!(" ({keys})")).ink(Ink::Secondary)));
            let bubble = div()
                .max_w(WIDEST)
                .px(GAP)
                .py(px(5.0))
                .rounded(RADIUS)
                .bg(p.card)
                .border_1()
                .border_color(p.hairline)
                .shadow(p.tip_shadow())
                .text_color(p.text)
                .opacity(phase)
                .child(words);
            let place = anchored()
                .attach(self.at.get(), Anchor::BottomCenter)
                .anchor(Anchor::TopCenter)
                .offset(point(px(0.0), px(6.0 - RISE * (1.0 - phase))))
                .snap_to_window_with_margin(GAP);
            deferred(place.child(bubble)).priority(LAYER)
        });
        div().absolute().inset_0().child(measure).children(bubble)
    }
}
