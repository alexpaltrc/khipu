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

//! The life of the process: what goes on from the moment Khipu starts until «Salir», with a window
//! or without one.
//!
//! It starts with no window and no graphics device. The engine's threads come up first and need
//! neither: from then on Khipu expands, pauses, answers the shortcut and quits. Whatever a thread has
//! to say, it leaves on a channel of its own and calls [`Wake`]; one loop here collects from all of
//! them, always in the same order ([`Shell::collect`]). What changes in the model and only the shell
//! can carry out is done in [`Shell::follow`]. At rest nothing here runs: no frame, no timer.
//!
//! - [`main_window`]: opening the main window, placing it, bringing it up and remembering it.
//! - [`launcher`]: the launcher's window, from the shortcut to the text.
//! - [`graphics`]: taking the graphics device and letting it go, and never going on with a dead one.
//! - [`appearance`]: what Khipu wears.
//! - [`files`]: Windows' own dialogs.
//!
//! **Not here:** drawing (`crate::screens`), any rule about expansions (`crate::app`), and coming
//! back after a crash (`crate::crash`).

mod appearance;
mod files;
mod graphics;
mod icons;
mod launcher;
mod main_window;
mod place;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use gpui::{App, Context, QuitMode, Subscription, Task, Window, WindowingRequest, prelude::*};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
use windows::Win32::Foundation::HWND;

use crate::app::{AppState, Ask, Loaded, View};
use crate::hotkey;
use crate::instance::Asked;
use crate::screens::{Khipu, keys};
use crate::sysevents::ThemeWatch;
use crate::textdrop::{Dropped, Landing};
use crate::tray::{Tray, TrayEvents};
use crate::typing_watch::{self, Health, Questions};
use crate::wake::Wake;
use crate::{crash, instance};

/// What start-up hands over.
pub struct Start {
    pub loaded: Loaded,
    pub tray: Tray,
    /// Start in the tray, without a window.
    pub hidden: bool,
    /// Khipu's own folder, where the place of the window is remembered.
    pub folder: PathBuf,
}

/// Where the threads leave what they have.
struct Signals {
    tray: TrayEvents,
    questions: Receiver<Questions>,
    /// `None` if Windows could not be listened to.
    theme: Option<ThemeWatch>,
    /// Another copy was started, and asks this one to show itself.
    asked: Asked,
    /// Text from other programs.
    landing: Landing,
}

/// What reaches past this process, or is the same for all of it, which the tests do not do.
struct Outside {
    /// Ends a Khipu that cannot draw, for another to come back in the tray. Returns only when that has
    /// happened too many times already.
    start_again: Box<dyn Fn()>,
    /// Says something without a window of Khipu's own.
    say: Box<dyn Fn(&'static str)>,
    /// How the typing watch is doing.
    health: Box<dyn Fn() -> Health>,
}

pub struct Shell {
    khipu: Khipu,
    signals: Signals,
    /// `None` once it has been taken away, on the way out.
    tray: Option<Tray>,
    graphics: graphics::Lease,
    /// How many failed frames have been answered for.
    failures: u64,
    doubting: Option<Task<()>>,
    expecting: Option<Task<()>>,
    outside: Outside,
    appearance: appearance::Appearance,
    main: main_window::Main,
    launcher: Option<launcher::Launch>,
    /// How many there have been.
    launches: u64,
    /// Counts what is left of the message being said, and of a pause with an end.
    message: Option<Task<()>>,
    pause: Option<Task<()>>,
    _watching: Vec<Subscription>,
}

/// Runs Khipu until «Salir».
pub fn run(start: Start) {
    gpui_platform::application().with_windowing(WindowingRequest::Headless).with_quit_mode(QuitMode::Explicit).run(move |cx| {
        let Start { loaded, tray, hidden, folder } = start;
        let (wake, woken) = waker();
        graphics::listen(wake.clone());
        let mut state = AppState::new(loaded);
        let chosen = state.settings.launcher_shortcut.as_deref().and_then(hotkey::Shortcut::from_config);
        let watch = hotkey::start(&wake, chosen);
        state.search_shortcut = watch.current.unwrap_or(hotkey::DEFAULT);
        state.hotkey = Some(watch);
        // Starting with Windows is on from the first run: an expander that is not running does
        // nothing, and the last step of the welcome says where to turn it off.
        if matches!(state.view, View::Onboarding) {
            state.enable_autostart();
        }
        // Started in the tray after an update, the card waits behind a closed window: the dot on the
        // icon says so. Nothing jumps to the front by itself.
        if hidden && state.whats_new_open {
            tray.set_news(true, state.t());
        }
        let signals = Signals {
            tray: crate::tray::spawn_event_pumps(&wake, tray.quit_id()),
            questions: typing_watch::start(wake.clone()),
            theme: ThemeWatch::start(wake.clone()),
            asked: instance::listen(wake.clone()),
            landing: Landing::new(wake),
        };
        let lease = graphics::Lease::new(App::request_windowing);
        let outside = Outside {
            start_again: Box::new(crash::end_and_return),
            say: Box::new(|text| drop(std::thread::spawn(move || crate::say(rfd::MessageLevel::Error, text)))),
            health: Box::new(typing_watch::health),
        };
        let shell = cx.new(|cx| Shell::new(state, signals, Some(tray), lease, folder, outside, cx));
        if !hidden {
            shell.update(cx, |shell, cx| shell.show(cx));
        }
        // The loop keeps the shell, and the shell keeps everything else.
        cx.spawn(async move |cx| {
            while woken.recv().await.is_ok() {
                shell.update(cx, |shell, cx| shell.collect(cx));
            }
        })
        .detach();
    });
}

/// However many times it is called before the loop comes round, the loop comes round once.
fn waker() -> (Wake, async_channel::Receiver<()>) {
    let (wake, woken) = async_channel::bounded(1);
    (Wake::new(move || _ = wake.try_send(())), woken)
}

impl Shell {
    fn new(
        state: AppState,
        signals: Signals,
        tray: Option<Tray>,
        graphics: graphics::Lease,
        folder: PathBuf,
        outside: Outside,
        cx: &mut Context<Self>,
    ) -> Self {
        keys::bind(cx);
        keys::speak(state.settings.lang, cx);
        let khipu = Khipu::new(state, cx);
        let mut shell = Self {
            _watching: vec![
                cx.observe(&khipu.model, |shell, _, cx| shell.follow(cx)),
                cx.on_window_closed({
                    let shell = cx.weak_entity();
                    // Not now: the shell itself may be the one closing it.
                    move |cx, _| {
                        let shell = shell.clone();
                        cx.defer(move |cx| {
                            let _ = shell.update(cx, |shell, cx| shell.window_closed(cx));
                        });
                    }
                }),
                cx.on_text_scale_factor_change({
                    let shell = cx.weak_entity();
                    move |cx| {
                        let _ = shell.update(cx, |shell, cx| shell.dress(cx));
                    }
                }),
                // Also when Windows ends the session, which asks nobody.
                cx.on_app_quit(|shell, _| {
                    shell.leave();
                    async {}
                }),
            ],
            khipu,
            signals,
            tray,
            graphics,
            failures: 0,
            doubting: None,
            expecting: None,
            outside,
            appearance: Default::default(),
            main: main_window::Main::new(folder),
            launcher: None,
            launches: 0,
            message: None,
            pause: None,
        };
        shell.dress(cx);
        shell.pause_changed(cx);
        shell.collect_health(cx);
        shell
    }

    /// Takes what every thread has left, in this order: how Khipu looks and how it is, what the person
    /// asked of the tray, and then the windows that open.
    fn collect(&mut self, cx: &mut Context<Self>) {
        if self.signals.theme.as_ref().is_some_and(ThemeWatch::take_changed) {
            self.dress_as_it_settles(cx);
        }
        self.collect_health(cx);
        self.collect_tray(cx);
        self.collect_shortcut(cx);
        while let Ok(asked) = self.signals.questions.try_recv() {
            self.ask(asked, cx);
        }
        self.collect_drop(cx);
        if self.signals.asked.take() {
            self.show(cx);
        }
        self.hear_failures(cx);
    }

    /// The typing watch stopped, or stepped aside for Khipu Dev, or came back.
    fn collect_health(&mut self, cx: &mut Context<Self>) {
        let health = (self.outside.health)();
        if self.khipu.model.read(cx).watch != health {
            self.khipu.change(cx, |model| model.watch = health);
        }
    }

    fn collect_tray(&mut self, cx: &mut Context<Self>) {
        while let Ok(event) = self.signals.tray.tray.try_recv() {
            if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                self.show(cx);
            }
        }
        while let Ok(event) = self.signals.tray.menu.try_recv() {
            let t = self.khipu.model.read(cx).t();
            let Some(tray) = &mut self.tray else { return };
            if tray.is_quit(&event.id) {
                cx.quit();
                return;
            }
            tray.handle_menu_id(&event.id, t);
            self.pause_changed(cx);
        }
    }

    fn collect_shortcut(&mut self, cx: &mut Context<Self>) {
        let events = self.khipu.model.read(cx).hotkey.as_ref().map(hotkey::HotkeyWatch::take_events).unwrap_or_default();
        for event in events {
            match event {
                hotkey::Event::Pressed(target, hold) => self.search(target, hold, cx),
                hotkey::Event::Held(mods) => self.khipu.change(cx, |model| {
                    if model.shortcut_capture.is_some() {
                        model.shortcut_capture = Some(mods);
                    }
                }),
                hotkey::Event::Captured(shortcut) => self.khipu.change(cx, |model| model.set_launcher_shortcut(shortcut)),
                hotkey::Event::Cancelled => self.khipu.change(cx, |model| model.shortcut_capture = None),
            }
        }
    }

    /// Text from another program, held over the window or let go on it.
    fn collect_drop(&mut self, cx: &mut Context<Self>) {
        let over = self.signals.landing.over();
        if self.khipu.model.read(cx).text_over != over {
            self.khipu.change(cx, |model| model.text_over = over);
        }
        match self.signals.landing.take() {
            Some(Dropped::Text(text)) => self.khipu.change(cx, |model| model.start_from_text(model.folder.clone(), &text)),
            Some(Dropped::TooLong) => self.khipu.change(cx, AppState::refuse_text),
            None => {}
        }
    }

    /// The model changed: the engine hears of it, and what it asked for is done.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let model = self.khipu.model.clone();
        let (asks, gone, next, list) = model.update(cx, |model, _| {
            model.publish_typing();
            let (gone, next) = model.expire_notes();
            (model.take_asks(), gone, next, matches!(model.view, View::List) && !model.covered())
        });
        self.signals.landing.list_ready(list);
        if gone {
            model.update(cx, |_, cx| cx.notify());
        }
        self.message = next.map(|next| {
            let model = model.clone();
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(next).await;
                model.update(cx, |_, cx| cx.notify());
            })
        });
        for ask in asks {
            self.carry_out(ask, cx);
        }
        self.look_at_launcher(cx);
    }

    fn carry_out(&mut self, ask: Ask, cx: &mut Context<Self>) {
        let t = self.khipu.model.read(cx).t();
        match ask {
            Ask::Language => {
                keys::speak(self.khipu.model.read(cx).settings.lang, cx);
                if let Some(tray) = &self.tray {
                    tray.relabel(t);
                }
            }
            Ask::Theme => self.dress(cx),
            Ask::TogglePause => {
                if let Some(tray) = &mut self.tray {
                    tray.toggle(t);
                }
                self.pause_changed(cx);
            }
            Ask::File(file) => self.choose_file(file, cx),
        }
    }

    /// The tray paused or went on: the model says so too, and a pause with an end is waited for.
    fn pause_changed(&mut self, cx: &mut Context<Self>) {
        let Some(tray) = &self.tray else { return };
        let (paused, until) = (tray.is_paused(), tray.timed_pause_deadline());
        self.khipu.change(cx, |model| model.paused = paused);
        self.pause = until.map(|until| {
            cx.spawn(async move |shell, cx| {
                cx.background_executor().timer(until.saturating_duration_since(Instant::now())).await;
                let _ = shell.update(cx, |shell, cx| {
                    let t = shell.khipu.model.read(cx).t();
                    if let Some(tray) = &mut shell.tray {
                        tray.tick(t);
                    }
                    shell.pause_changed(cx);
                });
            })
        });
    }

    fn window_closed(&mut self, cx: &mut Context<Self>) {
        self.main_window_closed(cx);
        self.launcher_closed(cx);
        self.cool_graphics(cx);
    }

    /// The last things: where the window was is written, and the icon goes at once instead of
    /// staying until the pointer passes over it.
    fn leave(&mut self) {
        crash::disarm();
        self.main.save();
        self.tray = None;
    }
}

/// The window as Windows knows it. `None` where there is no such thing, which is only in the tests.
fn hwnd_of(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut std::ffi::c_void)),
        _ => None,
    }
}
