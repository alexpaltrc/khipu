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

//! The gesture that keeps Khipu's icon in sight, acted out on the picture of the taskbar
//! (`crate::screens::tips::tray`): the pointer opens the hidden icons, takes Khipu's, carries it down
//! and lets it go, and it all begins again.

use khipu_kit::motion::{ease_out, span};

use super::reel::ease_in_out;
use crate::screens::tips::tray::{Moment, Spot};

const ROUND: f32 = 5.2;
/// What it waits for the page to have come in.
const ARRIVING: f32 = 0.32;
/// From when the pointer is back until it all goes.
const DONE: (f32, f32) = (3.65, 4.5);

pub fn rest(clock: f32) -> Option<f32> {
    if clock < ARRIVING {
        return Some(ARRIVING - clock);
    }
    let s = (clock - ARRIVING) % ROUND;
    (DONE.0..DONE.1).contains(&s).then_some(DONE.1 - s)
}

pub fn moment(clock: f32) -> Moment {
    let s = (clock - ARRIVING).max(0.0) % ROUND;
    let done = |from: f32, to: f32| ease_out(span(s, from, to));
    let panel = done(0.75, 0.95) * (1.0 - done(2.85, 3.05));
    let gone = done(4.5, 5.0);
    let landed = s >= 2.6;
    // The next round begins with the pointer coming back, not there from one frame to the next.
    let back = if clock < ARRIVING + ROUND { 1.0 } else { done(0.0, 0.15) };
    Moment {
        lit: done(0.55, 0.7) * (1.0 - done(2.85, 3.05)),
        panel,
        outline: if landed { gone } else { 1.0 },
        icon: if landed { 1.0 - gone } else if s < 1.45 { panel } else { 1.0 },
        lifted: done(1.45, 1.6) * (1.0 - done(2.6, 2.75)),
        carried: ease_in_out(span(s, 1.6, 2.6)),
        pointer: if s >= 4.5 { 1.0 - gone } else { back },
        pressing: (0.7..0.85).contains(&s) || (1.45..2.6).contains(&s),
        at: if s < 0.75 {
            (Spot::Aside, Spot::Chevron, ease_in_out(span(s, 0.15, 0.7)))
        } else if s < 2.75 {
            (Spot::Chevron, Spot::Icon, ease_in_out(span(s, 0.95, 1.4)))
        } else {
            (Spot::Icon, Spot::Aside, ease_in_out(span(s, 3.0, 3.6)))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wherever it sleeps nothing would have moved, and it always wakes to something.
    #[test]
    fn nothing_moves_while_it_rests() {
        for step in 0..1200 {
            let clock = step as f32 * 0.01;
            let Some(wait) = rest(clock) else { continue };
            assert!(wait > 0.0);
            let look = |at: f32| {
                let m = moment(at);
                [m.lit, m.panel, m.outline, m.icon, m.lifted, m.carried, m.pointer, m.at.2]
            };
            assert_eq!(look(clock), look(clock + wait - 0.0005), "at {clock}");
        }
    }

    /// The icon is never let go of, and what is carried is in the hand.
    #[test]
    fn the_icon_goes_from_the_panel_to_the_taskbar() {
        let at = |s: f32| moment(ARRIVING + s);
        assert_eq!((at(0.0).panel, at(0.0).carried, at(0.0).outline), (0.0, 0.0, 1.0));
        assert_eq!((at(1.2).panel, at(1.2).icon), (1.0, 1.0));
        assert!(at(2.1).pressing && at(2.1).carried > 0.3 && matches!(at(2.1).at, (_, Spot::Icon, share) if share == 1.0));
        assert_eq!((at(4.0).carried, at(4.0).panel, at(4.0).outline, at(4.0).icon), (1.0, 0.0, 0.0, 1.0));
    }
}
