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

//! How rows move: finding their new place after a star or a deletion, and arriving the first time
//! the list is shown.
//!
//! **Not here:** a row held in the hand, which is [`super::drag`].

use super::*;

// --- A row finding its new place ---------------------------------------------------------------

/// How long a row takes to travel to where a new star, or a lost one, puts it — or to close the
/// gap a deleted one leaves.
const TRAVEL: f64 = 0.3;
/// How long a deleted row takes to shrink away, and how much smaller it is when it is gone.
const VANISH: f64 = 0.2;
const VANISH_SHRINK: f32 = 0.08;

/// Where each row drawn last frame sat, measured from the top of the list's content so that
/// scrolling is not mistaken for moving.
fn travel_seen_key() -> egui::Id {
    egui::Id::new("library-travel-seen")
}

fn travel_key() -> egui::Id {
    egui::Id::new("library-travel")
}

/// What the rows a deletion is asking about looked like last frame, kept only while it asks.
fn travel_doomed_key() -> egui::Id {
    egui::Id::new("library-travel-doomed")
}

/// A reordering under way: where every row set off from; the one that asked for it, which is
/// drawn above the others while it passes over them; and what deleted rows looked like, which
/// shrinks and fades where they were while the rest close up.
#[derive(Clone)]
struct Travel {
    since: f64,
    from: egui::IdMap<egui::Vec2>,
    lifted: Option<egui::Id>,
    /// Painted shapes of the deleted rows, measured from the top of the list's content.
    ghosts: Vec<egui::epaint::ClippedShape>,
}

fn begin_travel(ctx: &egui::Context, lifted: Option<egui::Id>, ghosts: Vec<egui::epaint::ClippedShape>) {
    let from = ctx.data(|d| d.get_temp::<egui::IdMap<egui::Vec2>>(travel_seen_key())).unwrap_or_default();
    let since = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(travel_key(), Travel { since, from, lifted, ghosts }));
}

/// Starring or unstarring moves a row to the other band of the list; this lets every row that
/// shifts glide there instead of jumping. Called before the change, while last frame's places are
/// still the old order's.
pub(super) fn start_travel(ctx: &egui::Context, trigger: &str) {
    if crate::theme::animations_enabled() {
        begin_travel(ctx, Some(row_id(trigger)), Vec::new());
    }
}

/// Every row glides from where it was to where the change about to be made puts it. Called before it.
pub(super) fn start_shuffle(ctx: &egui::Context) {
    if crate::theme::animations_enabled() {
        begin_travel(ctx, None, Vec::new());
    }
}

/// A confirmed deletion: the rows it takes shrink and fade where they stood, and the ones after
/// them slide up into the room they leave. Called before the rows are removed.
pub(super) fn start_vanish(ctx: &egui::Context) {
    let ghosts = ctx.data_mut(|d| d.remove_temp::<Vec<egui::epaint::ClippedShape>>(travel_doomed_key()));
    if crate::theme::animations_enabled() {
        begin_travel(ctx, None, ghosts.unwrap_or_default());
    }
}

// --- The first time the list is shown ----------------------------------------------------------

/// How far apart the rows set off when the list first comes in, how long each takes, how many of
/// them wait their turn (the rest come with the last of those), and how far below its place each
/// one starts.
const ENTRANCE_STAGGER: f32 = 0.035;
const ENTRANCE_EACH: f32 = 0.28;
const ENTRANCE_TURNS: usize = 10;
const ENTRANCE_RISE: f32 = 8.0;

fn entrance_key() -> egui::Id {
    egui::Id::new("library-entrance")
}

/// Seconds since the list was first drawn in this session, while its rows are still coming in;
/// `None` before and ever after. Once a session: a folder, a search or a return from the editor
/// redraws the list without it.
fn entrance_elapsed(ctx: &egui::Context) -> Option<f32> {
    let now = ctx.input(|i| i.time);
    let since = match ctx.data(|d| d.get_temp::<f64>(entrance_key())) {
        Some(since) => since,
        None => {
            // NaN marks it done: no comparison with it is ever true.
            let since = if crate::theme::animations_enabled() { now } else { f64::NAN };
            ctx.data_mut(|d| d.insert_temp(entrance_key(), since));
            since
        }
    };
    let elapsed = (now - since) as f32;
    let total = ENTRANCE_STAGGER * ENTRANCE_TURNS as f32 + ENTRANCE_EACH;
    if elapsed < total {
        Some(elapsed)
    } else {
        if !since.is_nan() {
            ctx.data_mut(|d| d.insert_temp(entrance_key(), f64::NAN));
        }
        None
    }
}

/// One frame of the list's rows: records where each is drawn, and moves the drawn shapes of any
/// that changed place back towards where they were, by less every frame.
///
/// Only what is painted moves. The row's clicks stay at its new place, which for a third of a
/// second is no loss, and every clip stays where it was, so a travelling row never shows outside
/// the list.
pub(super) struct Travels {
    origin: egui::Pos2,
    seen: egui::IdMap<egui::Vec2>,
    travel: Option<Travel>,
    /// How much of the way is still left to go: 1 at the start, 0 at the end.
    left: f32,
    /// How far the deleted rows have gone: 0 at the start, 1 once they are gone.
    vanished: f32,
    lifted: Vec<egui::epaint::ClippedShape>,
    /// The rows a delete confirmation is open for, and what they painted this frame.
    doomed: std::collections::HashSet<egui::Id>,
    doomed_shapes: Vec<egui::epaint::ClippedShape>,
    /// See [`entrance_elapsed`]; and how many rows this frame has drawn so far, which is each
    /// row's turn.
    entrance: Option<f32>,
    drawn: usize,
}

impl Travels {
    pub(super) fn begin(ui: &egui::Ui, state: &AppState) -> Self {
        let ctx = ui.ctx();
        let mut travel = ctx.data(|d| d.get_temp::<Travel>(travel_key()));
        let (mut left, mut vanished) = (0.0, 1.0);
        if let Some(t) = &travel {
            let elapsed = ctx.input(|i| i.time) - t.since;
            let p = (elapsed / TRAVEL) as f32;
            if p >= 1.0 {
                ctx.data_mut(|d| d.remove::<Travel>(travel_key()));
                travel = None;
            } else {
                left = 1.0 - egui::emath::easing::cubic_in_out(p.max(0.0));
                vanished = egui::emath::easing::cubic_out(((elapsed / VANISH) as f32).clamp(0.0, 1.0));
                ctx.request_repaint();
            }
        }
        let entrance = entrance_elapsed(ctx);
        if entrance.is_some() {
            ctx.request_repaint();
        }
        let doomed = state
            .pending_confirm
            .as_ref()
            // A rename is not a deletion: its rows stay where they are.
            .filter(|p| !matches!(p.kind, PendingConfirmKind::RenamePrefix))
            .map(|p| p.items.iter().map(|(trigger, _)| row_id(trigger)).collect())
            .unwrap_or_default();
        Self {
            origin: ui.max_rect().min,
            seen: egui::IdMap::default(),
            travel,
            left,
            vanished,
            lifted: Vec::new(),
            doomed,
            doomed_shapes: Vec::new(),
            entrance,
            drawn: 0,
        }
    }

    /// Draws one row with `add`, at the place the layout gives it, and then shifts what it painted.
    pub(super) fn row<R>(&mut self, ui: &mut egui::Ui, id: egui::Id, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let layer = ui.layer_id();
        let start = ui.ctx().graphics(|g| g.get(layer).map_or(egui::layers::ShapeIdx(0), |l| l.next_idx()));
        let at = ui.cursor().min - self.origin;
        // Its share of the first entrance: 0 waiting its turn, 1 in place.
        let entering = self.entrance.map(|t| {
            let turn = self.drawn.min(ENTRANCE_TURNS) as f32;
            ((t - turn * ENTRANCE_STAGGER) / ENTRANCE_EACH).clamp(0.0, 1.0)
        });
        let opacity = ui.opacity();
        if let Some(p) = entering {
            ui.multiply_opacity(egui::emath::easing::quadratic_out(p));
        }
        let r = add(ui);
        ui.set_opacity(opacity);
        let end = ui.ctx().graphics(|g| g.get(layer).map_or(start, |l| l.next_idx()));
        if end.0 == start.0 {
            return r; // A gap standing in for a row far off screen.
        }
        self.drawn += 1;
        self.seen.insert(id, at);
        if self.doomed.contains(&id) {
            let back = -self.origin.to_vec2();
            ui.ctx().graphics_mut(|g| {
                let list = g.entry(layer);
                for i in start.0..end.0 {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                        let mut shape = clipped.shape.clone();
                        shape.translate(back);
                        self.doomed_shapes.push(egui::epaint::ClippedShape { clip_rect: clipped.clip_rect, shape });
                    });
                }
            });
        }
        let ppp = ui.ctx().pixels_per_point();
        let rise = entering.map_or(0.0, |p| {
            (ENTRANCE_RISE * (1.0 - egui::emath::easing::cubic_out(p)) * ppp).round() / ppp
        });
        let travelled = self.travel.as_ref().and_then(|travel| {
            let from = travel.from.get(&id)?;
            Some((((*from - at) * self.left).round(), travel.lifted == Some(id)))
        });
        let (glide, lift) = travelled.unwrap_or_default();
        let shift = glide + egui::vec2(0.0, rise);
        if shift == egui::Vec2::ZERO && !lift {
            return r;
        }
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            for i in start.0..end.0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                    clipped.shape.translate(shift);
                    if lift {
                        let shape = std::mem::replace(&mut clipped.shape, egui::Shape::Noop);
                        self.lifted.push(egui::epaint::ClippedShape { clip_rect: clipped.clip_rect, shape });
                    }
                });
            }
        });
        r
    }

    pub(super) fn end(self, ui: &egui::Ui) {
        let layer = ui.layer_id();
        if !self.lifted.is_empty() {
            ui.ctx().graphics_mut(|g| {
                let list = g.entry(layer);
                for clipped in self.lifted {
                    list.add(clipped.clip_rect, clipped.shape);
                }
            });
        }
        if let Some(travel) = self.travel.as_ref().filter(|t| !t.ghosts.is_empty() && self.vanished < 1.0) {
            // Shrunk about the middle of what the deleted rows covered, and faded as it goes.
            let at = travel
                .ghosts
                .iter()
                .fold(egui::Rect::NOTHING, |r, c| r.union(c.shape.visual_bounding_rect()))
                .translate(self.origin.to_vec2());
            let scale = 1.0 - VANISH_SHRINK * self.vanished;
            let shrink = egui::emath::TSTransform::new(at.center().to_vec2() * (1.0 - scale), scale);
            let mut painter = ui.painter().with_clip_rect(ui.clip_rect());
            painter.multiply_opacity(1.0 - self.vanished);
            for clipped in &travel.ghosts {
                let mut shape = clipped.shape.clone();
                shape.translate(self.origin.to_vec2());
                shape.transform(shrink);
                painter.add(shape);
            }
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(travel_seen_key(), self.seen);
            if self.doomed.is_empty() {
                d.remove_temp::<Vec<egui::epaint::ClippedShape>>(travel_doomed_key());
            } else {
                d.insert_temp(travel_doomed_key(), self.doomed_shapes);
            }
        });
    }
}
