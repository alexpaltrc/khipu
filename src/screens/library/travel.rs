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

//! Rows on their way: to another place, out of the list, or into it. Where a row goes it is already
//! there for the pointer; what is drawn here is only its way, over the list and in its coordinates.
//!
//! Only what could be seen takes part, before or after, however long the list. Another change on the
//! way takes each from where it is, as fast as it is going.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use gpui::{App, Bounds, Pixels, Point, Window, point, px};
use khipu_kit::motion::{ARRIVE, LEAVE, SETTLE, Spring, span};

use super::face::lifted;
use super::plan::{Area, Plan};
use super::{Entry, Shown};

/// How much a row that goes for good draws in towards the middle of those that go with it.
const DRAW_IN: f32 = 0.08;
/// How far along it is when a row that comes in among others on their way starts to be seen.
const LATE: f32 = 0.93;

#[derive(Default)]
pub struct Travel(HashMap<String, Trip>);

struct Trip {
    row: Entry,
    at: [Spring; 2],
    /// How much of it there is: it comes, or it goes for good.
    here: Spring,
    /// It passes over the others, on a surface of its own.
    above: bool,
    /// It comes among others on their way, and is seen once they have left its place.
    late: bool,
    /// The middle of what leaves with it.
    middle: Option<Point<Pixels>>,
}

/// One of them, as it is to be drawn in this frame.
pub struct Going {
    pub row: Entry,
    pub at: Point<Pixels>,
    pub here: f32,
    /// How much surface there is under it.
    pub surface: f32,
}

impl Trip {
    fn new(row: Entry, at: Point<Pixels>, here: f32) -> Self {
        let at = [at.x, at.y].map(|side| Spring::length(side.into()));
        Self { row, at, here: Spring::phase(here), above: false, late: false, middle: None }
    }

    fn send(&mut self, to: Point<Pixels>) {
        for (spring, to) in self.at.iter_mut().zip([to.x, to.y]) {
            spring.to(to.into(), SETTLE);
        }
    }

    fn is_leaving(&self) -> bool {
        self.here.target() == 0.0
    }
}

impl Travel {
    /// The rows of `before` go to where they are `now`. `aside` are somebody else's to move.
    pub fn set_off(&mut self, before: &Shown, now: &Shown, plan: &Plan, area: Area, aside: impl Fn(&str) -> bool) {
        let seen = area.seen();
        let in_sight = |shown: &Shown| -> Range<usize> {
            let from = plan.line_at(seen.top()) * plan.columns;
            from.min(shown.len())..((plan.line_at(seen.bottom()) + 1) * plan.columns).min(shown.len())
        };
        let trigger = |shown: &Shown, place: usize| shown.list.rows[shown.rows[place]].trigger.clone();
        let mut taking_part: Vec<String> = in_sight(now).map(|place| trigger(now, place)).collect();
        taking_part.extend(in_sight(before).map(|place| trigger(before, place)));
        taking_part.extend(self.0.keys().cloned());
        let mut known = HashSet::new();
        taking_part.retain(|trigger| known.insert(trigger.clone()) && !aside(trigger));

        // From just out of sight, and to there, however far it is.
        let near = |place: usize| {
            let at = plan.place(place).origin;
            point(at.x, at.y.clamp(seen.top() - plan.pitch * 2.0, seen.bottom() + plan.pitch))
        };
        let moved = before.len() != now.len() && taking_part.iter().any(|trigger| matches!((before.place_of(trigger), now.place_of(trigger)), (Some(from), Some(to)) if from != to));
        let mut stayed = Vec::new();
        let mut leaving = Vec::new();
        for trigger in taking_part {
            match (before.place_of(&trigger), now.place_of(&trigger)) {
                (Some(from), Some(to)) => {
                    stayed.push((to, from, trigger.clone()));
                    let row = now.entry(to);
                    if from == to && !self.0.contains_key(&trigger) {
                        continue;
                    }
                    let trip = self.0.entry(trigger).or_insert_with(|| Trip::new(row.clone(), near(from), 1.0));
                    trip.row = row;
                    trip.send(near(to));
                }
                // Another in the place of the one that was there: it has only changed its name.
                (None, Some(to)) if to < before.len() && now.place_of(&trigger_at(before, to)).is_none() && before.len() == now.len() => {}
                (Some(from), None) if from < now.len() && before.place_of(&trigger_at(now, from)).is_none() && before.len() == now.len() => {}
                (None, Some(to)) => {
                    let row = now.entry(to);
                    let trip = self.0.entry(trigger).or_insert_with(|| Trip { late: moved, ..Trip::new(row.clone(), near(to), 0.0) });
                    (trip.row, trip.middle) = (row, None);
                    trip.send(near(to));
                    trip.here.to(1.0, ARRIVE);
                }
                (Some(from), None) => {
                    let trip = self.0.entry(trigger.clone()).or_insert_with(|| Trip::new(before.entry(from), near(from), 1.0));
                    trip.here.to(0.0, LEAVE);
                    leaving.push(trigger);
                }
                (None, None) => {}
            }
        }
        stayed.sort_by_key(|(to, ..)| *to);
        let from: Vec<usize> = stayed.iter().map(|(_, from, _)| *from).collect();
        for i in out_of_order(&from) {
            if let Some(trip) = self.0.get_mut(&stayed[i].2) {
                trip.above = true;
            }
        }
        let middles: Vec<Point<Pixels>> =
            leaving.iter().filter_map(|trigger| self.0.get(trigger)).map(|trip| Bounds::new(place_of(trip), plan.size).center()).collect();
        if let Some(whole) = middles.iter().map(|&at| Bounds::new(at, Default::default())).reduce(|a, b| a.union(&b)) {
            for trigger in &leaving {
                if let Some(trip) = self.0.get_mut(trigger) {
                    trip.middle = Some(whole.center());
                }
            }
        }
    }

    /// Whether it is on its way to a place that is empty until it arrives.
    pub fn has(&self, trigger: &str) -> bool {
        self.0.get(trigger).is_some_and(|trip| !trip.is_leaving())
    }

    /// Where they all are in this frame, the ones above last.
    pub fn frame(&mut self, plan: &Plan, window: &Window, cx: &App) -> Vec<Going> {
        let mut going = Vec::with_capacity(self.0.len());
        for trip in self.0.values_mut() {
            let [x, y] = trip.at.each_mut().map(|spring| px(spring.frame(window, cx)));
            let here = trip.here.frame(window, cx).clamp(0.0, 1.0);
            let here = if trip.late { span(here, LATE, 1.0) } else { here };
            let place = trip.at.each_ref().map(|spring| px(spring.target()));
            let mut at = point(x, y);
            if let Some(middle) = trip.middle {
                at += (middle - Bounds::new(at, plan.size).center()) * (DRAW_IN * (1.0 - here));
            }
            let surface = if trip.above { lifted(at, point(place[0], place[1])) } else { 0.0 };
            going.push((trip.above, y, Going { row: trip.row.clone(), at, here, surface }));
        }
        let count = self.0.len();
        self.0.retain(|_, trip| !(trip.here.at_rest() && (trip.is_leaving() || trip.at.iter().all(Spring::at_rest))));
        if self.0.len() < count {
            // From the next one on, they are drawn in their places.
            window.request_animation_frame();
        }
        going.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)));
        going.into_iter().map(|(.., going)| going).collect()
    }
}

fn trigger_at(shown: &Shown, place: usize) -> String {
    shown.entry(place).trigger.clone()
}

fn place_of(trip: &Trip) -> Point<Pixels> {
    let [x, y] = trip.at.each_ref().map(|spring| px(spring.value()));
    point(x, y)
}

/// The fewest that have to move for the rest to be in order already: those are the ones that travel, and
/// the rest only make room.
fn out_of_order(from: &[usize]) -> Vec<usize> {
    // The longest run in order that ends at each.
    let mut runs: Vec<(usize, Option<usize>)> = Vec::with_capacity(from.len());
    for (i, &here) in from.iter().enumerate() {
        let before = (0..i).filter(|&j| from[j] < here).max_by_key(|&j| runs[j].0);
        runs.push((before.map_or(1, |j| runs[j].0 + 1), before));
    }
    let mut last = (0..runs.len()).max_by_key(|&i| runs[i].0);
    let mut in_order = HashSet::new();
    while let Some(i) = last {
        in_order.insert(i);
        last = runs[i].1;
    }
    (0..from.len()).filter(|i| !in_order.contains(i)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_moved_travels() {
        assert_eq!(out_of_order(&[3, 0, 1, 2, 4]), [0], "it was starred");
        assert_eq!(out_of_order(&[1, 2, 3, 0]), [3], "it was turned off");
        assert!(out_of_order(&[2, 5, 9]).is_empty(), "what was between them has gone");
        assert!(out_of_order(&[]).is_empty());
    }
}
