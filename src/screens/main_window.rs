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

//! The main window: its frame, the page the model says is in front, the messages and what is over
//! the page.
//!
//! The page is made anew when the kind of screen changes, and the ones that are not in front do not
//! exist. A message is said once, here in the bar at the top or by the island, never by both.
//!
//! The shortcuts are the page's wherever the keyboard is: on the page itself, on the island, on the
//! message at the top or on nothing at all. What reaches the window unanswered from outside the page
//! is taken to it from here. Under a dialog nothing is.
//!
//! **Not here:** opening, placing and closing the window (`crate::shell`), and what any page draws.

use std::cell::Cell;
use std::mem::Discriminant;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyView, App, Context, Entity, FocusHandle, Focusable, RenderImage, SharedString, Subscription, Window, div, img, prelude::*, px};
use khipu_kit::motion::Presence;
use khipu_kit::{CaptionWords, InfoBar, Tone, WindowFrame};

use super::{Khipu, editor, folder, island, keys, library, news, picture, settings, tips, transfer, welcome};
use crate::app::{AppState, BannerKind, View, words};
use crate::install;

const ICON: f32 = 16.0;

/// The screen in front, and the root it draws, where its shortcuts are answered.
struct Page {
    view: AnyView,
    root: FocusHandle,
}

impl Page {
    fn of<V: Render + Focusable>(view: Entity<V>, cx: &App) -> Self {
        Self { root: view.focus_handle(cx), view: view.into() }
    }
}

pub struct MainWindow {
    khipu: Khipu,
    page: Page,
    /// Which screen the page is.
    kind: Discriminant<View>,
    island: AnyView,
    /// Drawn in this order, each over the one before.
    over: [AnyView; 3],
    bar: Presence<(Tone, String)>,
    /// What the title bar says after the name.
    state: Presence<SharedString>,
    /// The title the taskbar has.
    title: String,
    /// The app's icon, at the scale it was drawn for.
    icon: Option<(f32, Arc<RenderImage>)>,
    /// Where the keyboard is on a page that asks for nothing.
    focus: FocusHandle,
    _watching: Subscription,
}

impl MainWindow {
    pub fn new(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let title = title(khipu.model.read(cx));
        window.set_window_title(&title);
        Self {
            page: Self::page(khipu, window, cx),
            kind: std::mem::discriminant(&khipu.model.read(cx).view),
            island: cx.new(|cx| island::Island::new(khipu, window, cx)).into(),
            over: [
                cx.new(|cx| news::News::new(khipu, window, cx)).into(),
                cx.new(|cx| settings::Settings::new(khipu, window, cx)).into(),
                cx.new(|cx| transfer::Transfer::new(khipu, window, cx)).into(),
            ],
            bar: Presence::default(),
            state: state(khipu.model.read(cx)).map_or_else(Presence::default, |state| Presence::of(state.into())),
            title,
            icon: None,
            focus,
            _watching: cx.observe_in(&khipu.model, window, Self::follow),
            khipu: khipu.clone(),
        }
    }

    #[cfg(test)]
    pub fn kind(&self) -> Discriminant<View> {
        self.kind
    }

    /// Puts the keyboard on the page, over it or not.
    #[cfg(test)]
    pub fn enter_page(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.page.root, cx);
    }

    fn page(khipu: &Khipu, window: &mut Window, cx: &mut Context<Self>) -> Page {
        match khipu.model.read(cx).view {
            View::List => Page::of(cx.new(|cx| library::Library::new(khipu, window, cx)), cx),
            View::Edit(_) => Page::of(cx.new(|cx| editor::Editor::new(khipu, window, cx)), cx),
            View::Tips => Page::of(cx.new(|cx| tips::Tips::new(khipu, window, cx)), cx),
            View::Onboarding => Page::of(cx.new(|cx| welcome::Welcome::new(khipu, window, cx)), cx),
            View::FolderOptions(_) => Page::of(cx.new(|cx| folder::Folder::new(khipu, window, cx)), cx),
        }
    }

    fn follow(&mut self, model: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        // Here and not when drawing: down in the taskbar nothing is drawn.
        let title = title(model.read(cx));
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
        let kind = std::mem::discriminant(&model.read(cx).view);
        if self.kind != kind {
            self.kind = kind;
            let dialog = model.read(cx).covered().then(|| window.focused(cx)).flatten();
            // The keyboard is where the new page puts it, or here: never on something of the old one.
            window.focus(&self.focus, cx);
            self.page = Self::page(&self.khipu, window, cx);
            // Nor taken from a dialog the page came under.
            if let Some(dialog) = dialog {
                window.focus(&dialog, cx);
            }
        }
        cx.notify();
    }

    /// Khipu's own icon, drawn for the scale of this screen: one pixel of it to each of the screen's.
    fn icon(&mut self, window: &Window) -> Arc<RenderImage> {
        let scale = window.scale_factor();
        if let Some((_, icon)) = self.icon.as_ref().filter(|(drawn, _)| *drawn == scale) {
            return icon.clone();
        }
        let icon = picture(crate::icons::window((ICON * scale).round() as u32));
        self.icon = Some((scale, icon.clone()));
        icon
    }
}

/// What the title says after Khipu's name: that expansions are paused, and otherwise nothing.
fn state(model: &AppState) -> Option<&'static str> {
    model.paused.then(|| words::text(model, " · En pausa", " · Paused", " · Naka-pause", " · रुका हुआ"))
}

/// What the window is called, in the taskbar too.
fn title(model: &AppState) -> String {
    format!("{}{}", install::app_name(), state(model).unwrap_or_default())
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = self.icon(window);
        let model = self.khipu.model.read(cx);
        let lang = model.settings.lang;
        let words = |es, en, fil, hi| words::in_lang(lang, es, en, fil, hi).into();
        let caption = CaptionWords {
            minimize: words("Minimizar", "Minimize", "I-minimize", "छोटा करें"),
            maximize: words("Maximizar", "Maximize", "I-maximize", "बड़ा करें"),
            restore: words("Restaurar", "Restore", "Ibalik", "पहले जैसा करें"),
            close: model.t().banner_close_tip.into(),
        };
        let close = model.t().banner_close_tip;
        // Under a dialog no key is the page's, even if the keyboard falls back to it.
        let place = match model.view {
            _ if model.covered() => "Dialog",
            View::List => "Library",
            _ => "Page",
        };
        match model.note(false).filter(|_| model.note_in_bar()) {
            Some(note) => {
                let tone = if note.kind == BannerKind::Error { Tone::Error } else { Tone::Info };
                self.bar.show((tone, note.message.to_owned()));
            }
            None => self.bar.hide(),
        }
        match state(model) {
            Some(state) => self.state.show(state.into()),
            None => self.state.hide(),
        }
        let state = self.state.frame(window, cx).map(|(state, share)| (state.clone(), share));
        let bar = self.bar.frame(window, cx).map(|((tone, text), phase)| {
            let (hold, shut) = (self.khipu.clone(), self.khipu.clone());
            InfoBar::new("message", *tone, text.clone(), phase)
                .on_hold(move |over, _, cx| hold.change(cx, |model| model.hold_note(false, *over)))
                .on_close(close, move |_, _, cx| shut.change(cx, |model| model.close_note(false)))
        });
        let frame = WindowFrame::new(install::app_name(), caption).state(state).icon(img(icon).size(px(ICON))).child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .relative()
                .track_focus(&self.focus)
                .children(bar)
                .child(div().flex_1().min_h_0().child(self.page.view.clone()))
                .child(div().absolute().inset_0().child(self.island.clone()))
                .children(self.over.clone()),
        );
        // Round the frame too, which has the keyboard when nothing else does. It always has a context:
        // without any, a shortcut that asks not to be in a dialog is in none.
        let mut window = div().size_full().flex().flex_col().child(frame).key_context(place);
        let taken = Rc::new(Cell::new(false));
        for action in keys::actions() {
            let (page, taken) = (self.page.root.clone(), taken.clone());
            window = window.on_boxed_action(&*action, move |action, window, cx| {
                // The page had it already, from inside or from here, and wanted nothing with it.
                if taken.get() || page.contains_focused(window, cx) {
                    cx.propagate();
                    return;
                }
                taken.set(true);
                page.dispatch_action(action, window, cx);
                taken.set(false);
            });
        }
        window
    }
}
