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

//! What a pill holds, and how one thing gives way to the next. What leaves goes over its last moment
//! in its own place while what comes waits for it; the pill does not close on words that are still
//! there. Stopped half way, both are only further along or less.
//!
//! **Not here:** what each of them is, which says so itself through [`Content`].

use std::time::Duration;

use gpui::{AnyElement, App, Context, Div, ElementId, Instant, Stateful, Window, div, prelude::*};
use khipu_kit::motion::span;

use super::Island;
use super::mark::Sign;
use super::pill::{Body, Goal, Pill, Touch};

/// By then nothing is left of what goes.
const GONE: Duration = Duration::from_millis(350);

/// How long after the pill stops waiting for what goes its place is clear.
const CLEARS: Duration = Duration::from_millis(40);

/// What a pill is for.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Role {
    #[default]
    Nothing,
    /// The «+».
    Plus,
    /// The message of this key.
    Say(u64),
    /// What is ticked.
    Pick,
    /// The folders for what is held.
    Drop,
    /// The name of a new one.
    Name,
}

/// How large something is, and how much wider than that it is only for now.
#[derive(Clone, Copy)]
pub struct Room {
    pub width: f32,
    pub height: f32,
    pub swell: f32,
    /// It changes under the hand, and goes from one width to another without passing it.
    pub calm: bool,
}

/// What it is drawn in.
pub struct Ground {
    /// Of this layer alone, whichever came before.
    pub id: u64,
    pub width: f32,
    /// How much of the pill is open: before, its two ends are on each other.
    pub open: f32,
    pub leaving: bool,
    /// The pointer, or the keyboard, is on a message.
    pub held: bool,
}

pub trait Content {
    fn sign(&self) -> Sign;
    /// What it takes, of `most`. Asked for once in every frame, before it is drawn.
    fn room(&mut self, most: f32, window: &mut Window, cx: &mut App) -> Room;
    /// It goes: for something else in its place, or for the pill to close.
    fn leave(&mut self, replaced: bool);
    /// How long the pill waits for it before it closes.
    fn lasts(&self) -> Duration;
    fn draw(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Island>) -> AnyElement;
}

struct Layer {
    id: u64,
    held: Box<dyn Content>,
    width: f32,
    open: bool,
    left: Option<Instant>,
}

#[derive(Default)]
pub struct Slot {
    /// Which of the two it is, wherever it stands: what it holds is known by it.
    id: usize,
    pub role: Role,
    pub pill: Pill,
    layers: Vec<Layer>,
    count: u64,
}

impl Slot {
    pub fn new(id: usize) -> Self {
        Self { id, ..Self::default() }
    }

    pub fn id(&self) -> ElementId {
        ("slot", self.id).into()
    }

    /// It is for `role` from now on, with what it `held` for it.
    pub fn turn_into(&mut self, role: Role, held: Option<Box<dyn Content>>, cx: &App) {
        let now = cx.background_executor().now();
        for layer in self.layers.iter_mut().filter(|layer| layer.left.is_none()) {
            layer.left = Some(now);
            layer.held.leave(held.is_some());
        }
        self.count += 1;
        self.layers.extend(held.map(|held| Layer { id: self.count, held, width: 0.0, open: false, left: None }));
        self.role = role;
    }

    /// The page it was over is gone, and it with it.
    pub fn vanish(&mut self) {
        *self = Self { id: self.id, count: self.count, ..Self::default() };
    }

    /// What it is in this frame, no wider than `most`: the shape, with nothing of what it holds yet.
    pub fn frame(&mut self, most: f32, touch: Touch, window: &mut Window, cx: &mut App) -> Option<Body> {
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        let after = |left: Instant| if still { GONE } else { now.duration_since(left) };
        self.layers.retain(|layer| layer.left.is_none_or(|left| after(left) < GONE));
        let mut goal = match self.role {
            Role::Plus => Some(Goal::button(cx)),
            _ => None,
        };
        let mut swell = 0.0;
        let waits: Vec<bool> = self.layers.iter().map(|layer| layer.left.is_none_or(|left| after(left) < layer.held.lasts())).collect();
        // The newest last, so that what comes says what it is and what goes only how wide it was.
        for (layer, waits) in self.layers.iter_mut().zip(waits) {
            let room = layer.held.room(most, window, cx);
            layer.width = room.width;
            swell += room.swell;
            if layer.left.is_some() {
                window.request_animation_frame();
            }
            if waits {
                let before = goal.filter(|goal| goal.sign != Sign::Plus);
                goal = Some(Goal {
                    width: before.map_or(room.width, |goal| goal.width.max(room.width)),
                    height: before.map_or(room.height, |goal| goal.height.max(room.height)),
                    sign: layer.held.sign(),
                    calm: room.calm,
                    marked: true,
                });
            }
        }
        // A drawing does not come over what is still going from its place.
        let unmarked = self.layers.iter().any(|layer| {
            layer.held.sign() == Sign::Nothing && layer.left.is_some_and(|left| after(left) < layer.held.lasts() + CLEARS)
        });
        if let Some(goal) = goal.as_mut().filter(|_| unmarked) {
            goal.marked = false;
        }
        let mut body = self.pill.frame(goal, touch, window, cx)?;
        body.width += swell;
        Some(body)
    }

    /// What it holds, over its shape.
    pub fn fill(&mut self, body: &Body, held: bool, window: &mut Window, cx: &mut Context<Island>) -> Stateful<Div> {
        let layers = self.layers.iter_mut().map(|layer| {
            layer.open |= body.width >= layer.width - 2.0;
            let ground = Ground {
                id: layer.id,
                width: body.width,
                open: if layer.open && layer.left.is_none() { 1.0 } else { span(body.width, layer.width - 40.0, layer.width - 2.0) },
                leaving: layer.left.is_some(),
                held,
            };
            let held = layer.held.draw(&ground, window, cx);
            // What goes hears nothing more.
            let deaf = ground.leaving.then(|| div().absolute().inset_0().occlude());
            div().id(("layer", layer.id)).absolute().inset_0().child(held).children(deaf)
        });
        let layers: Vec<_> = layers.collect();
        div().id("held").absolute().inset_0().overflow_hidden().children(layers)
    }
}
