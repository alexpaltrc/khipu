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

//! What can be done to a folder, in four icons that come out beside it under the field: its name, the
//! prefix of its triggers, whether they work, and deleting it.
//!
//! They come out of the folder under the pointer, or of the one the arrows are on, when it stays there
//! for a moment; a right click brings them at once. With the keyboard, Tab goes into them from the
//! arrows, and Esc back. What has to be written is asked for by [`super::dialogs`]. Nothing asks before
//! deleting, because the island takes it back.

use std::time::Duration;

use gpui::{AnyElement, App, Context, FocusHandle, Focusable, Subscription, Task, Window, anchored, canvas, deferred, div, point, prelude::*, px};
use khipu_kit::metrics::{RADIUS, control_height};
use khipu_kit::motion::{Presence, span};
use khipu_kit::{Button, Theme, glyph};

use super::Library;
use super::dialogs::Naming;
use super::filter::FLYING;
use crate::app::{AppState, words};
use crate::i18n::fill_count;
use crate::screens::keys;
use crate::yaml::model::MatchEntry;

/// How long a folder is stayed on before they come out: not on the way to another.
const STAY: Duration = Duration::from_millis(180);

pub(super) fn rename(model: &AppState) -> &'static str {
    words::text(model, "Cambiar nombre", "Rename", "Palitan ang pangalan", "नाम बदलें")
}

pub(super) fn prefix(model: &AppState) -> &'static str {
    words::text(model, "Prefijo de carpeta", "Folder prefix", "Prefix ng folder", "फ़ोल्डर उपसर्ग")
}

/// The triggers in a folder that can be switched on and off.
fn triggers(model: &AppState, folder: &str) -> Vec<String> {
    let own = |entry: &MatchEntry| match entry {
        MatchEntry::Simple(one) if model.settings.folder_of(&one.trigger) == Some(folder) => Some(one.trigger.clone()),
        _ => None,
    };
    model.match_file.entries.iter().filter_map(own).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Do {
    Rename,
    Prefix,
    Power,
    Delete,
}

/// The folder they are about, and which of what is offered it is.
#[derive(Clone, PartialEq)]
struct Of {
    folder: String,
    choice: usize,
}

pub(super) struct Bar {
    shown: Presence<Of>,
    coming: Option<(Of, Task<()>)>,
    /// The pointer is on them.
    over: bool,
    within: FocusHandle,
    buttons: [FocusHandle; 4],
    _left: Subscription,
}

impl Bar {
    pub fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        let within = cx.focus_handle();
        Self {
            shown: Presence::default(),
            coming: None,
            over: false,
            _left: cx.on_focus_out(&within, window, |library, _, window, cx| {
                if !library.search.focus_handle(cx).is_focused(window) {
                    library.stop_offering(window, cx);
                }
            }),
            within,
            buttons: std::array::from_fn(|_| cx.focus_handle()),
        }
    }

    /// The one they are out for, while the pointer or the keyboard is on them.
    pub fn held(&self, window: &Window, cx: &App) -> Option<usize> {
        let held = self.over || self.has_keyboard(window, cx);
        self.shown.content().filter(|_| held && self.shown.is_shown()).map(|of| of.choice)
    }

    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.within.contains_focused(window, cx)
    }

    pub fn hide(&mut self) {
        self.shown.hide();
        (self.coming, self.over) = (None, false);
    }
}

impl Library {
    /// The folder that is lit because someone went to it, and not for being the first that was found.
    fn aimed(&self, cx: &Context<Self>) -> Option<Of> {
        let choice = self.filter.lit.filter(|_| self.is_offering(cx) && self.filter.is_aimed())?;
        Some(Of { folder: self.filter.folder(choice)?.to_owned(), choice })
    }

    /// They go with what is lit, and come out if it is a folder that is stayed on.
    pub(super) fn follow_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let aimed = self.aimed(cx);
        let bar = &mut self.filter.bar;
        if bar.shown.is_shown() && bar.shown.content() != aimed.as_ref() {
            bar.shown.hide();
            bar.over = false;
            cx.notify();
        }
        let Some(aimed) = aimed else {
            bar.coming = None;
            return;
        };
        if bar.shown.is_shown() || bar.coming.as_ref().is_some_and(|(of, _)| *of == aimed) {
            return;
        }
        let wait = cx.spawn_in(window, async move |library, cx| {
            cx.background_executor().timer(STAY).await;
            let _ = library.update_in(cx, |library, _, cx| library.show_bar(cx));
        });
        bar.coming = Some((aimed, wait));
    }

    /// Brings them out for the folder that is lit. Returns whether there is one.
    pub(super) fn show_bar(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(aimed) = self.aimed(cx) else { return false };
        let bar = &mut self.filter.bar;
        bar.coming = None;
        if !bar.shown.is_shown() {
            // Out of this one from the start, though they are not all gone from another.
            if bar.shown.content() != Some(&aimed) {
                bar.shown = Presence::default();
            }
            bar.shown.show(aimed);
            cx.notify();
        }
        true
    }

    /// From the arrows into them.
    pub(super) fn enter_bar(&mut self, _: &keys::Aside, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_bar(cx) {
            self.filter.bar.buttons[0].focus(window, cx);
        } else {
            cx.propagate();
        }
    }

    pub(super) fn rename_lit(&mut self, _: &keys::Rename, window: &mut Window, cx: &mut Context<Self>) {
        self.act_on_lit(Do::Rename, window, cx);
    }

    pub(super) fn delete_lit(&mut self, _: &keys::Delete, window: &mut Window, cx: &mut Context<Self>) {
        self.act_on_lit(Do::Delete, window, cx);
    }

    fn act_on_lit(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        match self.aimed(cx) {
            Some(of) => self.act(what, &of.folder, window, cx),
            None => cx.propagate(),
        }
    }

    fn act(&mut self, what: Do, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        if what == Do::Power {
            return self.khipu.change(cx, |model| {
                let own = triggers(model, folder);
                let works = own.iter().any(|trigger| !model.match_file.is_off(trigger));
                model.set_off(&own, works);
            });
        }
        self.stop_offering(window, cx);
        self.search.update(cx, |search, cx| search.focus(window, cx));
        match what {
            Do::Rename => self.ask_name(Naming::Rename(folder.to_owned()), window, cx),
            Do::Prefix => self.ask_name(Naming::Prefix(folder.to_owned()), window, cx),
            _ => self.khipu.change(cx, |model| model.delete_folder(folder)),
        }
    }

    /// Left and right go along them, as they are seen.
    fn step_bar(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let there: Vec<_> = self.filter.bar.buttons.iter().filter(|button| self.filter.bar.within.contains(button, window)).collect();
        if let Some(now) = there.iter().position(|button| button.is_focused(window)) {
            let next = if on { (now + 1).min(there.len() - 1) } else { now.saturating_sub(1) };
            there[next].focus(window, cx);
        }
    }

    fn leave_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.stay_on_lit();
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    pub(super) fn folder_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (Of { folder, choice }, share) = self.filter.bar.shown.frame(window, cx).map(|(of, share)| (of.clone(), share))?;
        let at = self.filter.glide.bounds(choice)?;
        let view = self.filter.scroll.bounds();
        if at.top() < view.top() - px(1.0) || at.bottom() > view.bottom() + px(1.0) {
            return None;
        }
        let count = self.khipu.list(cx).folders.get(&folder).map_or(0, |info| info.count);
        let model = self.khipu.model.read(cx);
        let own = triggers(model, &folder);
        let works = own.iter().any(|trigger| !model.match_file.is_off(trigger));
        let text = |es, en, fil, hi| words::text(model, es, en, fil, hi);
        let power = if works {
            text("Apagar carpeta", "Turn off folder", "Patayin ang folder", "फ़ोल्डर बंद करें")
        } else {
            text("Encender carpeta", "Turn on folder", "Buksan ang folder", "फ़ोल्डर चालू करें")
        };
        let delete = if count == 0 {
            text("Eliminar carpeta", "Delete folder", "Tanggalin ang folder", "फ़ोल्डर हटाएँ").to_owned()
        } else {
            let all = text(
                "Eliminar carpeta y su expansión|Eliminar carpeta y sus {n} expansiones",
                "Delete folder and its expansion|Delete folder and its {n} expansions",
                "Tanggalin ang folder at ang {n} expansion nito",
                "फ़ोल्डर और उसका {n} विस्तार हटाएँ|फ़ोल्डर और उसके {n} विस्तार हटाएँ",
            );
            fill_count(all, count, &[])
        };
        let mut all = vec![(Do::Rename, glyph::EDIT, rename(model).to_owned())];
        // With nothing in it there is nothing to change or switch.
        if !own.is_empty() {
            all.push((Do::Prefix, glyph::TAG, prefix(model).to_owned()));
            all.push((Do::Power, glyph::POWER, power.to_owned()));
        }
        all.push((Do::Delete, glyph::DELETE, delete));

        let side = control_height(cx);
        let whole = side * all.len() as f32;
        // Over the round corners of the folder, so that it is all one. Its border is around what it says.
        let border = px(1.0);
        let after = at.right() + border - RADIUS;
        let before = at.left() - border + RADIUS - whole;
        let (left, mirrored) = if after + whole <= view.right() {
            (after, false)
        } else if before >= view.left() {
            (before, true)
        } else {
            (view.right() - whole, false)
        };
        // Deleting is the farthest from the folder.
        if mirrored {
            all.reverse();
        }
        let there = self.filter.bar.shown.is_shown();
        let buttons = all.into_iter().enumerate().map(|(i, (what, icon, name))| {
            let folder = folder.clone();
            let button = Button::icon(("do", what as usize), icon, name).focus(&self.filter.bar.buttons[i]).disabled(!there);
            let button = if what == Do::Delete { button.erases() } else { button };
            button.on_click(cx.listener(move |library, _, window, cx| library.act(what, &folder, window, cx)))
        });
        // Its border is drawn under them, and takes no room.
        let buttons = div().absolute().top(px(-1.0)).when(mirrored, |el| el.right(px(-1.0))).when(!mirrored, |el| el.left(px(-1.0))).w(whole).flex().children(buttons);
        let p = Theme::of(cx).palette;
        let wide = whole * share.clamp(0.0, 1.0);
        let glide = self.filter.glide.clone();
        let bar = div()
            .id("folder-bar")
            .track_focus(&self.filter.bar.within)
            .key_context("Bar")
            .relative()
            .w(wide)
            .h(side)
            .rounded(RADIUS)
            .bg(p.card)
            .border_1()
            .border_color(p.line_strong)
            .shadow(p.popup_shadow())
            .opacity(span(share, 0.0, 0.5))
            // Whole, the ring of the keyboard goes around them.
            .when(share < 1.0, |el| el.overflow_hidden())
            .occlude()
            .on_hover(cx.listener(|library, over: &bool, window, cx| {
                library.filter.bar.over = *over;
                library.settle_pointer(window, cx);
            }))
            // The keyboard stays where it is, and the panel open.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|library, _: &keys::Left, window, cx| library.step_bar(false, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Right, window, cx| library.step_bar(true, window, cx)))
            .on_action(cx.listener(|library, _: &keys::Up, window, cx| library.leave_bar(window, cx)))
            .on_action(cx.listener(|library, _: &keys::Down, window, cx| library.leave_bar(window, cx)))
            .on_action(cx.listener(|library, _: &keys::Back, window, cx| library.leave_bar(window, cx)))
            .on_action(cx.listener(Self::rename_lit))
            .on_action(cx.listener(Self::delete_lit))
            .on_action(|_: &keys::Menu, _, _| {})
            .child(buttons)
            // The folder was drawn before them, and may have moved since the last frame.
            .child(canvas(move |_, window, _| if glide.bounds(choice) != Some(at) { window.request_animation_frame() }, |_, _, _, _| {}).absolute().size_0());
        let position = point(if mirrored { left + whole - wide } else { left }, at.top() - border);
        Some(deferred(anchored().position(position).child(bar)).with_priority(FLYING).into_any_element())
    }
}
