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

//! Where the main window was: remembered in a file of Khipu's own folder, and turned into a place on
//! the screens there are now.
//!
//! **Not here:** the rule for what fits a screen (`crate::display::fit`).

use std::path::{Path, PathBuf};

use gpui::{App, Bounds, DisplayId, Pixels, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

use crate::display;

const FILE: &str = "window.json";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Place {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
    /// The screen it is on, by the name Windows gives it.
    #[serde(default)]
    screen: Option<String>,
}

impl Place {
    /// Where the window is now, or where it goes back to if it is maximized.
    pub fn of(window: &Window, cx: &App) -> Self {
        let place = window.window_bounds();
        let Bounds { origin, size } = place.get_bounds();
        Self {
            x: origin.x.into(),
            y: origin.y.into(),
            width: size.width.into(),
            height: size.height.into(),
            maximized: matches!(place, WindowBounds::Maximized(_)),
            screen: window.display(cx).and_then(|screen| screen.uuid().ok()).map(|name| name.to_string()),
        }
    }

    pub fn load(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file(folder)).ok()?).ok()
    }

    /// Failing costs nothing but the place, so nobody is told.
    pub fn save(&self, folder: &Path) {
        if let Ok(text) = serde_json::to_vec(self) {
            let _ = crate::disk::replace(&file(folder), &text);
        }
    }
}

fn file(folder: &Path) -> PathBuf {
    folder.join(FILE)
}

/// Where to open: where it was, on the screen it was on if there still is one, and otherwise in the
/// middle of the main one. `None` when no screen says how large it is.
pub fn open_at(place: Option<&Place>, cx: &App) -> Option<(WindowBounds, DisplayId)> {
    let named = place.and_then(|place| place.screen.as_ref());
    let screen = cx
        .displays()
        .into_iter()
        .find(|screen| named.is_some_and(|named| screen.uuid().is_ok_and(|name| name.to_string() == *named)))
        .or_else(|| cx.primary_display())?;
    let area = screen.visible_bounds();
    let wanted = match place {
        Some(place) => Bounds { origin: point(px(place.x), px(place.y)), size: size(px(place.width), px(place.height)) },
        None => {
            let size = display::fit(Bounds { origin: area.origin, size: display::DEFAULT_SIZE }, area).size;
            Bounds::centered_at(area.center(), size)
        }
    };
    let bounds = display::fit(wanted, area);
    let maximized = place.is_some_and(|place| place.maximized);
    Some((if maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) }, screen.id()))
}

/// The same for a window that is already open and may have lost its screen.
pub fn put_back(window: &mut Window, cx: &App) {
    let WindowBounds::Windowed(bounds) = window.window_bounds() else { return };
    let Some(screen) = window.display(cx) else { return };
    let fits: Bounds<Pixels> = display::fit(bounds, screen.visible_bounds());
    if fits != bounds {
        window.set_bounds(fits, Some(screen.id()));
    }
}
