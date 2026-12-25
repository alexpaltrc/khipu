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

//! The main window's comings and goings: opening it, bringing it up, remembering where it was.
//!
//! It opens hidden, already dressed and with its first frame drawn, and only then is shown. X closes
//! it for good; Khipu goes on in the tray, and the next one opens on the same model. Its place is
//! written two seconds after it was last moved, when it closes and on the way out.
//!
//! **Not here:** what is in it (`crate::screens::main_window`).

use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, Context, Subscription, Task, Window, WindowHandle, WindowKind, WindowOptions, prelude::*};
use khipu_kit::{Theme, WindowFrame};
use windows::Win32::UI::WindowsAndMessaging::IsIconic;

use super::icons::WindowIcons;
use super::place::{self, Place};
use super::{Shell, hwnd_of};
use crate::screens::main_window::MainWindow;
use crate::{display, install};

const SETTLED: Duration = Duration::from_secs(2);

pub(super) struct Main {
    folder: PathBuf,
    place: Option<Place>,
    /// The place is not yet the one in the file, and this is what will write it.
    unsaved: Option<Task<()>>,
    window: State,
}

enum State {
    Closed,
    Opening(#[expect(dead_code, reason = "dropping it would cancel the opening")] Task<()>),
    Open { handle: WindowHandle<MainWindow>, icons: Option<WindowIcons>, _watching: [Subscription; 2] },
}

impl Main {
    pub fn new(folder: PathBuf) -> Self {
        Self { place: Place::load(&folder), folder, unsaved: None, window: State::Closed }
    }

    pub fn handle(&self) -> Option<WindowHandle<MainWindow>> {
        match self.window {
            State::Open { handle, .. } => Some(handle),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn wears_icons(&self) -> bool {
        matches!(self.window, State::Open { icons: Some(_), .. })
    }

    #[cfg(test)]
    pub fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    pub fn is_open(&self) -> bool {
        self.handle().is_some()
    }

    pub fn save(&mut self) {
        if let (Some(_), Some(place)) = (self.unsaved.take(), &self.place) {
            place.save(&self.folder);
        }
    }
}

impl Shell {
    /// Puts the main window in front, opening it if there is none.
    pub(super) fn show(&mut self, cx: &mut Context<Self>) {
        let t = self.khipu.model.read(cx).t();
        if let Some(tray) = &self.tray {
            tray.set_news(false, t);
        }
        match self.main.window {
            State::Closed => self.open_main_window(cx),
            // It comes up by itself.
            State::Opening(_) => {}
            State::Open { handle, .. } => {
                let _ = handle.update(cx, |_, window, cx| {
                    if !hwnd_of(window).is_some_and(|hwnd| unsafe { IsIconic(hwnd) }.as_bool()) {
                        place::put_back(window, cx);
                    }
                });
                self.bring_up(handle, cx);
            }
        }
    }

    fn open_main_window(&mut self, cx: &mut Context<Self>) {
        let taken = self.take_graphics(cx);
        self.main.window = State::Opening(cx.spawn(async move |shell, cx| {
            let opened = async {
                taken.await?;
                let opening = shell.update(cx, |shell, cx| {
                    let khipu = shell.khipu.clone();
                    let options = shell.main_window_options(cx);
                    cx.open_window(options, move |window, cx| cx.new(|cx| MainWindow::new(&khipu, window, cx)))
                })?;
                opening.await
            }
            .await;
            let Ok(handle) = opened else {
                let _ = shell.update(cx, |shell, cx| {
                    shell.main.window = State::Closed;
                    shell.cool_graphics(cx);
                    shell.say_no_window(cx);
                });
                return;
            };
            let _ = handle.update(cx, |_, window, cx| shell.update(cx, |shell, cx| shell.main_window_opened(handle, window, cx)));
            // Once the window is nobody's: it is entered again from here.
            let _ = shell.update(cx, |shell, cx| {
                shell.dress(cx);
                shell.dress_by_asking(cx);
                shell.bring_up(handle, cx);
            });
        }));
    }

    pub(super) fn main_window_options(&mut self, cx: &mut Context<Self>) -> WindowOptions {
        // Only now is it known how tall the screen is.
        self.dress(cx);
        let (bounds, screen) = place::open_at(self.main.place.as_ref(), cx).unzip();
        WindowOptions {
            window_bounds: bounds,
            display_id: screen,
            window_min_size: Some(display::MIN_SIZE),
            titlebar: Some(WindowFrame::titlebar(install::app_name())),
            window_background: Theme::of(cx).backdrop(),
            kind: WindowKind::Normal,
            show: false,
            ..Default::default()
        }
    }

    pub(super) fn main_window_opened(&mut self, handle: WindowHandle<MainWindow>, window: &mut Window, cx: &mut Context<Self>) {
        let hwnd = hwnd_of(window);
        if let Some(hwnd) = hwnd {
            // Text carried in from another program and let go on the list makes an expansion.
            self.signals.landing.install(hwnd);
        }
        self.main.window = State::Open {
            handle,
            icons: hwnd.map(WindowIcons::put_on),
            _watching: [
                cx.observe_window_bounds(window, Self::main_window_moved),
                // Coming back to it is when what no thread announces is looked at again: whether
                // Khipu Dev is open, and the keyboard still answers.
                cx.observe_window_activation(window, |shell, window, cx| {
                    if window.is_window_active() {
                        shell.khipu.change(cx, |_| ());
                    }
                }),
            ],
        };
    }

    /// Shown, in front and with the keyboard, which a click in the tray does not give by itself.
    fn bring_up(&mut self, handle: WindowHandle<MainWindow>, cx: &mut Context<Self>) {
        raise(handle, cx).detach();
        self.expect_frame(handle.into(), cx);
    }

    fn main_window_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (State::Open { icons: Some(icons), .. }, Some(hwnd)) = (&mut self.main.window, hwnd_of(window)) {
            if !icons.suit(hwnd) {
                *icons = WindowIcons::put_on(hwnd);
            }
            // Down in the taskbar it is nowhere.
            if unsafe { IsIconic(hwnd) }.as_bool() {
                return;
            }
        }
        let place = Place::of(window, cx);
        if self.main.place.as_ref() == Some(&place) {
            return;
        }
        self.main.place = Some(place);
        self.main.unsaved = Some(cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SETTLED).await;
            let _ = shell.update(cx, |shell, _| shell.main.save());
        }));
    }

    pub(super) fn main_window_closed(&mut self, cx: &mut Context<Self>) {
        if self.main.handle().is_none_or(|main| cx.windows().contains(&main.into())) {
            return;
        }
        self.main.window = State::Closed;
        self.main.save();
        // Nobody is left to finish it: the keys go back to their owners.
        self.khipu.change(cx, |model| model.cancel_shortcut_capture());
    }
}

/// Shows a window that is open and puts it in front. GPUI shows it, frame first; Windows may keep it
/// behind, and then it is insisted on.
pub(super) fn raise<V: 'static>(handle: WindowHandle<V>, cx: &mut App) -> Task<()> {
    let _ = handle.update(cx, |_, window, _| window.activate_window());
    cx.spawn(async move |cx| {
        let _ = handle.update(cx, |_, window, _| {
            if let Some(hwnd) = hwnd_of(window) {
                display::bring_to_front(hwnd);
            }
        });
    })
}
