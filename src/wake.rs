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

//! How a thread that has something for the window says so.
//!
//! The engine's threads (the keyboard, the shortcut, the tray, Windows' broadcasts) leave what they
//! have on a channel or in a flag of their own and call [`Wake::wake`]; whoever draws made the
//! `Wake`, and collects it in its next frame.
//!
//! Invariant: waking carries nothing, may be done from any thread and any number of times, and
//! never waits. Not here: what there is to collect, or which toolkit draws.

use std::sync::Arc;

#[derive(Clone)]
pub struct Wake(Arc<dyn Fn() + Send + Sync>);

impl Wake {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    /// Asks the interface to look at what is waiting for it.
    pub fn wake(&self) {
        (self.0)();
    }
}

/// Nobody to wake: the engine's own tests run without a window.
#[cfg(test)]
impl Default for Wake {
    fn default() -> Self {
        Self::new(|| {})
    }
}
