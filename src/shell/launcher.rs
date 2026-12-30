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

//! The launcher's window, from the shortcut or a typed trigger until the text is on its way.
//!
//! Three promises. **It is quick:** what takes time, holding on to the field it was opened over and
//! taking the graphics device, is done at once and not one after the other, and the window is shown
//! with its first frame drawn. **No letter is lost:** from the moment the shortcut is pressed the
//! keyboard's hook keeps what is typed in a [`Hold`]; it is let go only once the window is in front
//! and active, with its field already focused, and Windows types it there in the order it came.
//! **The keyboard goes back:** the program it came from is given the front while this window still
//! has the right to, before it closes.
//!
//! **Not here:** what is searched and chosen, and when to stay up (`crate::app::launcher`), and how
//! it looks (`crate::screens::launcher`).

use std::time::Duration;

use gpui::{
    App, Bounds, Context, DisplayId, Entity, Pixels, Subscription, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point, prelude::*, size,
};
use khipu_kit::Theme;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_SYSTEMBACKDROP_TYPE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::main_window::raise;
use super::{Shell, hwnd_of};
use crate::app::launcher::{After, Outcome, Session, Stance};
use crate::native_insert::Target;
use crate::screens::launcher::{self as view, Launcher};
use crate::typing_watch::{self, Hold, Questions};
use crate::install;

/// How far down the screen it opens, of what is left over.
const DOWN: f32 = 0.35;
/// It is looked at once more a while after opening, in case nobody ever gave it the keyboard.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

pub(super) struct Launch {
    /// Told from one that was closed before its window was there, and which is still on its way.
    number: u64,
    /// What is being typed while it opens.
    hold: Option<Hold>,
    up: Option<Up>,
}

#[cfg(test)]
impl Launch {
    pub fn session(&self) -> Option<Entity<Session>> {
        self.up.as_ref().map(|up| up.session.clone())
    }

    pub fn is_holding(&self) -> bool {
        self.hold.is_some()
    }
}

/// The window, once there is one.
struct Up {
    handle: WindowHandle<Launcher>,
    session: Entity<Session>,
    /// As large as it may be: as wide as the screen, and from its top to the end of it.
    room: gpui::Size<Pixels>,
    _watching: [Subscription; 3],
}

impl Shell {
    /// The shortcut: opens the search over `target`, or closes what is open.
    pub(super) fn search(&mut self, target: Option<Target>, hold: Hold, cx: &mut Context<Self>) {
        if self.launcher.is_some() {
            return self.finish(Outcome::Dismiss, cx);
        }
        let over = unsafe { GetForegroundWindow() };
        // `None` while paused, beside Khipu Dev, or in a program left out.
        let Some(revision) = typing_watch::launcher_revision(target) else { return };
        // Nothing is written on this: a field between two owners of the keyboard is still there.
        if target.is_some_and(Target::left) {
            return;
        }
        let model = self.khipu.model.read(cx);
        let (lang, prefix, entries, off) = (model.settings.lang, model.settings.prefix.clone(), model.list_all(), model.off_triggers());
        let field = target
            .filter(|target| !target.direct())
            .map(|target| cx.background_executor().spawn(async move { typing_watch::bind_launcher(target, revision) }));
        self.open_launcher(over, Some(hold), cx, async move {
            let reply = match field {
                Some(field) => field.await,
                None => None,
            };
            let mut session = Session::search(lang, prefix, entries, target, reply, revision);
            session.off = off;
            session
        });
    }

    /// A trigger that asks something was typed. Dropping `asked` tells the engine nothing is coming.
    pub(super) fn ask(&mut self, asked: Questions, cx: &mut Context<Self>) {
        if self.launcher.is_some() || !asked.take() {
            return;
        }
        let over = asked.target.window();
        let (session, hold) = Session::questions(self.khipu.model.read(cx).settings.lang, asked);
        self.open_launcher(over, Some(hold), cx, async move { session });
    }

    /// Opens it on the screen `over` is on, with the session as soon as that is ready.
    pub(super) fn open_launcher(&mut self, over: HWND, hold: Option<Hold>, cx: &mut Context<Self>, session: impl Future<Output = Session> + 'static) {
        let taken = self.take_graphics(cx);
        self.launches += 1;
        let number = self.launches;
        self.launcher = Some(Launch { number, hold, up: None });
        cx.spawn(async move |shell, cx| {
            let opened = async {
                let session = session.await;
                taken.await?;
                open(&shell, number, session, over, cx).await
            }
            .await;
            if opened.is_err() {
                let _ = shell.update(cx, |shell, cx| {
                    if !shell.is_wanted(number) {
                        return;
                    }
                    shell.launcher = None;
                    shell.cool_graphics(cx);
                    shell.say_no_window(cx);
                });
            }
        })
        .detach();
    }

    /// Whether nobody has closed it since. One that was goes no further, and its window is never shown.
    fn is_wanted(&self, number: u64) -> bool {
        self.launcher.as_ref().is_some_and(|launch| launch.number == number)
    }

    fn launcher_opened(&mut self, up: (WindowHandle<Launcher>, Entity<Session>, gpui::Size<Pixels>), window: &mut Window, cx: &mut Context<Self>) {
        let (handle, session, room) = up;
        if let Some(hwnd) = hwnd_of(window) {
            float(hwnd, Theme::of(cx).backdrop() != WindowBackgroundAppearance::Opaque);
        }
        let shell = cx.weak_entity();
        // Alt+F4 is one more way of leaving, and the keyboard goes back from it too.
        window.on_window_should_close(cx, move |_, cx| {
            let shell = shell.clone();
            cx.defer(move |cx| drop(shell.update(cx, |shell, cx| shell.finish(Outcome::Dismiss, cx))));
            false
        });
        let watching = [
            cx.subscribe(&session, |shell, _, outcome: &Outcome, cx| shell.choose(outcome.clone(), cx)),
            cx.observe(&session, |shell, _, cx| shell.fit_launcher(cx)),
            cx.observe_window_activation(window, |_, _, cx| {
                // After the window has finished telling everyone.
                let shell = cx.entity();
                cx.defer(move |cx| shell.update(cx, |shell, cx| shell.look_at_launcher(cx)));
            }),
        ];
        if let Some(launch) = &mut self.launcher {
            launch.up = Some(Up { handle, session, room, _watching: watching });
        }
        self.expect_frame(handle.into(), cx);
    }

    /// As tall as what it shows. Its top never moves.
    fn fit_launcher(&mut self, cx: &mut Context<Self>) {
        let Some(up) = self.launcher.as_ref().and_then(|launch| launch.up.as_ref()) else { return };
        let wanted = view::size(up.session.read(cx), cx).min(&up.room);
        let _ = up.handle.update(cx, |_, window, _| {
            if window.viewport_size() != wanted {
                window.resize(wanted);
            }
        });
    }

    /// Whether it still has a reason to be there, and whether it can be typed in.
    pub(super) fn look_at_launcher(&mut self, cx: &mut Context<Self>) {
        let Some(launch) = &mut self.launcher else { return };
        let Some(up) = &launch.up else { return };
        let Ok((focused, in_front)) = up.handle.update(cx, |_, window, _| (window.is_window_active(), in_front(window))) else { return };
        match up.session.update(cx, |session, _| session.stance(focused, in_front)) {
            Stance::Stay => {
                if focused && in_front {
                    launch.hold = None;
                }
            }
            Stance::TakeFront => raise(up.handle, cx).detach(),
            Stance::Dismiss => self.finish(Outcome::Dismiss, cx),
        }
    }

    /// Something was decided in it.
    fn choose(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        let Some(up) = self.launcher.as_ref().and_then(|launch| launch.up.as_ref()) else { return };
        let in_front = up.handle.update(cx, |_, window, _| in_front(window)).unwrap_or(false);
        let outcome = up.session.update(cx, |session, cx| {
            cx.notify();
            session.settle(outcome, in_front)
        });
        if outcome != Outcome::Stay {
            self.finish(outcome, cx);
        }
    }

    /// Closes it: first the keyboard and the text go back, and then the window goes.
    pub(super) fn finish(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        // One that never came up took nothing from anybody.
        let Some(up) = self.launcher.take().and_then(|launch| launch.up) else { return };
        let session = up.session.update(cx, |session, _| std::mem::take(session));
        let after = up.handle.update(cx, |_, window, _| {
            let after = session.leave(outcome, hwnd_of(window).map_or(0, |hwnd| hwnd.0 as isize));
            window.remove_window();
            after
        });
        match after.ok().flatten() {
            Some(After::Write { target, text, launcher, revision }) => {
                std::thread::spawn(move || target.insert_after_launcher(launcher, &text, revision));
            }
            Some(After::Create { new, folder }) => {
                self.khipu.change(cx, |model| model.start_from_trigger(folder.or_else(|| model.folder.clone()), new));
                self.show(cx);
            }
            None => {}
        }
    }

    /// Closed by something else than [`Shell::finish`]: what was not sent is dropped with it.
    pub(super) fn launcher_closed(&mut self, cx: &mut Context<Self>) {
        if self.launcher.as_ref().and_then(|launch| launch.up.as_ref()).is_some_and(|up| !cx.windows().contains(&up.handle.into())) {
            self.launcher = None;
        }
    }
}

async fn open(shell: &WeakEntity<Shell>, number: u64, session: Session, over: HWND, cx: &mut gpui::AsyncApp) -> gpui::Result<()> {
    let opening = shell.update(cx, |shell, cx| {
        if !shell.is_wanted(number) {
            shell.cool_graphics(cx);
            return None;
        }
        shell.dress(cx);
        let (options, room) = options(view::size(&session, cx), over, cx);
        let session = cx.new(|_| session);
        let shown = session.clone();
        let opening = cx.open_window(options, move |window, cx| {
            window.set_window_title(install::app_name());
            cx.new(|cx| Launcher::new(shown, window, cx))
        });
        Some((opening, session, room))
    })?;
    let Some((opening, session, room)) = opening else { return Ok(()) };
    let handle = opening.await?;
    let wanted = handle.update(cx, |_, window, cx| {
        shell.update(cx, |shell, cx| {
            let wanted = shell.is_wanted(number);
            if wanted {
                shell.launcher_opened((handle, session, room), window, cx);
            } else {
                window.remove_window();
            }
            wanted
        })
    })??;
    if !wanted {
        return Ok(());
    }
    // It has been drawn, and it is known how tall it is.
    shell.update(cx, |shell, cx| shell.fit_launcher(cx))?;
    cx.update(|cx| raise(handle, cx)).await;
    shell.update(cx, |shell, cx| shell.look_at_launcher(cx))?;
    cx.background_executor().timer(LOOK_AGAIN).await;
    shell.update(cx, |shell, cx| shell.look_at_launcher(cx))
}

/// Gives it what Windows gives to what comes and goes over other programs: its thin edge and, if
/// it is `see_through`, acrylic behind.
fn float(hwnd: HWND, see_through: bool) {
    let set = |attribute: DWMWINDOWATTRIBUTE, value: u32| unsafe {
        let _ = DwmSetWindowAttribute(hwnd, attribute, (&raw const value).cast(), size_of::<u32>() as u32);
    };
    // WORKAROUND(gpui cdd4e3f): it takes the edge from a pop-up, and has no acrylic to ask for. It is
    // drawn as over Mica, and Windows is told of the other one. Not needed once `WindowBackgroundAppearance`
    // has a `DWMSBT_TRANSIENTWINDOW` and a pop-up can keep its edge.
    set(DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT);
    if see_through {
        set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0 as u32);
    }
}

/// Across the middle of the screen `over` is on, a third of the way down.
fn options(wanted: gpui::Size<Pixels>, over: HWND, cx: &App) -> (WindowOptions, gpui::Size<Pixels>) {
    let monitor = unsafe { MonitorFromWindow(over, MONITOR_DEFAULTTOPRIMARY) };
    let screen = cx.find_display(DisplayId::new(monitor.0 as u64)).or_else(|| cx.primary_display());
    let area = screen.as_ref().map(|screen| screen.visible_bounds());
    let bounds = area.map(|area| {
        let size = wanted.min(&area.size);
        let left = area.size - size;
        Bounds { origin: area.origin + point(left.width / 2.0, left.height * DOWN), size }
    });
    let room = area.zip(bounds).map_or(wanted, |(area, bounds)| size(area.size.width, area.bottom() - bounds.top()));
    let options = WindowOptions {
        window_bounds: bounds.map(WindowBounds::Windowed),
        display_id: screen.map(|screen| screen.id()),
        titlebar: None,
        kind: WindowKind::PopUp,
        show: false,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: Theme::of(cx).backdrop(),
        ..Default::default()
    };
    (options, room)
}

/// Whether Windows is showing it to the person: active and foreground are not the same thing.
fn in_front(window: &Window) -> bool {
    hwnd_of(window).map_or_else(|| window.is_window_active(), |hwnd| unsafe { GetForegroundWindow() } == hwnd)
}
