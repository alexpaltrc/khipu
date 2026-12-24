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


//! Input for the preview build when it is open behind everything: what a screenshot needs pressed,
//! read from a file. Nothing here runs in the app people install.

use eframe::egui;

/// The preview build, opened behind everything for screenshots, takes its clicks from
/// `preview-clicks.txt` beside the exe: one `x,y` per line, in window pixels. Windows cannot
/// deliver them: off-screen, the real cursor is never over the window, every synthetic move is
/// followed by a leave, and winit drops a press that arrives without a position. Each click is
/// spread over frames as a hand would make it: move and press, release, then away.
pub(crate) fn studio_clicks(ctx: &egui::Context, raw_input: &mut egui::RawInput) {
    use std::collections::VecDeque;
    use std::sync::Mutex;
    static QUEUE: Mutex<VecDeque<Vec<egui::Event>>> = Mutex::new(VecDeque::new());

    raw_input.events.retain(|e| !matches!(e, egui::Event::PointerGone | egui::Event::PointerButton { .. }));
    let Ok(mut queue) = QUEUE.lock() else { return };
    let file = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("preview-clicks.txt")));
    let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
    if let (Some(file), Some(text)) = (file, text) {
        let _ = std::fs::remove_file(&file);
        let ppp = ctx.pixels_per_point();
        for line in text.lines() {
            // `t:` and the rest of the line is typed, into whatever has the focus.
            if let Some(typed) = line.strip_prefix("t:") {
                queue.push_back(vec![egui::Event::Text(typed.to_owned())]);
                continue;
            }
            // `blur` is the window losing the focus, as to Alt+Tab, with no release to follow.
            if line == "blur" {
                queue.push_back(vec![egui::Event::WindowFocused(false)]);
                continue;
            }
            // `o:` holds text from another program over the window, `o:text` lets it go there,
            // and `o-` carries it away again: what OLE would tell Khipu of a real drag.
            if let Some(held) = line.strip_prefix("o:") {
                crate::textdrop::studio(&super::wake_of(ctx), Some(held));
                continue;
            }
            if line == "o-" {
                crate::textdrop::studio(&super::wake_of(ctx), None);
                continue;
            }
            // `p:` and the rest of the line is pasted, as Ctrl+V arrives: one `Paste`, no key.
            // `\n` in it stands for a line break.
            if let Some(pasted) = line.strip_prefix("p:") {
                queue.push_back(vec![egui::Event::Paste(pasted.replace("\\n", "\n"))]);
                continue;
            }
            // `k:Name` presses and releases one key, by egui's name for it: `k:Tab`, `k:Enter`;
            // `k:Ctrl+S` holds Ctrl through it.
            let chord = line.strip_prefix("k:").map(|name| {
                let name = name.trim();
                match name.strip_prefix("Ctrl+") {
                    // As Windows sends it: Ctrl, which egui also counts as its command key.
                    Some(rest) => (rest, egui::Modifiers::CTRL | egui::Modifiers::COMMAND),
                    None => (name, egui::Modifiers::NONE),
                }
            });
            if let Some((key, modifiers)) = chord.and_then(|(name, mods)| Some((egui::Key::from_name(name)?, mods))) {
                let event = |pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                };
                queue.push_back(vec![event(true)]);
                queue.push_back(vec![event(false)]);
                continue;
            }
            // `s:x,y,dy` turns the wheel over a point: a positive `dy` scrolls down, in pixels.
            if let Some(wheel) = line.strip_prefix("s:") {
                let n: Vec<f32> = wheel.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if let [x, y, dy] = n[..] {
                    let pos = egui::pos2(x / ctx.pixels_per_point(), y / ctx.pixels_per_point());
                    queue.push_back(vec![egui::Event::PointerMoved(pos)]);
                    queue.push_back(vec![egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -dy / ctx.pixels_per_point()),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    }]);
                }
                continue;
            }
            // `m:x,y` only moves there: a press held by `d:` is carried along, a drag caught midway.
            if let Some(rest) = line.strip_prefix("m:") {
                let n: Vec<f32> = rest.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if let [x, y] = n[..] {
                    queue.push_back(vec![egui::Event::PointerMoved(egui::pos2(x / ppp, y / ppp))]);
                }
                continue;
            }
            // `d:x,y` presses there and holds; `u:x,y` moves there and lets go — a press held, or
            // one dragged off what it was on.
            let held = line.strip_prefix("d:").map(|rest| (rest, true));
            if let Some((rest, pressed)) = held.or_else(|| line.strip_prefix("u:").map(|rest| (rest, false))) {
                let n: Vec<f32> = rest.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                if let [x, y] = n[..] {
                    let pos = egui::pos2(x / ppp, y / ppp);
                    queue.push_back(vec![egui::Event::PointerMoved(pos)]);
                    queue.push_back(vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }]);
                }
                continue;
            }
            // `r:x,y` is the same click with the right button: a row's menu.
            let (line, which) = match line.strip_prefix("r:") {
                Some(rest) => (rest, egui::PointerButton::Secondary),
                None => (line, egui::PointerButton::Primary),
            };
            let mut xy = line.split(',').filter_map(|n| n.trim().parse::<f32>().ok());
            let (Some(x), Some(y)) = (xy.next(), xy.next()) else { continue };
            let pos = egui::pos2(x / ppp, y / ppp);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: which,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            queue.push_back(vec![egui::Event::PointerMoved(pos)]);
            queue.push_back(vec![button(true)]);
            queue.push_back(vec![button(false)]);
            queue.push_back(vec![]);
            queue.push_back(vec![]);
            queue.push_back(vec![egui::Event::PointerMoved(egui::pos2(2.0, raw_input.screen_rect.map_or(2.0, |r| r.max.y - 2.0)))]);
        }
    }
    if let Some(step) = queue.pop_front() {
        raw_input.events.extend(step);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
}
