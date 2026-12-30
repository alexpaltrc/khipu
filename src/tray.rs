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

//! The tray icon, its menu, and the two threads that keep them alive while the window is not.
//!
//! The app spends most of the day hidden beside the clock, where it asks for no frames and none is
//! promised. Nothing here may therefore depend on one happening. Icon and menu events
//! arrive on threads that *block* waiting for them (`spawn_event_pumps`) rather than on a poll,
//! which is what lets the app draw nothing at all, hidden or idle.
//!
//! Quitting is finished here too, in `finish_quit`, and not by the interface: ending the process
//! has to happen whether or not another frame ever runs.
//!
//! The timed pause is the only state here with a deadline, and `tick` is what ends it. A pause outlives
//! a crash: the copy that comes back is told of it ([`pause_argument`]). Nothing writes it down.
use crate::i18n::Strings;
use crate::wake::Wake;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub const PAUSE_DURATION: Duration = Duration::from_secs(10 * 60);

/// Tray and menu events, after threads have taken them off the library's own global channels.
pub struct TrayEvents {
    /// Only the clicks that open the window.
    pub tray: std::sync::mpsc::Receiver<TrayIconEvent>,
    pub menu: std::sync::mpsc::Receiver<MenuEvent>,
}

/// How long Quit waits for the window to bow out politely before the program is ended outright.
///
/// Long enough to write where the window was and take the icon away, short enough
/// that nobody watching decides the menu item did nothing.
const QUIT_GRACE: Duration = Duration::from_millis(800);

/// Ends the program. Runs on the pump thread, so it does not depend on a frame ever being drawn.
///
/// The interface is asked first, and does what is worth doing: it saves where the window was. But a
/// menu item that says Quit has to work even if the interface has stopped answering, so the process
/// ends here, where nothing can skip it.
fn finish_quit() {
    std::thread::sleep(QUIT_GRACE);
    std::process::exit(0);
}

/// A left click, once the button is let go. The menu answers the right one by itself.
fn opens_the_window(event: &TrayIconEvent) -> bool {
    matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. })
}

/// Moves the two event streams onto threads that wake the app when something actually happens,
/// instead of the app asking five times a second whether anything has.
///
/// `tray-icon` hands its events to global channels that somebody has to drain. Draining them from
/// the frame loop means the frame loop has to keep running while the window is hidden in the tray —
/// which is the state this app spends nearly all of its life in, and the one where it should be
/// doing nothing at all.
///
/// It was not free. A forced frame every 200 ms cost **6.25 ms of CPU per second** with the window
/// hidden: twelve times what the app used sitting open and idle, all of it spent finding out that
/// nothing had happened. A thread parked on `recv()` costs nothing until an event arrives, and then
/// the click is answered at once rather than up to 200 ms later — cheaper *and* more responsive,
/// which is the only kind of optimisation worth making to something someone is looking at.
///
/// The same shape as the theme listener in `sysevents`: block where the event is, wake the frame
/// loop, let it do the work.
pub fn spawn_event_pumps(wake: &Wake, quit: MenuId) -> TrayEvents {
    let (tray_tx, tray) = std::sync::mpsc::channel();
    let tray_wake = wake.clone();
    std::thread::spawn(move || {
        // `recv` ends only when the library's channel is dropped, which happens at shutdown; the
        // send failing means the app is gone, and there is nothing left to wake.
        while let Ok(event) = TrayIconEvent::receiver().recv() {
            // The pointer passing over the icon is an event for every step it takes.
            if !opens_the_window(&event) {
                continue;
            }
            if tray_tx.send(event).is_err() {
                break;
            }
            tray_wake.wake();
        }
    });

    let (menu_tx, menu) = std::sync::mpsc::channel();
    let menu_wake = wake.clone();
    std::thread::spawn(move || {
        while let Ok(event) = MenuEvent::receiver().recv() {
            let is_quit = event.id == quit;
            if is_quit {
                crate::crash::disarm();
            }
            // Forwarded first either way, so the window can close itself properly if it is in a
            // position to. `finish_quit` is what guarantees the program ends if it is not.
            if menu_tx.send(event).is_err() {
                break;
            }
            menu_wake.wake();
            if is_quit {
                finish_quit();
            }
        }
    });

    TrayEvents { tray, menu }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PauseState {
    Active,
    PausedIndefinite,
    PausedTimed(Instant),
}

const PAUSED_ARGUMENT: &str = "--paused-until=";
/// Until when, in milliseconds since 1970, which means the same to the next process: 0 is no pause, and
/// the maximum one without an end. Whoever reads it may be dying, so there is no lock to wait for.
static PAUSED_UNTIL: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// What the copy that takes this one's place is started with, if expansions are paused.
pub fn pause_argument() -> Option<String> {
    let until = PAUSED_UNTIL.load(Ordering::Acquire);
    (until > 0).then(|| format!("{PAUSED_ARGUMENT}{until}"))
}

impl PauseState {
    /// The pause [`pause_argument`] told of, if it is not over.
    pub fn of(arguments: impl IntoIterator<Item = String>) -> Self {
        let until = arguments.into_iter().find_map(|a| a.strip_prefix(PAUSED_ARGUMENT)?.parse().ok()).unwrap_or(0);
        match until {
            u64::MAX => Self::PausedIndefinite,
            until => match Duration::from_millis(until.saturating_sub(now())).min(PAUSE_DURATION) {
                Duration::ZERO => Self::Active,
                left => Self::PausedTimed(Instant::now() + left),
            },
        }
    }

    fn until(self) -> u64 {
        match self {
            Self::Active => 0,
            Self::PausedIndefinite => u64::MAX,
            Self::PausedTimed(until) => now() + until.saturating_duration_since(Instant::now()).as_millis() as u64,
        }
    }
}

pub struct Tray {
    pub icon: TrayIcon,
    icon_active: Icon,
    icon_paused: Icon,
    appearance: crate::icons::Appearance,
    toggle_item: MenuItem,
    pause10_item: MenuItem,
    quit_item: MenuItem,
    toggle_id: MenuId,
    pause10_id: MenuId,
    quit_id: MenuId,
    pub state: PauseState,
    /// «Novedades» is waiting for a window nobody has opened yet. See [`Tray::set_news`].
    news: std::cell::Cell<bool>,
}

/// The icon's fixed identity in the notification area, one per installed copy. Windows remembers
/// whether an icon is pinned to the taskbar by the exe's path, and a packaged exe's path carries
/// its version, so without this every update would put Khipu back under the arrow. With it, the
/// shell keeps the pin and moves it to the new path. The portable copy keeps its path across
/// updates and needs none.
fn tray_guid() -> Option<u128> {
    if !crate::install::is_packaged() {
        None
    } else if crate::install::is_dev() {
        Some(0x8d3b6f41_27ac_4e95_b0d2_6a1c9e4f7b58)
    } else {
        Some(0x5f0c2a7e_9b1d_4c3e_8a64_2d7f1e9b3c11)
    }
}

/// Takes away the icon a copy that crashed left behind, which would keep its identity from being
/// used again. Only for the copy whose place this is: any other would take a living one's.
fn clear_ghost(guid: u128) {
    use windows::Win32::UI::Shell::{NIF_GUID, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
    let ghost = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        uFlags: NIF_GUID,
        guidItem: windows::core::GUID::from_u128(guid),
        ..Default::default()
    };
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &ghost) };
}

fn taskbar_is_up() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows::core::w;
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok()
}

impl Tray {
    /// `ours` is whether no other copy can be running. When one may, its icon and the identity the two
    /// would share are left alone.
    pub fn new(t: &'static Strings, state: PauseState, ours: bool) -> Result<Self, String> {
        let appearance = crate::icons::Appearance::current();
        let icon_active = appearance.tray_icon(false, false)?;
        let icon_paused = appearance.tray_icon(true, false)?;

        let toggle_item = MenuItem::new(t.tray_pause, true, None);
        let pause10_item = MenuItem::new(t.tray_pause_10, true, None);
        let quit_item = MenuItem::new(t.tray_quit, true, None);
        let toggle_id = toggle_item.id().clone();
        let pause10_id = pause10_item.id().clone();
        let quit_id = quit_item.id().clone();

        let menu = Menu::new();
        menu.append(&pause10_item).map_err(|e| e.to_string())?;
        menu.append(&toggle_item).map_err(|e| e.to_string())?;
        // A rule before Quit. The two above it are reversible in a click; this one ends the
        // session, and putting it flush against them invites the wrong one.
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&quit_item).map_err(|e| e.to_string())?;

        let build = |guid: Option<u128>| {
            let builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu.clone()))
                .with_icon(icon_active.clone())
                .with_tooltip(t.tray_tooltip)
                .with_menu_on_left_click(false);
            match guid {
                Some(guid) => builder.with_guid(guid),
                None => builder,
            }
            .build()
            .map_err(|e| e.to_string())
        };
        let guid = tray_guid().filter(|_| ours);
        if let Some(guid) = guid {
            clear_ghost(guid);
        }
        let mut icon = build(guid)?;
        // Should the shell ever refuse the fixed identity, an icon without it beats no icon. Only
        // when the taskbar is up: before it is, every icon fails and waits for it alike.
        if guid.is_some() && icon.rect().is_none() && taskbar_is_up() {
            icon = build(None)?;
        }

        let tray = Self {
            icon,
            icon_active,
            icon_paused,
            appearance,
            toggle_item,
            pause10_item,
            quit_item,
            toggle_id,
            pause10_id,
            quit_id,
            state,
            news: std::cell::Cell::new(false),
        };
        if tray.is_paused() {
            tray.sync_visuals(t);
        }
        Ok(tray)
    }

    /// Re-labels the menu and tooltip after the user picks a different interface language, so the
    /// tray doesn't keep speaking the previous one until the app is restarted.
    pub fn relabel(&self, t: &'static Strings) {
        self.pause10_item.set_text(t.tray_pause_10);
        self.quit_item.set_text(t.tray_quit);
        self.sync_visuals(t);
    }

    /// Called on Windows appearance/display notifications also with no window open.
    /// Build both states before replacing either; a failed allocation leaves the old pair intact.
    pub fn refresh_appearance(&mut self, t: &'static Strings) -> Result<(), String> {
        let appearance = crate::icons::Appearance::current();
        if appearance == self.appearance { return Ok(()); }
        let active = appearance.tray_icon(false, false)?;
        let paused = appearance.tray_icon(true, false)?;
        self.icon_active = active;
        self.icon_paused = paused;
        self.appearance = appearance;
        self.sync_visuals(t);
        Ok(())
    }

    fn sync_visuals(&self, t: &'static Strings) {
        let paused = self.state != PauseState::Active;
        crate::typing_watch::set_paused(paused);
        PAUSED_UNTIL.store(self.state.until(), Ordering::Release);
        let (label, icon) = if paused { (t.tray_resume, &self.icon_paused) } else { (t.tray_pause, &self.icon_active) };
        self.toggle_item.set_text(label);
        // The dot is drawn only while there is news, once per update and for as long as the window
        // stays closed; the two plain icons are the ones worth keeping.
        let news = self.news.get();
        let shown = if news { self.appearance.tray_icon(paused, true).ok() } else { None };
        let _ = self.icon.set_icon(Some(shown.unwrap_or_else(|| icon.clone())));
        let tooltip = if news { t.tray_tooltip_news } else { t.tray_tooltip };
        let _ = self.icon.set_tooltip(Some(tooltip));
    }

    /// The dot on the icon and the tooltip that say «Novedades» is waiting. Only for a start in the
    /// tray: a window that opens shows the card itself, and the dot goes the moment it does.
    pub fn set_news(&self, news: bool, t: &'static Strings) {
        if self.news.replace(news) != news {
            self.sync_visuals(t);
        }
    }

    /// Whether expansions are paused, for the window that says so in its title.
    ///
    /// The tray is where this lives — it owns the timed pause, the icon and the menu label — so the
    /// window asks rather than keeping a second copy that could disagree with the icon beside the
    /// clock. See [`crate::app::AppState::paused`].
    pub fn is_paused(&self) -> bool {
        self.state != PauseState::Active
    }

    pub fn pause_timed(&mut self, t: &'static Strings) {
        self.state = PauseState::PausedTimed(Instant::now() + PAUSE_DURATION);
        self.sync_visuals(t);
    }

    pub fn toggle(&mut self, t: &'static Strings) {
        self.state = match self.state {
            PauseState::Active => PauseState::PausedIndefinite,
            PauseState::PausedIndefinite | PauseState::PausedTimed(_) => PauseState::Active,
        };
        self.sync_visuals(t);
    }

    /// When a running timed pause is due to end, if one is running at all.
    ///
    /// The only thing left in this app that needs a clock rather than an event, and therefore the
    /// only timer there is while no window is open.
    pub fn timed_pause_deadline(&self) -> Option<Instant> {
        match self.state {
            PauseState::PausedTimed(until) => Some(until),
            _ => None,
        }
    }

    /// Ends a timed pause once it elapses, resyncing the toggle label.
    pub fn tick(&mut self, t: &'static Strings) {
        if let PauseState::PausedTimed(until) = self.state
            && Instant::now() >= until
        {
            self.state = PauseState::Active;
            self.sync_visuals(t);
        }
    }

    /// Whether `id` is the Quit item. Asked separately from [`Self::handle_menu_id`] because quitting is
    /// not a state change on the tray — it is the end of the program, and the app has to own that.
    pub fn is_quit(&self, id: &MenuId) -> bool {
        *id == self.quit_id
    }

    /// The Quit item's id, for [`spawn_event_pumps`] — which recognises it without the app's help
    /// so that Quit works even when no frame is running.
    pub fn quit_id(&self) -> MenuId {
        self.quit_id.clone()
    }

    /// Acts on the pause items; anything else is not ours.
    pub fn handle_menu_id(&mut self, id: &MenuId, t: &'static Strings) {
        if *id == self.pause10_id {
            self.pause_timed(t);
        } else if *id == self.toggle_id {
            self.toggle(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tray_icon::{Rect, TrayIconId};

    #[test]
    fn only_a_finished_left_click_wakes_khipu() {
        let (id, position, rect) = (TrayIconId::new("tray"), Default::default(), Rect::default());
        let click = |button, button_state| TrayIconEvent::Click { id: id.clone(), position, rect, button, button_state, activation_token: None };
        assert!(opens_the_window(&click(MouseButton::Left, MouseButtonState::Up)));
        for other in [
            click(MouseButton::Left, MouseButtonState::Down),
            click(MouseButton::Right, MouseButtonState::Up),
            TrayIconEvent::Enter { id: id.clone(), position, rect },
            TrayIconEvent::Move { id: id.clone(), position, rect },
            TrayIconEvent::Leave { id: id.clone(), position, rect },
        ] {
            assert!(!opens_the_window(&other), "{other:?}");
        }
    }

    #[test]
    fn a_pause_goes_on_in_the_copy_that_comes_back() {
        let told = |state: PauseState| PauseState::of([format!("{PAUSED_ARGUMENT}{}", state.until())]);
        assert_eq!(told(PauseState::Active), PauseState::Active);
        assert_eq!(told(PauseState::PausedIndefinite), PauseState::PausedIndefinite);
        let soon = Instant::now() + Duration::from_secs(60);
        let PauseState::PausedTimed(until) = told(PauseState::PausedTimed(soon)) else { panic!("It was paused") };
        assert!(until <= soon + Duration::from_millis(5) && until + Duration::from_secs(1) > soon);
        assert_eq!(told(PauseState::PausedTimed(Instant::now())), PauseState::Active, "over while it was away");
        for broken in ["--paused-until=", "--paused-until=-1", "--tray"] {
            assert_eq!(PauseState::of([broken.to_owned()]), PauseState::Active, "{broken}");
        }
    }
}
