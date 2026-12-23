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

//! Expansions carried by hand: when a press becomes a drag, the pile that rides along when several
//! go at once, the folders used lately, and the folder two expansions make when one is dropped on
//! the other.
//!
//! **Not here:** the pill of folders they are dropped on, which is [`crate::ui::drop_island`].

use super::*;

// ---------------------------------------------------------------------------------------------
// Dragging
// ---------------------------------------------------------------------------------------------

/// How far the pointer must travel, still held down, before a press on a row counts as a drag
/// rather than as a click that wobbled.
///
/// egui's own threshold is a few pixels, which is fine for a slider but far too eager here: letting
/// go over a folder re-files every selected expansion at once, so the gesture has to be clearly
/// meant. Roughly a fingertip's worth of movement — deliberate to perform, essentially impossible
/// to do by accident while clicking.
const DRAG_START_DISTANCE: f32 = 18.0;

/// How far across the list reaches, which is as far as a held row may be carried sideways.
pub(super) fn list_span_key() -> egui::Id {
    egui::Id::new("list_span")
}

/// Where the drop island is this frame, while a drag shows it.
pub(super) fn drop_island_key() -> egui::Id {
    egui::Id::new("drop_island")
}

/// The folders dropped on lately, the latest first: when they do not all fit in the drop island,
/// these are the ones it keeps.
pub(super) fn recent_folders_key() -> egui::Id {
    egui::Id::new("recent_folders")
}

pub(super) fn remember_folder(ctx: &egui::Context, folder: &str) {
    ctx.data_mut(|d| {
        let recent = d.get_temp_mut_or_default::<Vec<String>>(recent_folders_key());
        recent.retain(|r| r != folder);
        recent.insert(0, folder.to_owned());
    });
}

/// Expansions dropped on another one, to go into a new folder together: the row dropped on asks
/// for the folder's name in its own place. Enter makes it and files them all there, as one step to
/// undo; Esc or a click elsewhere leaves everything where it was.
#[derive(Clone)]
pub(super) struct Pairing {
    carried: std::sync::Arc<DragPayload>,
    pub(super) onto: String,
    name: String,
    since: f64,
}

pub(super) fn pairing_key() -> egui::Id {
    egui::Id::new("library-pairing")
}

/// How a row looks with something held over it, and as the box for the shared folder's name: the
/// tint a row saved a moment ago wears, ringed in the accent.
fn pair_tint(is_light: bool, accent: egui::Color32) -> egui::Color32 {
    crate::app::wash(is_light, accent, if is_light { 0.11 } else { 0.20 })
}

/// The pass in which a row last lit under something carried: the carried row thins while it does.
fn pair_lit_key() -> egui::Id {
    egui::Id::new("library-pair-lit")
}

/// While a drag is in flight, a row it does not carry lights under the pointer, and a release
/// there starts a [`Pairing`]. `behind` is a place kept under the row's fill for the light. Asked
/// of the payload, not of egui's drag: egui forgets the drag on the very frame of the release.
pub(super) fn pair_onto(ui: &egui::Ui, rect: egui::Rect, trigger: &str, behind: egui::layers::ShapeIdx, is_light: bool) {
    let ctx = ui.ctx();
    let over = ui.rect_contains_pointer(rect)
        && !ctx
            .data(|d| d.get_temp::<egui::Rect>(drop_island_key()))
            .zip(ctx.pointer_latest_pos())
            .is_some_and(|(pill, p)| pill.contains(p))
        && egui::DragAndDrop::payload::<DragPayload>(ctx).is_some_and(|c| !c.iter().any(|t| t == trigger));
    let pace = if crate::theme::animations_enabled() { 0.12 } else { 0.0 };
    let lit = ctx.animate_bool_with_time(row_id(trigger).with("pair"), over, pace);
    if over {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(pair_lit_key(), pass));
    }
    if lit > 0.0 {
        let accent = accent(ui.visuals());
        let radius = controls::RADIUS_CONTROL;
        ui.painter().set(behind, egui::Shape::rect_filled(rect, radius, pair_tint(is_light, accent).gamma_multiply(lit)));
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, accent.gamma_multiply(0.6 * lit)), egui::StrokeKind::Inside);
    }
    if over && ui.input(|i| i.pointer.any_released())
        && let Some(carried) = egui::DragAndDrop::take_payload::<DragPayload>(ctx)
    {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| {
            d.insert_temp(pairing_key(), Pairing { carried, onto: trigger.to_owned(), name: String::new(), since: now })
        });
    }
}

/// How far the box for the shared folder's name has come in, 0 to 1: 0 with no [`Pairing`].
pub(super) fn pair_shown(ctx: &egui::Context) -> f32 {
    let Some(since) = ctx.data(|d| d.get_temp::<Pairing>(pairing_key())).map(|p| p.since) else {
        return 0.0;
    };
    let pace = if crate::theme::animations_enabled() { 0.2 } else { 0.0 };
    if pace > 0.0 { ((ctx.input(|i| i.time) - since) / pace).clamp(0.0, 1.0) as f32 } else { 1.0 }
}

/// The row dropped on, as the box for the shared folder's name: a folder, the keyboard, and how
/// many will go in it.
pub(super) fn pair_name_box(ui: &mut egui::Ui, state: &mut AppState, rect: egui::Rect, is_light: bool) {
    let ctx = ui.ctx().clone();
    let Some(mut pairing) = ctx.data(|d| d.get_temp::<Pairing>(pairing_key())) else {
        return;
    };
    let shown = pair_shown(&ctx);
    // The row's own words leave in the first half, and the box's come in the second: never both.
    let words = (shown * 2.0 - 1.0).max(0.0);
    if shown < 1.0 {
        ctx.request_repaint();
    }

    let accent = accent(ui.visuals());
    let radius = controls::RADIUS_CONTROL;
    let painter = ui.painter();
    painter.rect_filled(rect, radius, pair_tint(is_light, accent).gamma_multiply(shown));
    painter.rect_stroke(rect, radius, egui::Stroke::new(1.0, accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);

    let text = ui.visuals().strong_text_color();
    let middle = rect.center().y;
    let left = rect.left() + controls::ROW_PAD_X;
    let icon = egui::Rect::from_min_size(egui::pos2(left, middle - glyphs::SIZE * 0.5), egui::Vec2::splat(glyphs::SIZE));
    glyphs::paint(ui, icon, Glyph::Folder, glyphs::SIZE, text.gamma_multiply(words));

    // How many will share it, at the far end.
    let n = pairing.carried.len() + 1;
    let count = studio::count_label(state, n);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let weak = ui.visuals().weak_text_color().gamma_multiply(words);
    let galley = ui.painter().layout_no_wrap(count, font, weak);
    let count_at = egui::pos2(rect.right() - controls::ROW_PAD_X - galley.size().x, middle - galley.size().y * 0.5);
    ui.painter().galley(count_at.round(), galley, weak);

    let at = icon.right() + 8.0;
    let field = egui::Rect::from_min_max(
        egui::pos2(at, middle - 12.0),
        egui::pos2((count_at.x - controls::GAP).max(at), middle + 12.0),
    );
    let hint = studio::text(state, "Nombre de la carpeta", "Folder name", "Pangalan ng folder", "फ़ोल्डर का नाम");
    let response = ui
        .scope(|ui| {
            ui.multiply_opacity(words);
            ui.put(
                field,
                egui::TextEdit::singleline(&mut pairing.name)
                    .id(egui::Id::new("library-pair-field"))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .vertical_align(egui::Align::Center)
                    .text_color(text)
                    .hint_text(hint)
                    .desired_width(field.width()),
            )
        })
        .inner;
    if !response.has_focus() && !response.lost_focus() {
        response.request_focus();
    }
    if response.lost_focus() {
        // Spent here, so the list does not also take it as a request to open a row.
        let entered = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let typed = pairing.name.trim();
        if entered && !typed.is_empty() {
            // A name a folder already has, in other capitals, is that folder.
            let folder = state
                .settings
                .all_folder_names()
                .into_iter()
                .find(|f| f.to_lowercase() == typed.to_lowercase())
                .unwrap_or_else(|| typed.to_owned());
            remember_folder(&ctx, &folder);
            let mut all: Vec<String> = pairing.carried.to_vec();
            all.push(pairing.onto.clone());
            state.assign_folder_to_triggers(&all, Some(folder));
        }
        ctx.data_mut(|d| d.remove::<Pairing>(pairing_key()));
    } else {
        ctx.data_mut(|d| d.insert_temp(pairing_key(), pairing));
    }
}

/// Where a drag can drop what it carries, in the order the drop island offers them: the folders
/// used lately, then the rest as the folder picker lists them, and «Sin carpeta» when any of it is
/// in a folder. The folder they all share already is among them, marked, so it can be shown dimmed.
pub(super) fn drop_targets(ctx: &egui::Context, state: &AppState, list: &ListCache) -> Vec<crate::ui::drop_island::Target> {
    use crate::ui::drop_island::Target;
    let carried = egui::DragAndDrop::payload::<DragPayload>(ctx);
    let carried: &[String] = carried.as_deref().map_or(&[], |p| p.as_slice());
    let mut homes = carried.iter().map(|t| state.settings.folder_of(t));
    let shared = homes.next().flatten().filter(|first| homes.all(|h| h == Some(*first)));
    let foldered = carried.iter().any(|t| state.settings.folder_of(t).is_some());
    let recent = ctx.data(|d| d.get_temp::<Vec<String>>(recent_folders_key())).unwrap_or_default();
    let mut names: Vec<&String> = recent.iter().filter_map(|r| list.folder_names.iter().find(|f| *f == r)).collect();
    names.extend(list.folder_names.iter().filter(|f| !recent.contains(f)));
    let mut targets: Vec<Target> = names
        .into_iter()
        .map(|f| Target { folder: Some(f.clone()), current: shared == Some(f.as_str()), last: recent.first() == Some(f) })
        .collect();
    if foldered {
        targets.push(Target { folder: None, current: false, last: false });
    }
    targets
}

// --- Several carried at once -------------------------------------------------------------------

/// How long a chosen card takes to fly from its place to the hand, how far apart they set off, and
/// how many wait their turn (the rest go with the last of those).
const RIDE_FLY: f32 = 0.42;
const RIDE_STAGGER: f32 = 0.045;
const RIDE_TURNS: usize = 5;
/// How many cards peek out from under the one held, and how far each sits from the one above it.
const RIDE_SHOWN: usize = 2;
const RIDE_STEP: egui::Vec2 = egui::vec2(5.0, 6.0);
/// The height of the count on the held card's corner, which is also its width up to two digits;
/// when it comes, and how long it takes to settle there.
const RIDE_COUNT: f32 = 22.0;
const RIDE_COUNT_DELAY: f32 = 0.2;
const RIDE_COUNT_POP: f32 = 0.32;

/// How long the pile takes to go back, every card to its own place, once the hand lets go.
const RIDE_BACK: f32 = 0.32;
/// The share of the way back, at its end, over which each card's own surface fades into its place.
const RIDE_LAND: f32 = 0.35;

/// Carrying several expansions at once. The one held follows the hand, as alone; every other one
/// chosen leaves its place empty and flies to the hand, one after another, to wait under it in a
/// small pile; and the held card counts them on its corner. Let go, wherever, each flies back from
/// the pile to its place, the held one too, so none appears or vanishes.
///
/// The riders are laid out where they stand and painted on one layer of their own, which takes no
/// pointer, and which [`ride_end`] moves to the hand once the frame knows where the hand is.
#[derive(Clone)]
struct Ride {
    held: egui::Id,
    since: f64,
    /// Every card that has ridden in this drag: drawn wherever it is until it is back, so one
    /// scrolled far away stays in the pile. Once let go, the held card too.
    joined: std::sync::Arc<std::collections::HashSet<egui::Id>>,
    /// Where each card of the pile, the held one too, stood last frame, on screen; once let go,
    /// where each was let go.
    last: egui::IdMap<egui::Pos2>,
    /// When the hand let go.
    released: Option<f64>,
}

/// What this frame's rows have said about the ride: where each rider painted, and where the held
/// card went.
#[derive(Clone, Default)]
struct RideFrame {
    riders: Vec<(egui::Id, egui::layers::ShapeIdx, egui::layers::ShapeIdx, egui::Rect)>,
    held: Option<egui::Rect>,
}

fn ride_key() -> egui::Id {
    egui::Id::new("library-ride")
}

fn ride_frame_key() -> egui::Id {
    egui::Id::new("library-ride-frame")
}

/// How far the pile reaches past the held card, to the right and below.
fn ride_depth_key() -> egui::Id {
    egui::Id::new("library-ride-depth")
}

fn ride_area_id() -> egui::Id {
    egui::Id::new("library-ride-layer")
}

fn ride_depth(ctx: &egui::Context) -> egui::Vec2 {
    ctx.data(|d| d.get_temp::<egui::Vec2>(ride_depth_key())).unwrap_or_default()
}

/// How far the held card, and the pile with it, has thinned for being over another expansion,
/// so the one that lights to take it shows through.
fn held_thinness(ctx: &egui::Context, held: egui::Id) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    let over_row = ctx.data(|d| d.get_temp::<u64>(pair_lit_key())).is_some_and(|n| n + 1 >= pass);
    let pace = if crate::theme::animations_enabled() { 0.12 } else { 0.0 };
    ctx.animate_bool_with_time(held.with("thin"), over_row, pace)
}

/// Before the rows: a new frame for them to report on, and the ride's state. Returns the cards in
/// it and whether they are on their way back; the hand letting go starts that way back, and its
/// end ends the ride.
pub(super) fn ride_begin(ctx: &egui::Context) -> (std::sync::Arc<std::collections::HashSet<egui::Id>>, bool) {
    let riding = ctx.dragged_id().is_some()
        && egui::DragAndDrop::payload::<DragPayload>(ctx).is_some_and(|p| p.len() > 1);
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        d.remove_temp::<RideFrame>(ride_frame_key());
        let Some(mut ride) = d.get_temp::<Ride>(ride_key()) else { return (Default::default(), false) };
        let back = match ride.released {
            None if !riding => {
                d.remove::<egui::Vec2>(ride_depth_key());
                if !crate::theme::animations_enabled() {
                    d.remove::<Ride>(ride_key());
                    return (Default::default(), false);
                }
                let mut joined = (*ride.joined).clone();
                joined.insert(ride.held);
                ride.joined = std::sync::Arc::new(joined);
                ride.released = Some(now);
                true
            }
            None => false,
            // A new drag, or the way back over: the ride is done.
            Some(at) if riding || (now - at) as f32 >= RIDE_BACK => {
                d.remove::<Ride>(ride_key());
                return (Default::default(), false);
            }
            Some(_) => true,
        };
        let joined = ride.joined.clone();
        d.insert_temp(ride_key(), ride);
        (joined, back)
    })
}

/// After the rows: carries what each rider painted from its place towards the pile under the held
/// card, or, once let go, from where it was let go back to its place.
pub(super) fn ride_end(ui: &egui::Ui, pass: RowPass<'_>) {
    let ctx = ui.ctx();
    let held_id = pass.dragged_id.filter(|_| pass.riding);
    if held_id.is_none() && !pass.returning {
        return;
    }
    let frame = ctx.data_mut(|d| d.remove_temp::<RideFrame>(ride_frame_key())).unwrap_or_default();
    let now = ctx.input(|i| i.time);
    let ride = ctx.data(|d| d.get_temp::<Ride>(ride_key()));
    let mut ride = match (held_id, ride) {
        (Some(held), Some(ride)) if ride.held == held => ride,
        (Some(held), _) => Ride { held, since: now, joined: Default::default(), last: Default::default(), released: None },
        (None, Some(ride)) => ride,
        (None, None) => return,
    };
    // The riders' layer, kept as an area that takes no pointer, as the held card's is: the folders
    // under the pile must still feel the hand.
    egui::Area::new(ride_area_id())
        .order(egui::Order::Foreground)
        .interactable(false)
        .constrain(false)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |_| {});
    let layer = egui::LayerId::new(egui::Order::Foreground, ride_area_id());
    let carry = |start, end, shift: egui::Vec2| {
        ctx.graphics_mut(|g| g.entry(layer).transform_range(start, end, egui::emath::TSTransform::from_translation(shift)));
    };

    if let Some(released) = ride.released {
        // On the way back: all together, easing into their places.
        let p = ((now - released) as f32 / RIDE_BACK).clamp(0.0, 1.0);
        let left = 1.0 - egui::emath::easing::cubic_out(p);
        // Its own surface fades as it lands, into the card's place under it: changed in one frame,
        // white went to the chosen card's tint with a blink.
        let surface = ((1.0 - p) / RIDE_LAND).min(1.0);
        for (id, start, end, home) in &frame.riders {
            if let Some(at) = ride.last.get(id) {
                carry(*start, *end, (*at - home.min) * left);
                ctx.graphics_mut(|g| {
                    g.entry(layer).mutate_shape(*start, |clipped| {
                        egui::epaint::shape_transform::adjust_colors(&mut clipped.shape, move |c| {
                            *c = c.gamma_multiply(surface);
                        });
                    });
                });
            }
        }
        ctx.request_repaint();
        return;
    }

    let motion = crate::theme::animations_enabled();
    let mut joined = None::<std::collections::HashSet<egui::Id>>;
    let mut flying = false;
    ride.last.clear();
    if let Some(held) = frame.held {
        // Painted in list order, so the last is on top: the nearest under the held card.
        for (place, (id, start, end, home)) in frame.riders.iter().rev().enumerate() {
            let k = (place + 1).min(RIDE_SHOWN) as f32;
            let delay = place.min(RIDE_TURNS) as f32 * RIDE_STAGGER;
            let p = if motion { (((now - ride.since) as f32 - delay) / RIDE_FLY).clamp(0.0, 1.0) } else { 1.0 };
            flying |= p < 1.0;
            // Lined up by their far corners, so each peeks out below and beside the one above it.
            let shift = (held.max + RIDE_STEP * k - home.max) * ease_out_back(p, BOUNCE);
            carry(*start, *end, shift);
            ride.last.insert(*id, home.min + shift);
            if !ride.joined.contains(id) {
                joined.get_or_insert_with(|| (*ride.joined).clone()).insert(*id);
            }
        }
        ride.last.insert(ride.held, held.min);
    }
    if let Some(joined) = joined {
        ride.joined = std::sync::Arc::new(joined);
    }
    if flying {
        ctx.request_repaint();
    }
    let depth = RIDE_STEP * frame.riders.len().min(RIDE_SHOWN) as f32;
    ctx.data_mut(|d| {
        d.insert_temp(ride_depth_key(), depth);
        d.insert_temp(ride_key(), ride);
    });
}

/// How many are carried, on the held card's corner: it comes once the others are on their way,
/// growing from nothing to a little past its size and settling.
fn paint_ride_count(ui: &egui::Ui, card: egui::Rect, count: usize) {
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let since = ctx.data(|d| d.get_temp::<Ride>(ride_key())).map_or(now, |r| r.since);
    let p = if crate::theme::animations_enabled() {
        (((now - since) as f32 - RIDE_COUNT_DELAY) / RIDE_COUNT_POP).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if p < 1.0 {
        ctx.request_repaint();
    }
    if p <= 0.0 {
        return;
    }
    let grow = ease_out_back(p, BOUNCE);
    let (fill, ink) = crate::app::accent_fill(ui.visuals());
    let body = egui::TextStyle::Body.resolve(ui.style());
    // In half points: the frames it grows through ask the font atlas for a few sizes, not one each.
    let size = ((body.size * grow * 2.0).round() / 2.0).max(1.0);
    let font = egui::FontId::new(size, crate::fonts::semibold_family());
    let number = ui.painter().layout_no_wrap(count.to_string(), font, ink);
    let height = RIDE_COUNT * grow;
    let pill = egui::vec2((number.size().x + RIDE_COUNT * 0.6 * grow).max(height), height);
    let badge = egui::Rect::from_center_size(card.right_top(), pill);
    let painter = ui.painter().with_clip_rect(ctx.content_rect());
    painter.rect_filled(badge, height * 0.5, fill);
    painter.galley(badge.center() - number.size() * 0.5, number, ink);
}

/// Whether the gesture in flight has travelled far enough to count as a drag rather than a click.
///
/// Latched for the length of one press rather than measured afresh each frame. egui clears
/// `press_origin` the instant the button comes up, so on the release frame — the one frame where
/// the answer decides what the whole gesture *was* — a live measurement always reads zero, and a
/// drag that had plainly crossed the threshold would look like a press that never moved at all.
/// This mirrors how egui settles the same question for itself: `has_moved_too_much_for_a_click` is
/// a latch too, not a running comparison.
///
/// A consequence worth having on its own: wandering back towards the starting point part-way
/// through no longer cancels a drag that was already under way.
pub(super) fn drag_is_deliberate(ui: &egui::Ui) -> bool {
    let (pressed, distance) = ui.input(|i| {
        (
            i.pointer.any_pressed(),
            match (i.pointer.press_origin(), i.pointer.latest_pos()) {
                (Some(origin), Some(now)) => origin.distance(now),
                _ => 0.0,
            },
        )
    });
    let key = egui::Id::new("row_drag_is_deliberate");
    ui.ctx().data_mut(|d| {
        let latched = d.get_temp_mut_or_default::<bool>(key);
        if pressed {
            *latched = false;
        }
        *latched |= distance >= DRAG_START_DISTANCE;
        *latched
    })
}

/// Draws a row and makes it both clickable (to open or tick) and draggable (to re-file).
///
/// While a drag is in progress the row is redrawn on a floating layer that follows the pointer.
/// When several expansions are moving together, the others chosen ride along under it, their own
/// places left empty, and a count on its corner says how many go: see [`Ride`].
pub(super) fn drag_source(
    ui: &mut egui::Ui,
    id: egui::Id,
    count: usize,
    ride: Option<egui::Id>,
    focusable: bool,
    payload: impl Fn() -> DragPayload,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> Option<egui::Response> {
    let deliberate = drag_is_deliberate(ui);
    if let Some(held) = ride {
        // Laid out where it stands, so its place stays as it was, but painted on the ride's own
        // layer, which [`ride_end`] carries to the hand.
        let layer = egui::LayerId::new(egui::Order::Foreground, ride_area_id());
        let start = ui.ctx().graphics(|g| g.get(layer).map_or(egui::layers::ShapeIdx(0), |l| l.next_idx()));
        let thin = held_thinness(ui.ctx(), held);
        let inner = ui.scope_builder(egui::UiBuilder::new().layer_id(layer), |ui| {
            ui.set_clip_rect(ui.ctx().content_rect());
            // Where the held card only thins, the pile goes: thinned too, every card in it showed
            // its words through the others'.
            ui.multiply_opacity(1.0 - thin);
            let surface = ui.painter().add(egui::Shape::Noop);
            add_contents(ui);
            let rect = ui.min_rect();
            ui.painter().set(surface, egui::Frame::popup(ui.style()).inner_margin(0).paint(rect));
        });
        let end = ui.ctx().graphics(|g| g.get(layer).map_or(start, |l| l.next_idx()));
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<RideFrame>(ride_frame_key()).riders.push((id, start, end, inner.response.rect));
        });
        return None;
    }
    if deliberate && ui.ctx().is_being_dragged(id) {
        // An area that takes no pointer, so the folders it floats over still feel the hand that
        // carries it: a layer of its own counted in egui's hit test, and won it over the folder
        // underneath, so the folder could not be told it had been dropped on.
        let width = ui.available_width();
        let area = egui::Area::new(id.with("ghost"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .constrain(false)
            .fixed_pos(ui.cursor().min)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(width);
                // Held over another expansion, it thins, so the one that lights to take it shows
                // through.
                ui.multiply_opacity(1.0 - 0.9 * held_thinness(ui.ctx(), id));
                // On a surface of its own: bare, its text ran into the rows it passed over.
                ui.set_min_width(width);
                let card = egui::Frame::popup(ui.style()).inner_margin(0).show(ui, |ui| {
                    add_contents(ui);
                });
                if count > 1 {
                    paint_ride_count(ui, card.response.rect, count);
                }
            });
        let layer_id = area.response.layer_id;
        let response = area.response;
        ui.allocate_space(response.rect.size());
        // It moves from where it was taken, so it stays under the hand that holds it; centred on
        // the pointer, a wide row taken by its trigger left that end off the window.
        let anchor = ui.input(|i| i.pointer.press_origin());
        if let (Some(pointer_pos), Some(anchor)) = (ui.ctx().pointer_interact_pos(), anchor) {
            let mut delta = pointer_pos - anchor;
            // Never past the list's sides: a row is as wide as the list, so any sideways movement
            // would push its far end against the window's edge, or off it.
            let list = ui.ctx().data(|d| d.get_temp::<egui::Rangef>(list_span_key()));
            let list = list.unwrap_or(ui.clip_rect().x_range());
            let rect = response.rect;
            let (min, max) = (list.min - rect.left(), list.max - rect.right());
            delta.x = if min <= max { delta.x.clamp(min, max) } else { min };
            // Never over the folders it can be dropped on: it waits just above them, so the one
            // under the pointer stays in sight and shows that it will take the drop.
            // The cards riding under it count: they peek out below.
            if let Some(pill) = ui.ctx().data(|d| d.get_temp::<egui::Rect>(drop_island_key())) {
                let under = ride_depth(ui.ctx()).y;
                delta.y = delta.y.min(pill.top() - controls::GAP_TIGHT - rect.bottom() - under);
            }
            ui.ctx()
                .transform_layer_shapes(layer_id, egui::emath::TSTransform::from_translation(delta));
            ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<RideFrame>(ride_frame_key()).held = Some(rect.translate(delta)));
        }
        // Keep the payload alive for the whole drag, so every drop zone stays armed. This branch
        // never runs on the frame the button comes up — egui forgets the drag as it processes the
        // release — so it cannot hand a drop zone back a payload another one has just taken.
        egui::DragAndDrop::set_payload(ui.ctx(), payload());
        None
    } else {
        let row_rect = ui.scope(add_contents).response.rect;
        if row_rect.width() <= 0.0 {
            return None;
        }
        // Only the one row Tab stops on is focusable; the arrows walk the rest (see `show_list`).
        let sense = if focusable {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::CLICK | egui::Sense::DRAG
        };
        let response = ui.interact(row_rect, id, sense);
        // Tab reaches rows too. The ring goes *inside* the row: outside, the list card would clip
        // it on the first and last rows and against the card's sides.
        if response.has_focus() {
            ui.painter().rect_stroke(
                row_rect.shrink(1.0),
                controls::RADIUS_CONTROL,
                egui::Stroke::new(2.0, ui.visuals().strong_text_color()),
                egui::StrokeKind::Inside,
            );
        }
        // A press held perfectly still generates no input events, so the interface never wakes and
        // egui never gets a frame in which to notice that the press has outlasted the 0.8 s it
        // allows a click. It notices on the release instead — by which point it has given up on
        // reading the gesture as a click and discarded the pending drag in the same breath, so the
        // row comes out neither clicked nor dragged. Asking for the next frame while the button is
        // down gives egui somewhere to make that decision, and costs frames only for as long as a
        // button is actually held on this row.
        if response.is_pointer_button_down_on() {
            ui.ctx().request_repaint();
        }
        // egui only reports `is_being_dragged` once the pointer clears its drag threshold, so
        // publishing the payload on the first `dragged()` frame is what arms the drop zones.
        if deliberate && response.dragged() {
            egui::DragAndDrop::set_payload(ui.ctx(), payload());
        }
        Some(response)
    }
}
