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

//! The foot of the list: the round «+» for a new expansion, and how it makes way for the three
//! islands that grow out of it ([`crate::ui::island`], [`crate::ui::selection_island`] and
//! [`crate::ui::drop_island`]).

use super::*;

// --- The round «+» -----------------------------------------------------------------------------

/// The round button's width, which is also its height.
pub(crate) const NEW_BUTTON: f32 = 52.0;
/// From the foot of the list to the foot of the button.
pub(crate) const NEW_BUTTON_LIFT: f32 = controls::GAP_WIDE;
/// The space left after the last row: the button, the lift, and a gap above the button.
pub(super) const NEW_BUTTON_ROOM: f32 = NEW_BUTTON + NEW_BUTTON_LIFT + controls::GAP_SECTION;
/// The plus drawn on it: how long each bar is, and how thick.
pub(crate) const PLUS_ARM: f32 = 18.0;
pub(crate) const PLUS_STROKE: f32 = 2.0;
/// The entrance: a moment after the screen appears, the button rises from below the window and
/// settles with one small bounce.
const RISE_DELAY: f64 = 0.15;
const RISE: f64 = 0.6;
/// How far past its place the bounce carries it, as a share of the way it travelled. Small, so
/// it reads as settling rather than as springing.
pub(super) const BOUNCE: f32 = 1.25;

/// When the round button began to rise, or nothing while the window is put away, and the last frame
/// it was drawn in.
#[derive(Clone, Copy)]
struct Rise {
    since: Option<f64>,
    frame: u64,
}

fn rise_id() -> egui::Id {
    egui::Id::new("new-button-rise")
}

/// Keeps the round button below the window until [`raise_new_button`]. Called after drawing, when the
/// window is put away: a frame drawn while it is hidden must not use up the entrance nobody saw.
///
/// It asks for one more frame, the one without the button that the window shows as it opens, and
/// only the first time. Asking on every hidden frame kept Khipu drawing in the tray for good.
pub fn hold_new_button(ctx: &egui::Context) {
    let frame = ctx.cumulative_frame_nr();
    let held = put_away(ctx);
    ctx.data_mut(|d| d.insert_temp(rise_id(), Rise { since: None, frame }));
    if !held {
        ctx.request_repaint();
    }
}

/// Whether the button is held, which is to say whether the window is put away.
pub(super) fn put_away(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Rise>(rise_id())).is_some_and(|r| r.since.is_none())
}

/// Lets a held button rise, from the next frame drawn. Called on every frame of a window in view.
pub fn raise_new_button(ctx: &egui::Context) {
    if put_away(ctx) {
        ctx.data_mut(|d| d.remove::<Rise>(rise_id()));
    }
}

/// How far the round button sinks while held down, as a share of its size, and how long it takes
/// to sink and to come back up.
const PRESS_SINK: f32 = 0.08;
const PRESS_SINK_TIME: f32 = 0.1;
const PRESS_RETURN_TIME: f32 = 0.3;
/// How much the round button grows while text from another program is held over the window.
const WELCOME_GROW: f32 = 0.12;

/// The way back up from a press. egui reads a curve backwards on the way down, so this one,
/// passing 1 before it ends, is the button coming up a hair past its size before it settles.
fn press_return(x: f32) -> f32 {
    ease_out_back(x, 2.5)
}

/// The «+» beside a pill: as tall as the pill, so the two read as one row.
const SIDE_PLUS: f32 = crate::ui::island::ISLAND_HEIGHT;

/// How far the «+» has stepped aside for a pill: 0 is alone in the middle, 1 beside it.
fn aside_id() -> egui::Id {
    egui::Id::new("new-button-aside")
}

/// The foot of the list: the round «+» for a new expansion, and what takes its place for a while —
/// the island saying what was just done, or the selection island while several are being chosen.
/// Neither keeps the «+» from being pressed: as the pill grows out of it, a smaller «+» buds from
/// the pill's right end and the two settle side by side, the row centred; as the pill closes back
/// into the circle, the «+» slides back into it. Messages said while choosing rise above the row,
/// and one that began there stays there until it ends, so no message ever jumps from place to place.
pub(super) fn dock(ui: &mut egui::Ui, state: &mut AppState, list: &ListCache, visible: &[usize], area: egui::Rect) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    // A frame without the list in between means the screen has just appeared: rise again.
    let since = ctx.data_mut(|d| {
        let since = d
            .get_temp::<Rise>(rise_id())
            .filter(|r| frame <= r.frame + 1)
            .map_or(Some(now), |r| r.since);
        d.insert_temp(rise_id(), Rise { since, frame });
        since
    });
    let motion = crate::theme::animations_enabled();
    let progress = match since {
        Some(since) if motion => ((now - since - RISE_DELAY) / RISE).clamp(0.0, 1.0) as f32,
        None if motion => 0.0,
        _ => 1.0,
    };
    if progress < 1.0 && since.is_some() {
        ctx.request_repaint();
    }

    let rest = egui::Rect::from_center_size(
        egui::pos2(area.center().x, area.bottom() - NEW_BUTTON_LIFT - NEW_BUTTON * 0.5),
        egui::Vec2::splat(NEW_BUTTON),
    );
    // Starts wholly below the window, shadow and all, so it comes in rather than fading up.
    let window = ctx.content_rect();
    let travel = window.bottom() + controls::GAP_SECTION - rest.top();
    let circle = rest.translate(egui::vec2(0.0, travel * (1.0 - ease_out_back(progress, BOUNCE))));

    // The row is centred: the pill moves left by half of what the «+» beside it takes.
    let mut aside: crate::ui::island::Spring =
        ctx.data(|d| d.get_temp(aside_id())).unwrap_or(crate::ui::island::Spring::new(0.0, 300.0, 31.0));
    let step = controls::GAP + SIDE_PLUS;
    let shifted = circle.translate(egui::vec2(-aside.x * step * 0.5, 0.0));
    let room = area.width() - 2.0 * f32::from(controls::page_margin(area.width())) - step;

    // Who holds the «+»'s place. Choosing several, the selection island; otherwise the message.
    let picking = select_mode(&ctx);
    let over_foot = egui::pos2(rest.center().x, rest.bottom() - crate::ui::island::ISLAND_HEIGHT - controls::GAP);
    let over = picking || crate::ui::island::alive(&ctx, Source::Over(over_foot));
    let choosing = picking || crate::ui::selection_island::alive(&ctx);
    let dragging = egui::DragAndDrop::has_payload_of_type::<DragPayload>(&ctx);
    let dropping = dragging || crate::ui::drop_island::alive(&ctx);
    let message = crate::ui::island::show(ui, state, Source::Plus(shifted), room, over || choosing || dropping);
    let mut held = message;
    if message.is_none() {
        let all_ticked = !visible.is_empty() && visible.iter().all(|&i| state.selected.contains(&list.rows[i].trigger));
        let sel = crate::ui::selection_island::Selection {
            count: state.selected.len(),
            all_ticked,
            any_visible: !visible.is_empty(),
            all_off: !state.selected.is_empty() && state.selected.iter().all(|t| state.match_file.is_off(t)),
        };
        let (pill, pressed) = crate::ui::selection_island::show(ui, state, shifted, picking && !dragging, &sel);
        held = pill;
        act_on_selection(&ctx, state, list, visible, pressed);
        // A drag takes the place, over the selection island as it closes, and gives it back after.
        if dropping {
            let targets = drop_targets(&ctx, state, list);
            let (pill, dropped) = crate::ui::drop_island::show(ui, state, shifted, room + step, &targets, !picking);
            ctx.data_mut(|d| match pill {
                Some(rect) => {
                    d.insert_temp(drop_island_key(), rect);
                }
                None => d.remove::<egui::Rect>(drop_island_key()),
            });
            if let Some(rect) = pill {
                held = Some((rect, false));
            }
            match dropped {
                Some((crate::ui::drop_island::Dropped::On(folder), payload)) => {
                    if let Some(name) = &folder {
                        remember_folder(&ctx, name);
                    }
                    state.assign_folder_to_triggers(&payload, folder);
                }
                Some((crate::ui::drop_island::Dropped::More, payload)) => ask_to_move(&ctx, payload.to_vec()),
                None => {}
            }
        }
    }
    if over {
        crate::ui::island::show(ui, state, Source::Over(over_foot), room + step, false);
    }

    aside.to = if held.is_some_and(|(_, open)| open) { 1.0 } else { 0.0 };
    if motion {
        aside.step(ctx.input(|i| i.stable_dt).min(0.05));
    } else {
        aside.snap();
    }
    if (aside.x - aside.to).abs() > 0.001 || aside.v.abs() > 0.01 {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(aside_id(), aside));

    match held {
        // Beside the pill: budding out of its round right end, settling a gap away, and going back
        // into the same end, where the accent it is made of is the colour the closing pill turns.
        Some((pill, _)) => {
            let bud = aside.x.clamp(0.0, 1.2);
            let size = SIDE_PLUS * bud.min(1.0);
            if size > 1.0 {
                let center = egui::pos2(
                    pill.right() - pill.height() * 0.5 + (controls::GAP + SIDE_PLUS) * bud,
                    pill.center().y,
                );
                plus_button(ui, state, egui::Rect::from_center_size(center, egui::Vec2::splat(size)), bud > 0.6);
            }
        }
        None => plus_button(ui, state, circle, true),
    }
}

/// What the selection island's buttons do to the selection.
fn act_on_selection(
    ctx: &egui::Context,
    state: &mut AppState,
    list: &ListCache,
    visible: &[usize],
    pressed: crate::ui::selection_island::Pressed,
) {
    if pressed.select_all {
        // "Todas" means every expansion the filter is showing, and nothing else. Anything hidden by
        // the folder or by the search is not on this screen and cannot be acted on from it.
        for &i in visible {
            state.selected.insert(list.rows[i].trigger.clone());
        }
        state.selection_anchor = visible.first().map(|&i| list.rows[i].trigger.clone());
    }
    if pressed.clear {
        state.clear_selection();
    }
    if pressed.move_them {
        // The dialog offers «Sin carpeta» too, so taking them out of a folder is moving them.
        ask_to_move(ctx, state.selected.iter().cloned().collect());
    }
    if let Some(off) = pressed.switch_off {
        let triggers: Vec<String> = state.selected.iter().cloned().collect();
        state.set_off(&triggers, off);
    }
    if pressed.delete {
        state.request_delete_selected();
    }
    if pressed.done {
        set_select_mode(ctx, false);
        state.clear_selection();
    }
}

/// A new expansion: a circle in the accent. It is the one thing on this screen that makes
/// something, so it is the one thing in colour. Alone it sits at the foot of the list, in the
/// middle, over the rows, and [`NEW_BUTTON_ROOM`] after the last row lets the list scroll clear of
/// it; beside a pill it is smaller. `ready` is false while it is still budding, too small to aim at.
fn plus_button(ui: &mut egui::Ui, state: &mut AppState, rect: egui::Rect, ready: bool) {
    let ctx = ui.ctx().clone();
    let is_light = !ui.visuals().dark_mode;
    let t = state.t();
    let tip = keys::tip(t.new_expansion, keys::NEW, state.settings.lang);
    // Drags are taken and dropped, so a press here never starts the box that picks rows beneath.
    let sense = if ready { egui::Sense::click_and_drag() } else { egui::Sense::drag() };
    let response = ui.interact(rect, egui::Id::new("new-expansion-button"), sense);
    let response = if ready { response.on_hover_text(&tip) } else { response };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ready, &tip));
    if ready && response.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Held down, it sinks a little into the page; let go, it comes back up a hair past its size
    // and settles. Only the drawing moves: what is clicked stays the circle at rest.
    let down = response.is_pointer_button_down_on();
    let (pace, easing): (f32, fn(f32) -> f32) = if !crate::theme::animations_enabled() {
        (0.0, egui::emath::easing::linear)
    } else if down {
        (PRESS_SINK_TIME, egui::emath::easing::cubic_out)
    } else {
        (PRESS_RETURN_TIME, press_return)
    };
    let sunk = ctx.animate_bool_with_time_and_easing(egui::Id::new("new-expansion-press"), down, pace, easing);
    // Text held over the window from another program: the circle grows a little to take it, and
    // what is let go opens here as a new expansion.
    let pace = if crate::theme::animations_enabled() { 0.2 } else { 0.0 };
    let welcome = ctx.animate_bool_with_time_and_easing(
        egui::Id::new("new-expansion-welcome"),
        crate::textdrop::over(),
        pace,
        egui::emath::easing::cubic_out,
    );
    let rect = egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 - PRESS_SINK * sunk + WELCOME_GROW * welcome));
    let scale = rect.width() / NEW_BUTTON;

    // Windows' accent buttons: the fill a little weaker on hover and weaker again while pressed,
    // the plus a little dimmer while pressed. Mixed with the page, not made see-through, so the
    // row under it never shows through.
    let (fill, ink) = crate::app::accent_fill(ui.visuals());
    let page = crate::app::win_background(is_light);
    let (fill, ink) = if ready && response.is_pointer_button_down_on() {
        (fill.lerp_to_gamma(page, 0.2), ink.lerp_to_gamma(fill, 0.25))
    } else if ready && (response.hovered() || welcome > 0.5) {
        (fill.lerp_to_gamma(page, 0.1), ink)
    } else {
        (fill, ink)
    };

    let mut painter = ui.painter().with_clip_rect(ctx.content_rect());
    // A bud too small to be a button is not drawn as a dot on the pill: it fades in as it grows.
    painter.multiply_opacity(((rect.width() - 18.0) / 14.0).clamp(0.0, 1.0));
    lift(&painter, rect, is_light);
    painter.circle_filled(rect.center(), rect.width() * 0.5, fill);
    if crate::app::contrast().is_some() {
        painter.circle_stroke(rect.center(), rect.width() * 0.5 - 0.5, egui::Stroke::new(1.0, ink));
    }
    let bar = |size: egui::Vec2| {
        painter.rect_filled(egui::Rect::from_center_size(rect.center(), size), PLUS_STROKE * 0.5, ink);
    };
    bar(egui::vec2(PLUS_ARM * scale, PLUS_STROKE));
    bar(egui::vec2(PLUS_STROKE, PLUS_ARM * scale));
    if response.has_focus() {
        painter.circle_stroke(rect.center(), rect.width() * 0.5 + 3.0, egui::Stroke::new(2.0, ui.visuals().strong_text_color()));
    }

    if ready && response.clicked() {
        studio::create_expansion(&ctx, state);
    }
}

/// Two shadows under what floats over the list, as Fluent lifts it: a soft wide one, and a tight
/// one at its foot. None in a contrast theme, which draws an edge instead.
pub(crate) fn lift(painter: &egui::Painter, rect: egui::Rect, is_light: bool) {
    if crate::app::contrast().is_some() {
        return;
    }
    let round = egui::CornerRadius::same((rect.height() * 0.5) as u8);
    let shadow = |offset: i8, blur: u8, alpha: u8| egui::Shadow {
        offset: [0, offset],
        blur,
        spread: 0,
        color: egui::Color32::from_black_alpha(alpha),
    };
    let (wide, tight) = if is_light { (34, 26) } else { (90, 70) };
    painter.add(shadow(6, 18, wide).as_shape(rect, round));
    painter.add(shadow(1, 3, tight).as_shape(rect, round));
}
