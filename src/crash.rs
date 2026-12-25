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

//! What brings the expansions back when Khipu dies: the same program, started again in the tray.
//!
//! Whatever ends the process by mistake, a panic on any thread or a fault in a driver, starts
//! `Khipu.exe --tray --after-crash=<n>` on its way out. The new one waits for the old one's place
//! (`crate::instance`) and opens no window, so what broke a window cannot break it again.
//!
//! Invariants: at most [`MOST`] in a row, counted in the argument, each of them having lasted less
//! than [`CALM`]; after that it says what happened and stays closed. **Nothing is written anywhere**:
//! a panic's message can quote what somebody was typing, so it is only ever shown, and only then.
//!
//! What the person chose and no file keeps, the pause, goes along in another argument. Once Khipu is on
//! its way out ([`disarm`]) or Windows is shutting down, nothing starts it again.
//!
//! Not here: a window that stops drawing while the program goes on (`crate::shell::graphics`), which
//! ends here only when nothing else worked.

use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

const ARGUMENT: &str = "--after-crash=";
const MOST: u32 = 3;
/// Having lasted this long, what ended it now has nothing to do with the last time.
const CALM: Duration = Duration::from_secs(10 * 60);
/// How long the dying thread waits for the other one to have started the program.
const PATIENCE: Duration = Duration::from_secs(5);

/// How many times in a row it has been started by a crash, this one included, if it was one.
/// Unreadable counts as the last time: the one thing this must never do is go on for ever.
pub fn count(arguments: impl IntoIterator<Item = String>) -> Option<u32> {
    let count = arguments.into_iter().find_map(|a| a.strip_prefix(ARGUMENT).map(str::to_owned))?;
    Some(count.parse().unwrap_or(MOST))
}

/// The number the next one carries. `None` when there should be no next one.
fn next(count: u32, lasted: Duration) -> Option<u32> {
    if lasted >= CALM { Some(1) } else { (count < MOST).then_some(count + 1) }
}

/// Asks for the new one, and is told whether it is on its way.
struct Relaunch(Sender<Sender<bool>>);

static RELAUNCH: OnceLock<Relaunch> = OnceLock::new();
static LEAVING: AtomicBool = AtomicBool::new(false);

/// Khipu was told to go: from here on nothing brings it back, however it ends.
pub fn disarm() {
    LEAVING.store(true, Ordering::Release);
}

fn is_leaving() -> bool {
    LEAVING.load(Ordering::Acquire) || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0
}

/// From here on nothing ends Khipu without starting it again. `count` is what [`count`] said,
/// `carry` is what the next one has to be told besides, and `say` shows a panic to the person when
/// it has to stay closed.
pub fn arm(
    count: Option<u32>,
    carry: impl Fn() -> Option<String> + Send + 'static,
    say: impl Fn(&std::panic::PanicHookInfo) + Send + Sync + 'static,
) {
    let count = count.unwrap_or(0);
    let Ok(exe) = std::env::current_exe() else { return };
    arm_with(count, say, move |n| {
        let mut again = Command::new(&exe);
        again.arg("--tray").arg(format!("{ARGUMENT}{n}")).args(carry());
        again
    });
}

fn arm_with(
    count: u32,
    say: impl Fn(&std::panic::PanicHookInfo) + Send + Sync + 'static,
    command: impl Fn(u32) -> Command + Send + 'static,
) {
    // A thread of its own does it: the one that is dying may have no stack left to do it with.
    let (ask, asked) = channel();
    let born = Instant::now();
    let waiting = std::thread::Builder::new()
        .name("after-crash".into())
        .spawn(move || answer(&asked, || next(count, born.elapsed()).is_some_and(|n| command(n).spawn().is_ok())));
    if waiting.is_err() || RELAUNCH.set(Relaunch(ask)).is_err() {
        return;
    }
    std::panic::set_hook(Box::new(move |panic| {
        end_and_return();
        if !is_leaving() {
            say(panic);
        }
    }));
    unsafe { SetUnhandledExceptionFilter(Some(fault)) };
}

/// Every time it is asked, and not only the first: one that was refused for coming too soon after the
/// last is followed by the rest of the day.
fn answer(asked: &Receiver<Sender<bool>>, start: impl Fn() -> bool) {
    while let Ok(answer) = asked.recv() {
        let _ = answer.send(start());
    }
}

/// Ends Khipu here and now and starts it again in the tray. Comes back only if it has done so too
/// many times already, or if Khipu was going anyway.
pub fn end_and_return() {
    if is_leaving() {
        return;
    }
    let Some(Relaunch(ask)) = RELAUNCH.get() else { return };
    let (answer, answered) = channel();
    if ask.send(answer).is_ok() && answered.recv_timeout(PATIENCE).unwrap_or(false) {
        // At once: until it is gone the keyboard goes through a hook that nobody answers.
        let _ = unsafe { TerminateProcess(GetCurrentProcess(), 101) };
    }
}

unsafe extern "system" fn fault(_: *const EXCEPTION_POINTERS) -> i32 {
    end_and_return();
    const CONTINUE_SEARCH: i32 = 0;
    CONTINUE_SEARCH
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    #[test]
    fn the_count_travels_in_the_argument() {
        let count = |args: &[&str]| count(args.iter().map(|a| a.to_string()));
        assert_eq!(count(&["Khipu.exe", "--tray"]), None);
        assert_eq!(count(&["Khipu.exe", "--tray", "--after-crash=2"]), Some(2));
        for broken in ["--after-crash=", "--after-crash=-1", "--after-crash=99999999999", "--after-crash=x"] {
            assert_eq!(next(count(&[broken]).unwrap_or(0), Duration::ZERO), None, "{broken}");
        }
    }

    #[test]
    fn it_never_comes_back_more_than_three_times_in_ten_minutes() {
        let soon = Duration::from_secs(1);
        let mut count = 0;
        let mut times = 0;
        while let Some(n) = next(count, soon) {
            count = n;
            times += 1;
        }
        assert_eq!(times, MOST);
        assert_eq!(next(count, CALM), Some(1), "but a crash the next day is a first one");
    }

    #[test]
    fn refused_for_coming_too_soon_it_still_comes_back_from_the_next_one() {
        let (ask, asked) = channel();
        let lasted = std::sync::Arc::new(std::sync::Mutex::new(Duration::ZERO));
        let clock = lasted.clone();
        std::thread::spawn(move || answer(&asked, || next(MOST, clock.lock().map_or(Duration::ZERO, |lasted| *lasted)).is_some()));
        let again = || {
            let (answer, answered) = channel();
            ask.send(answer).is_ok() && answered.recv_timeout(PATIENCE).unwrap_or(false)
        };
        assert!(!again());
        if let Ok(mut lasted) = lasted.lock() {
            *lasted = CALM;
        }
        assert!(again());
    }

    const NO_WINDOW: u32 = 0x0800_0000;
    const MARK: &str = "KHIPU_TEST_AFTER_CRASH";

    /// This very program, running one of the ignored tests below in a process of its own.
    fn run(test: &str, mark: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap_or_else(|e| panic!("{e}")));
        command.args(["--ignored", "--exact", &format!("crash::tests::{test}")]).env(MARK, mark).creation_flags(NO_WINDOW);
        command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        command
    }

    fn mark() -> Option<String> {
        std::env::var(MARK).ok()
    }

    #[test]
    fn a_panic_and_a_fault_both_start_it_again() {
        for how in ["dies_of_a_panic", "dies_of_a_fault"] {
            let mark = std::env::temp_dir().join(format!("khipu-{how}-{}", std::process::id()));
            let status = run(how, &mark.to_string_lossy()).status().unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(status.code(), Some(101), "{how}");
            let until = Instant::now() + Duration::from_secs(20);
            while !mark.exists() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(std::fs::read_to_string(&mark).ok().as_deref(), Some("1"), "{how}");
            let _ = std::fs::remove_file(mark);
        }
    }

    fn armed() -> bool {
        let Some(mark) = mark() else { return false };
        arm_with(0, |_| {}, move |n| {
            let mut again = run("comes_back", &mark);
            again.env("KHIPU_TEST_COUNT", n.to_string());
            again
        });
        true
    }

    #[test]
    fn told_to_go_it_goes() {
        let status = run("goes", "").status().unwrap_or_else(|e| panic!("{e}"));
        assert!(status.success(), "ended to be started again");
    }

    #[test]
    #[ignore = "run by told_to_go_it_goes"]
    fn goes() {
        if armed() {
            disarm();
            end_and_return();
        }
    }

    #[test]
    #[ignore = "run by a_panic_and_a_fault_both_start_it_again"]
    fn dies_of_a_panic() {
        assert!(!armed(), "as it should");
    }

    #[test]
    #[ignore = "run by a_panic_and_a_fault_both_start_it_again"]
    fn dies_of_a_fault() {
        if armed() {
            unsafe { std::arch::asm!("ud2") };
        }
    }

    #[test]
    #[ignore = "run by a_panic_and_a_fault_both_start_it_again"]
    fn comes_back() {
        if let (Some(mark), Ok(count)) = (mark(), std::env::var("KHIPU_TEST_COUNT")) {
            // Whole or not there: the one waiting for it reads it as soon as it exists.
            let writing = format!("{mark}.new");
            let _ = std::fs::write(&writing, count);
            let _ = std::fs::rename(writing, mark);
        }
    }
}
