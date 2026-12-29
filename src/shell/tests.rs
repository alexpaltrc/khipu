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

//! The life of the process with GPUI's own test platform: no window on the screen, no thread of the
//! engine, and a clock that is moved by hand.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use tray_icon::TrayIconEvent;
use windows::Win32::Foundation::HWND;

use super::*;
use crate::app::launcher::{Outcome, Session};
use crate::app::{Status, sample};
use crate::theme::ThemeMode;
use crate::typing_watch::Hold;

thread_local! {
    /// What was asked of the graphics device: `true` to take it, `false` to let it go.
    static ASKED: std::cell::RefCell<Vec<bool>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn signals(tray: Receiver<TrayIconEvent>, menu: Receiver<tray_icon::menu::MenuEvent>, questions: Receiver<Questions>) -> Signals {
    Signals { tray: TrayEvents { tray, menu }, questions, theme: None, asked: Asked::default(), landing: Landing::new(Wake::default()) }
}

struct Bench {
    cx: TestAppContext,
    shell: gpui::Entity<Shell>,
    gave_up: Rc<Cell<bool>>,
    health: Rc<Cell<Health>>,
    _senders: (Sender<TrayIconEvent>, Sender<tray_icon::menu::MenuEvent>, Sender<Questions>),
}

impl Bench {
    /// Started in the tray, as at login.
    fn new(name: &str) -> Self {
        let cx = TestAppContext::single();
        let folder = std::env::temp_dir().join(format!("khipu-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::create_dir_all(&folder);
        ASKED.take();
        let (tray, tray_events) = channel();
        let (menu, menu_events) = channel();
        let (ask, questions) = channel();
        let signals = signals(tray_events, menu_events, questions);
        let gave_up = Rc::new(Cell::new(false));
        let end = gave_up.clone();
        let health = Rc::new(Cell::new(Health::default()));
        let told = health.clone();
        let outside = Outside { start_again: Box::new(move || end.set(true)), say: Box::new(|_| ()), health: Box::new(move || told.get()) };
        let lease = graphics::Lease::new(|_, request| {
            ASKED.with_borrow_mut(|asked| asked.push(matches!(request, WindowingRequest::Windowed(_))));
            Task::ready(Ok(()))
        });
        let shell = cx.update(|cx| cx.new(|cx| Shell::new(sample(name, &[";a", ";b"]), signals, None, lease, folder, outside, cx)));
        Self { cx, shell, gave_up, health, _senders: (tray, menu, ask) }
    }

    fn shell<R>(&self, with: impl FnOnce(&mut Shell, &mut Context<Shell>) -> R) -> R {
        let done = self.cx.update(|cx| self.shell.update(cx, with));
        self.cx.run_until_parked();
        done
    }

    fn windows(&self) -> usize {
        self.cx.windows().len()
    }

    /// X, or Alt+F4.
    fn close(&self) {
        for window in self.cx.windows() {
            // The launcher is asked, and answers by itself.
            if self.session().is_some() {
                assert!(!VisualTestContext::from_window(window, &self.cx).simulate_close());
            } else {
                let _ = self.cx.update(|cx| cx.update_window(window, |_, window, _| window.remove_window()));
            }
        }
        self.cx.run_until_parked();
    }

    /// Time goes by with the screen refreshing, as it does.
    fn wait(&self, time: Duration) {
        const STEP: Duration = Duration::from_millis(500);
        for _ in 0..time.as_millis() / STEP.as_millis() {
            self.cx.advance_clock(STEP);
            self.cx.run_until_parked_with_frame();
        }
    }

    fn launch(&self) {
        self.shell(|shell, cx| {
            let entries = shell.khipu.model.read(cx).list_all();
            shell.open_launcher(HWND::default(), Some(Hold::begin(0)), cx, async move { Session::search(crate::i18n::Lang::Es, ";".into(), entries, None, None, 0) });
        });
    }

    fn session(&self) -> Option<gpui::Entity<Session>> {
        self.shell.read_with(&self.cx, |shell, _| shell.launcher.as_ref().and_then(|launch| launch.session()))
    }
}

#[test]
fn khipu_starts_without_a_window_and_without_the_graphics_device() {
    let bench = Bench::new("start");
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 0);
    assert!(ASKED.take().is_empty());
    assert!(!bench.shell(|shell, _| shell.graphics.is_held()));
}

#[test]
fn closing_the_window_leaves_khipu_and_the_next_one_opens_on_the_same_model() {
    let bench = Bench::new("again");
    bench.shell(|shell, cx| shell.show(cx));
    assert_eq!(bench.windows(), 1);
    assert!(VisualTestContext::from_window(bench.cx.windows()[0], &bench.cx).update(|window, _| window.is_window_active()), "shown and in front");
    bench.shell(|shell, cx| shell.khipu.change(cx, |model| model.search = "hola".into()));
    // Asking for it again brings the same one up.
    bench.shell(|shell, cx| shell.show(cx));
    assert_eq!(bench.windows(), 1);
    bench.close();
    assert_eq!(bench.windows(), 0);
    assert!(bench.shell(|shell, _| !shell.main.is_open()));
    bench.shell(|shell, cx| shell.show(cx));
    assert_eq!(bench.windows(), 1);
    assert_eq!(bench.shell(|shell, cx| shell.khipu.model.read(cx).search.clone()), "hola");
}

#[test]
fn the_window_opens_where_it_was_left() {
    let bench = Bench::new("place");
    bench.shell(|shell, cx| shell.show(cx));
    let window = VisualTestContext::from_window(bench.cx.windows()[0], &bench.cx);
    window.simulate_resize(gpui::size(gpui::px(900.0), gpui::px(600.0)));
    bench.close();
    // From the file, as the next Khipu will.
    let folder = bench.shell(|shell, _| shell.main.folder().to_owned());
    bench.shell(|shell, _| shell.main = main_window::Main::new(folder));
    bench.shell(|shell, cx| shell.show(cx));
    let mut window = VisualTestContext::from_window(bench.cx.windows()[0], &bench.cx);
    assert_eq!(window.update(|window, _| window.viewport_size()), gpui::size(gpui::px(900.0), gpui::px(600.0)));
}

#[test]
fn the_graphics_device_is_let_go_ten_minutes_after_the_last_window() {
    let bench = Bench::new("lease");
    let minutes = |n: u64| Duration::from_secs(n * 60);
    bench.shell(|shell, cx| shell.show(cx));
    bench.close();
    bench.wait(minutes(9));
    // Opened again before that: it was still there, and the count starts over.
    bench.shell(|shell, cx| shell.show(cx));
    bench.wait(minutes(11));
    assert_eq!(ASKED.with_borrow(|asked| asked.clone()), [true]);
    bench.close();
    bench.wait(minutes(9));
    assert!(bench.shell(|shell, _| shell.graphics.is_held()));
    bench.wait(minutes(2));
    assert!(!bench.shell(|shell, _| shell.graphics.is_held()));
    bench.shell(|shell, cx| shell.show(cx));
    assert_eq!(ASKED.take(), [true, false, true]);
    assert_eq!(bench.windows(), 1);
    assert!(!bench.gave_up.get());
}

/// With no other reason to draw anything: only the watch changed.
#[test]
fn a_window_that_is_open_hears_that_typing_stopped() {
    let bench = Bench::new("health");
    bench.shell(|shell, cx| shell.show(cx));
    let told = Rc::new(Cell::new(0));
    let (count, model) = (told.clone(), bench.shell(|shell, _| shell.khipu.model.clone()));
    let _watching = bench.cx.update(|cx| cx.observe(&model, move |_, _| count.set(count.get() + 1)));
    let after = |health| {
        bench.health.set(health);
        bench.shell(|shell, cx| shell.collect(cx));
        (told.take(), bench.shell(|shell, cx| shell.khipu.model.read(cx).status()))
    };
    assert_eq!(after(Health { failed: false, yielded: true }), (1, Status::Paused));
    assert_eq!(after(Health { failed: false, yielded: true }), (0, Status::Paused), "nothing new, nothing said");
    assert_eq!(after(Health { failed: true, yielded: false }), (1, Status::Failed));
}

#[test]
fn choosing_a_theme_dresses_every_window() {
    let bench = Bench::new("theme");
    bench.shell(|shell, cx| shell.show(cx));
    let worn = |bench: &Bench| {
        // One theme takes a moment to turn into the next.
        bench.cx.advance_clock(Duration::from_millis(300));
        bench.cx.run_until_parked();
        bench.cx.read(|cx| khipu_kit::Theme::of(cx).palette)
    };
    bench.shell(|shell, cx| shell.khipu.change(cx, |model| model.set_theme_mode(ThemeMode::Dark)));
    let dark = worn(&bench);
    bench.shell(|shell, cx| shell.khipu.change(cx, |model| model.set_theme_mode(ThemeMode::Light)));
    // A contrast theme on this computer wins over both.
    if !dark.contrast {
        assert!(!dark.light && worn(&bench).light);
    }
}

#[test]
fn the_launcher_opens_ready_to_type_and_closes_with_what_was_decided() {
    let bench = Bench::new("launcher");
    bench.launch();
    assert_eq!(bench.windows(), 1);
    let mut window = VisualTestContext::from_window(bench.cx.windows()[0], &bench.cx);
    assert!(window.update(|window, cx| window.is_window_active() && window.focused(cx).is_some()));
    assert!(bench.shell(|shell, _| shell.launcher.as_ref().is_some_and(|launch| !launch.is_holding())));
    // Nothing found, and a new expansion is made of it, in the main window.
    let session = bench.session().unwrap_or_else(|| panic!("no session"));
    bench.cx.update(|cx| session.update(cx, |_, cx| cx.emit(Outcome::Create(";nueva".into()))));
    bench.cx.run_until_parked();
    assert!(bench.session().is_none());
    assert_eq!(bench.windows(), 1, "the main one now");
    assert!(bench.shell(|shell, cx| shell.main.is_open() && matches!(shell.khipu.model.read(cx).view, View::Edit(_))));
}

#[test]
fn the_launcher_is_as_tall_as_what_it_shows() {
    let bench = Bench::new("tall");
    let wrong = |bench: &Bench| {
        let session = bench.session().unwrap_or_else(|| panic!("no session"));
        let mut window = VisualTestContext::from_window(bench.cx.windows()[0], &bench.cx);
        window.update(|window, cx| (window.viewport_size(), crate::screens::launcher::size(session.read(cx), cx)))
    };
    bench.launch();
    let (is, wanted) = wrong(&bench);
    assert_eq!(is, wanted);
    // Nowhere to write: the notice takes the place of the search, and is measured as it is drawn.
    let session = bench.session().unwrap_or_else(|| panic!("no session"));
    bench.cx.update(|cx| session.update(cx, |_, cx| cx.emit(Outcome::Insert("a".into()))));
    bench.cx.run_until_parked_with_frame();
    bench.cx.run_until_parked();
    let (is, wanted) = wrong(&bench);
    assert_eq!(is, wanted);
    assert!(bench.cx.read(|cx| session.read(cx).tall.is_some()));
}

#[test]
fn the_launcher_goes_when_the_person_does() {
    let bench = Bench::new("leaves");
    // The shortcut again, before it was even there.
    bench.cx.update(|cx| {
        bench.shell.update(cx, |shell, cx| {
            shell.open_launcher(HWND::default(), None, cx, async { Session::default() });
            shell.finish(Outcome::Dismiss, cx);
        })
    });
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 0);
    // A click somewhere else.
    bench.launch();
    assert_eq!(bench.windows(), 1);
    VisualTestContext::from_window(bench.cx.windows()[0], &bench.cx).deactivate_window();
    bench.cx.run_until_parked();
    assert_eq!(bench.windows(), 0);
    // And Alt+F4, which it answers by leaving in order.
    bench.launch();
    bench.close();
    assert_eq!(bench.windows(), 0);
    assert!(bench.session().is_none());
}

#[test]
fn frames_that_go_on_failing_end_in_a_new_start_and_one_alone_does_not() {
    let bench = Bench::new("failing");
    bench.shell(|shell, cx| shell.show(cx));
    let fail = || {
        graphics::fail_a_frame();
        bench.shell(|shell, cx| shell.hear_failures(cx));
    };
    fail();
    bench.wait(Duration::from_secs(20));
    assert!(!bench.gave_up.get());
    fail();
    for _ in 0..20 {
        graphics::fail_a_frame();
        bench.wait(Duration::from_secs(1));
    }
    assert!(bench.gave_up.get());
}

#[test]
fn a_window_that_never_draws_ends_in_a_new_start() {
    let bench = Bench::new("frozen");
    bench.shell(|shell, cx| shell.show(cx));
    // The clock moves and no frame ever comes.
    for _ in 0..12 {
        bench.cx.advance_clock(Duration::from_secs(1));
        bench.cx.run_until_parked();
    }
    bench.wait(Duration::from_secs(1));
    assert!(bench.gave_up.get());
    // And if Khipu is still there, it is without a window and without that device.
    assert_eq!(bench.windows(), 0);
    assert!(!bench.shell(|shell, _| shell.graphics.is_held()));
}

/// How each screen reaches the model, and how it is made anew with the window.
#[test]
fn the_page_follows_the_model() {
    let bench = Bench::new("pages");
    bench.shell(|shell, cx| shell.khipu.change(cx, |model| model.settings.folders.insert("x".to_owned())));
    bench.shell(|shell, cx| shell.show(cx));
    for view in [View::Tips, View::FolderOptions("x".into()), View::Onboarding, View::List] {
        let kind = std::mem::discriminant(&view);
        bench.shell(|shell, cx| shell.khipu.change(cx, |model| model.view = view));
        let shown = bench.shell(|shell, cx| shell.main.handle().and_then(|main| main.read_with(cx, |main, _| main.kind()).ok()));
        assert_eq!(shown, Some(kind));
    }
}

/// The same on the real Windows, with a window that is never shown: the device is taken and let go,
/// and the window has everything it is given by its `HWND`.
#[test]
#[ignore = "takes the graphics device; run alone"]
fn on_the_real_windows_the_window_is_ready_before_it_is_seen() {
    let passed = Rc::new(Cell::new(false));
    let pass = passed.clone();
    gpui_platform::application().with_windowing(WindowingRequest::Headless).with_quit_mode(QuitMode::Explicit).run(move |cx| {
        let state = sample("real", &[";a"]);
        let folder = state.backups_dir.clone();
        let outside = Outside { start_again: Box::new(|| panic!("no frames")), say: Box::new(|text| panic!("{text}")), health: Box::new(Health::default) };
        let signals = signals(channel().1, channel().1, channel().1);
        let shell = cx.new(|cx| Shell::new(state, signals, None, graphics::Lease::new(App::request_windowing), folder, outside, cx));
        cx.spawn(async move |cx| {
            for _ in 0..2 {
                open_and_close(&shell, cx).await.unwrap_or_else(|e| panic!("{e}"));
            }
            pass.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(passed.get());
}

async fn open_and_close(shell: &gpui::Entity<Shell>, cx: &mut gpui::AsyncApp) -> gpui::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, IsWindow, IsWindowVisible, WS_EX_TOPMOST};
    let taken = shell.update(cx, |shell, cx| shell.take_graphics(cx));
    taken.await?;
    let opening = shell.update(cx, |shell, cx| {
        let (khipu, options) = (shell.khipu.clone(), shell.main_window_options(cx));
        cx.open_window(options, move |window, cx| cx.new(|cx| crate::screens::main_window::MainWindow::new(&khipu, window, cx)))
    });
    let handle = opening.await?;
    let hwnd = handle.update(cx, |_, window, cx| {
        shell.update(cx, |shell, cx| shell.main_window_opened(handle, window, cx));
        hwnd_of(window)
    })?;
    let hwnd = hwnd.unwrap_or_else(|| panic!("no HWND"));
    assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
    assert!(shell.update(cx, |shell, _| shell.main.wears_icons()));
    assert_eq!(unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_TOPMOST.0 as isize, 0);
    handle.update(cx, |_, window, _| window.remove_window())?;
    cx.background_executor().timer(Duration::from_millis(200)).await;
    assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    assert!(!shell.update(cx, |shell, _| shell.main.is_open()));
    let gone = cx.update(|cx| cx.request_windowing(WindowingRequest::Headless));
    gone.await?;
    shell.update(cx, |shell, _| shell.graphics = graphics::Lease::new(App::request_windowing));
    Ok(())
}
