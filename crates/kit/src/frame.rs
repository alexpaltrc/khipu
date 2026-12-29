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

//! The window: one surface from edge to edge, with a title bar drawn as Windows draws its own.
//!
//! The caption buttons are not buttons of ours: each is a place that tells Windows «this is the
//! maximize button», so the menu of layouts, the double click on the title, the snapping and what
//! each does come from Windows. Like Windows' own, Tab does not stop at them.
//!
//! Mica is behind the whole window, and the page is laid over it once, here. What a screen puts on
//! the page is either transparent or opaque, never a second veil.

use gpui::{
    AccessibleAction, AnyElement, App, FocusHandle, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, Subscription, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowControlArea, div, prelude::*, px, rgb, white,
};

use crate::glyph;
use crate::icon::Icon;
use crate::keys::{NextControl, PreviousControl};
use crate::label::{Face, Label};
use crate::metrics::{GAP, SECTION_GAP};
use crate::theme::Theme;

pub(crate) fn bar(cx: &App) -> Pixels {
    Face::CAPTION.around(px(32.0), cx)
}
const CAPTION_BUTTON: Pixels = px(46.0);
const CAPTION_GLYPH: Pixels = px(10.0);

/// What the caption buttons are called, for Narrator.
#[derive(Clone)]
pub struct CaptionWords {
    pub minimize: SharedString,
    pub maximize: SharedString,
    pub restore: SharedString,
    pub close: SharedString,
}

/// The root of a window. Its children are laid out in a column under the title bar.
#[derive(IntoElement)]
pub struct WindowFrame {
    title: SharedString,
    state: Option<(SharedString, f32)>,
    words: CaptionWords,
    icon: Option<AnyElement>,
    children: Vec<AnyElement>,
}

/// What the window remembers between frames.
struct Frame {
    /// Where the keyboard is when it is on nothing, so that shortcuts always have somewhere to go.
    focus: FocusHandle,
    backdrop: Option<WindowBackgroundAppearance>,
    _lost: Subscription,
}

impl WindowFrame {
    pub fn new(title: impl Into<SharedString>, words: CaptionWords) -> Self {
        Self { title: title.into(), state: None, words, icon: None, children: Vec::new() }
    }

    /// What a window that will hold one is opened with.
    pub fn titlebar(title: impl Into<SharedString>) -> TitlebarOptions {
        TitlebarOptions { title: Some(title.into()), appears_transparent: true, traffic_light_position: None }
    }

    /// The app's icon, 16 px.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// What is said right after the title, as it is, and how much of it is there, from 0 to 1.
    pub fn state(mut self, state: Option<(SharedString, f32)>) -> Self {
        self.state = state;
        self
    }
}

impl ParentElement for WindowFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for WindowFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let frame = window.use_keyed_state("window-frame", cx, |window, cx| {
            let focus = cx.focus_handle();
            if window.focused(cx).is_none() {
                window.focus(&focus, cx);
            }
            // To the nearest thing round what is gone, so that a dialog keeps it when the button it was
            // on is turned off.
            let lost = cx.on_focus_lost(window, |frame: &mut Frame, window, cx| {
                let to = window.focus_lost_restore_target(cx).unwrap_or_else(|| frame.focus.clone());
                window.focus(&to, cx);
            });
            Frame { focus, backdrop: None, _lost: lost }
        });
        let backdrop = theme.backdrop();
        frame.update(cx, |frame, _| {
            if frame.backdrop.replace(backdrop) != Some(backdrop) {
                window.set_background_appearance(backdrop);
            }
        });

        let ink = if window.is_window_active() { theme.palette.text } else { theme.palette.tertiary };
        let name = match &self.state {
            Some((state, _)) => format!("{}{state}", self.title).into(),
            None => self.title.clone(),
        };
        let state = self.state.map(|(state, share)| div().flex_none().opacity(share).child(Label::caption(state)));
        let bar = div()
            .flex_none()
            .h(bar(cx))
            .flex()
            .text_color(ink)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(GAP)
                    .pl(SECTION_GAP)
                    .window_control_area(WindowControlArea::Drag)
                    .children(self.icon)
                    .child(div().flex().min_w_0().child(Label::caption(self.title).truncate()).children(state)),
            )
            .children(caption_buttons(self.words, window, cx));

        Face::BODY
            .on(div(), cx)
            .id("window")
            .role(Role::Window)
            .aria_label(name)
            .track_focus(&frame.read(cx).focus)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.page())
            .text_color(theme.palette.text)
            .child(bar)
            .children(self.children)
    }
}

fn caption_buttons(words: CaptionWords, window: &Window, cx: &App) -> [impl IntoElement + use<>; 3] {
    let p = Theme::of(cx).palette;
    let (glyph, name) = if window.is_maximized() { (glyph::RESTORE, words.restore) } else { (glyph::MAXIMIZE, words.maximize) };
    let red = Hsla::from(rgb(0xC42B1C));
    let (plain, close) = if p.contrast {
        ((p.accent_fill, p.accent_fill, p.on_accent), (p.accent_fill, p.accent_fill, p.on_accent))
    } else {
        ((p.selected_hover, p.hover, p.text), (red, red.opacity(0.9), white()))
    };
    let minimize: fn(&mut Window) = |window| window.minimize_window();
    [
        ("minimize", WindowControlArea::Min, glyph::MINIMIZE, words.minimize, plain, minimize),
        ("maximize", WindowControlArea::Max, glyph, name, plain, |window| window.zoom_window()),
        ("close", WindowControlArea::Close, glyph::CLOSE_WINDOW, words.close, close, |window| window.remove_window()),
    ]
    .map(|(id, area, glyph, name, (over, held, ink), run)| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            // Windows does it for the pointer. Narrator has no pointer.
            .on_a11y_action(AccessibleAction::Click, move |_, window, _| run(window))
            .window_control_area(area)
            .w(CAPTION_BUTTON)
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |el| el.bg(over).text_color(ink))
            .active(move |el| el.bg(held).text_color(ink))
            .child(Icon::new(glyph).size(CAPTION_GLYPH).fixed())
    })
}
