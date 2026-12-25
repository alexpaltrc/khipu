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

//! The model, and every rule of the interface that needs no interface.
//!
//! [`state`] is `AppState`: everything the screens read and every change they can make. The rest are
//! rules a screen follows: what may be saved, what a search finds, what a text suggests. Each is
//! plain state tested without a window.
//!
//! **Not here:** drawing (`crate::screens`), and windows, the tray and everything else that lives
//! as long as the process (`crate::shell`).

pub mod draft;
mod guess;
pub mod launcher;
pub mod markers;
pub mod news;
pub mod search;
pub mod secret;
mod state;
pub mod trial;
pub mod welcome;
pub mod words;

pub use state::*;
