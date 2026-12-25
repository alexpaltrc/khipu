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

//! The way to the hidden theme: ↑ ↑ ↓ ↓ ← → ← →, one key after another in Consejos. Arrows only, so
//! it can be typed on any keyboard in any layout; no letters, which would mean a different thing on
//! each.
//!
//! **Not here:** reading the keys, and handing the theme over ([`super::AppState::find_khipu_theme`]).

use Arrow::{Down as D, Left as L, Right as R, Up as U};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

const SEQUENCE: [Arrow; 8] = [U, U, D, D, L, R, L, R];

/// How much of the sequence the keys pressed so far have spelt.
#[derive(Clone, Copy, Default)]
pub struct Secret(usize);

impl Secret {
    /// Takes the next key, `None` for anything that is not a plain arrow. Returns whether it was
    /// the last of the sequence, which then begins again.
    ///
    /// A wrong key does not throw away what came before it when that still starts the sequence: a
    /// third ↑ after ↑ ↑ leaves ↑ ↑, not nothing, so whoever is trying is never made to begin again
    /// for a key that was right after all. Anything that is not a plain arrow begins again from
    /// nothing.
    #[cfg_attr(not(test), expect(dead_code, reason = "for the tips screen"))]
    pub fn press(&mut self, key: Option<Arrow>) -> bool {
        let mut typed = SEQUENCE[..self.0].to_vec();
        match key {
            Some(arrow) => typed.push(arrow),
            None => typed.clear(),
        }
        // The longest tail of what was typed that is also a beginning of the sequence.
        self.0 = (1..=typed.len()).rev().find(|&n| typed[typed.len() - n..] == SEQUENCE[..n]).unwrap_or(0);
        let found = self.0 == SEQUENCE.len();
        if found {
            self.0 = 0;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far these keys get, with the whole sequence as its length.
    fn spell(keys: &[Option<Arrow>]) -> usize {
        let mut secret = Secret::default();
        for key in keys {
            if secret.press(*key) {
                return SEQUENCE.len();
            }
        }
        secret.0
    }

    fn arrows(keys: &[Arrow]) -> usize {
        spell(&keys.iter().copied().map(Some).collect::<Vec<_>>())
    }

    #[test]
    fn the_sequence_unlocks_and_nothing_shorter_does() {
        assert_eq!(arrows(&[U, U, D, D, L, R, L, R]), SEQUENCE.len());
        assert_eq!(arrows(&[U, U, D, D, L, R, L]), 7);
        // Simultaneous is impossible here by construction; out of order is not the sequence.
        assert_ne!(arrows(&[U, D, U, D, L, R, L, R]), SEQUENCE.len());
    }

    /// A mistake costs only what it has to: retrying needs no pause and no clearing first.
    #[test]
    fn a_wrong_key_keeps_what_still_starts_the_sequence() {
        assert_eq!(arrows(&[U, U, U]), 2);
        assert_eq!(arrows(&[U, U, D, D, L, L]), 0);
        assert_eq!(arrows(&[U, U, D, D, U]), 1);
        assert_eq!(spell(&[Some(U), Some(U), Some(D), None]), 0);
        assert_eq!(arrows(&[R, U, U, U, D, D, L, R, L, R]), SEQUENCE.len());
    }
}
