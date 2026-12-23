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

//! The library: everything you have, in one flat list. A click on a row opens it in the editor.
//!
//! The screen reads top to bottom — whether expansions are working on the left of the title, the three
//! borderless commands on its right; then the search and the folder picker, short and centred;
//! then the list, trigger and a one-line preview per row, with the round «+» floating over its
//! foot. A click on a row opens the editor; a right click, everything else that can be done to it.
//! Back from the editor the list is where it was, with that row marked and in view. Nothing here
//! writes to disk; every action is a call into `AppState`.
//!
//! ## A folder filters, it does not contain
//!
//! Folders are assignments — see [`crate::settings`] — so the list is *one* list and the folder
//! picker decides which part of it you are looking at. There are no folder sections, drop zones or
//! per-folder headers in the list; the picker's menu does that work without laying out a row.
//!
//! ## Four mechanisms account for most of this file
//!
//! **Virtualization.** A row far outside `ui.clip_rect()` is not drawn; it is replaced by a gap of
//! exactly its own height, measured once from a real row and cached per density. So anything asked
//! per row must be cheap *and* must be asked after that check — `Context::is_being_dragged` reads
//! like a cheap lookup and is an exclusive lock on the whole context, which is why the pass-wide
//! answers are hoisted into [`RowPass`] before the loop. The chosen row, the focused one, a row
//! being dragged and one just saved are exempt: each of them may have to scroll itself into view.
//! Most frames have none of the last two, and then [`skip_run`] lets go of a whole run of gaps at
//! once, asking the same question on a copy of the cursor instead of once per row.
//!
//! **Hover.** Two slots, one frame apart. A row must know whether it is highlighted *before* it
//! draws, which is before it can learn whether the pointer is over it, so it reads last frame's
//! answer; the pending slot is what stops the highlight sticking to a row that has since been
//! scrolled away, filtered out or deleted. Those slots now only decide the chosen row's own
//! hover shade; the wash under an ordinary row is one shape for the whole list that glides from
//! row to row — see [`Glide`].
//!
//! **Drag and drop.** A drop is a call to `AppState::assign_folder_to_triggers` and nothing moves in
//! `expansions.yml`. The targets are the folders of the drop island, the pill the round «+» becomes
//! while something is being dragged ([`crate::ui::drop_island`]). `DRAG_START_DISTANCE` keeps an ordinary click from becoming a drag,
//! and `drag_autoscroll` must be called from *inside* the `ScrollArea` closure.
//!
//! **Choosing several.** An explicit mode, entered from the `…` menu and never by accident — except by
//! Ctrl- or Shift-clicking a row, which is what someone who already knows Windows will try first.
//! Changing folder or search empties the selection and says so, because a selection that survives a
//! filter change is a selection nobody can see.

mod dock;
mod drag;
mod modals;
mod motion;
mod row;

use crate::app::{
    accent, hairline, truncate, AppState, DragPayload, ListCache, ListRow, PendingConfirmKind, View,
};
use crate::i18n::fill;
use crate::ui::controls::{self, Tone};
use crate::ui::edit_form::EditState;
use crate::ui::glyphs::{self, Glyph};
use crate::ui::island::{ease_out_back, Source};
use crate::ui::keys;
use crate::ui::studio;

pub use dock::{hold_new_button, raise_new_button};
pub(crate) use dock::{lift, NEW_BUTTON, PLUS_ARM, PLUS_STROKE};
pub use modals::{show_create_folder_modal, show_move_modal, show_pending_confirm, show_rename_modal};

use dock::{dock, BOUNCE, NEW_BUTTON_ROOM};
use drag::{
    drag_is_deliberate, drag_source, drop_island_key, drop_targets, list_span_key, pair_name_box, pair_onto, pair_shown, pairing_key,
    recent_folders_key, remember_folder, ride_begin, ride_end, Pairing,
};
use motion::{start_shuffle, start_travel, start_vanish, Travels};
use row::{show_row, show_row_inner, GRID_CARD_MIN};

/// Where the pointer currently is, remembered between frames so a row can tint itself without
/// taking a hover sense of its own that would compete with the buttons inside it. Stored as an
/// `Id` rather than the trigger text: it is read once per row per frame, and an `Id` is a plain
/// integer where a `String` would be a copy.
fn hovered_row_key() -> egui::Id {
    egui::Id::new("hovered_row")
}

/// Where a row reports, as it is drawn, that the pointer is over it — read back on the *next* frame.
///
/// Two slots, not one, and the reason is the order things happen in. A row has to know whether it is
/// the highlighted one *before* it draws itself, which is before it can find out whether the pointer
/// is over it; so what it reads has to be the previous frame's answer. Clearing the single slot at
/// the top of a frame would therefore mean no row ever reads a highlight at all.
///
/// With a pending slot the highlight also stops being sticky, which is what this is really for. The
/// old single slot was only ever written to, never cleared, so the last row the pointer touched
/// stayed lit — after the pointer moved to a different part of the window, after it left the window
/// entirely, indefinitely. Now nothing writes to the pending slot unless a row is genuinely under
/// the pointer, and the swap at the start of the next frame drops whatever is stale: a row that was
/// left behind, scrolled out of the list, filtered away by the search, or deleted.
fn hovered_row_pending_key() -> egui::Id {
    egui::Id::new("hovered_row_pending")
}

/// Promotes what the rows reported last frame into the answer they will read this frame.
fn begin_hover_frame(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        match d.get_temp::<egui::Id>(hovered_row_pending_key()) {
            Some(id) => {
                d.insert_temp(hovered_row_key(), id);
            }
            None => d.remove::<egui::Id>(hovered_row_key()),
        }
        d.remove::<egui::Id>(hovered_row_pending_key());
    });
}

/// Asks for one more frame when what the rows just reported differs from what they were shown.
///
/// Without this the highlight would linger on the way out. The pointer leaving the window is a
/// single event: the frame it arrives in still draws the old highlight (that frame read the
/// previous answer), and the corrected frame only happens if something asks for one. Nothing else
/// would — there is no more input to react to.
fn end_hover_frame(ctx: &egui::Context) {
    let (shown, reported) = ctx.data(|d| {
        (
            d.get_temp::<egui::Id>(hovered_row_key()),
            d.get_temp::<egui::Id>(hovered_row_pending_key()),
        )
    });
    if shown != reported {
        ctx.request_repaint();
    }
}

// ---------------------------------------------------------------------------------------------
// Fluid hover
// ---------------------------------------------------------------------------------------------

/// The one wash that follows the pointer down the list. Rows do not tint themselves on hover: a
/// single shape, painted under all of them, glides from the row it was on to the row the pointer
/// is on now, so moving down the list reads as one movement instead of a row going dark and
/// another lighting up. It moves like every other wash in Khipu ([`crate::ui::glide::Wash`]).
///
/// Positions are kept relative to the top of the list's content, not the screen, so scrolling
/// carries the wash with its row instead of leaving it to catch up. That is also why the list does
/// not use [`crate::ui::glide`]'s groups, which measure from their first control: here the first
/// row drawn changes with every scroll, because rows off screen are not drawn at all.
type Glide = crate::ui::glide::Wash;

fn glide_key() -> egui::Id {
    egui::Id::new("library-glide")
}

/// Where the row under the pointer reports its rectangle, this frame.
fn glide_target_key() -> egui::Id {
    egui::Id::new("library-glide-target")
}

/// Moves the wash one frame towards the row the pointer is over, and paints it into `slot`.
fn glide(ui: &egui::Ui, slot: egui::layers::ShapeIdx, origin: f32, is_light: bool) {
    let ctx = ui.ctx();
    let target = ctx.data_mut(|d| {
        let rect = d.get_temp::<egui::Rect>(glide_target_key());
        d.remove::<egui::Rect>(glide_target_key());
        rect
    });
    let mut g = ctx.data(|d| d.get_temp::<Glide>(glide_key())).unwrap_or_default();
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 1.0 / 20.0);
    let lift = egui::vec2(0.0, origin);
    if g.step(target.map(|r| r.translate(-lift)), dt) {
        ctx.request_repaint();
    }
    if g.alpha > 0.0 {
        ui.painter().set(
            slot,
            egui::epaint::RectShape::filled(
                g.rect.translate(lift),
                controls::RADIUS_CONTROL,
                crate::app::hover_tint(is_light).gamma_multiply(g.alpha),
            ),
        );
    }
    ctx.data_mut(|d| d.insert_temp(glide_key(), g));
}

/// The stretch of the list the wash covers right now, in screen coordinates — where the rules
/// between rows stand aside, since a hairline through a tinted block reads as damage. Only while
/// the wash is solid enough to be the thing the eye sees there.
fn glide_band(ctx: &egui::Context, origin: f32) -> Option<egui::Rangef> {
    let g = ctx.data(|d| d.get_temp::<Glide>(glide_key()))?;
    (g.alpha > 0.35).then(|| egui::Rangef::new(origin + g.rect.top() - 0.5, origin + g.rect.bottom() + 0.5))
}

// ---------------------------------------------------------------------------------------------
// Pointing at what just happened
// ---------------------------------------------------------------------------------------------

/// How long a just-saved expansion stays lit, and how much of that it spends fading out.
///
/// Long enough to find with the eye once the editor has closed, short enough to be gone before
/// anyone could mistake it for a selection.
const FLASH_SECONDS: f64 = 2.0;
const FLASH_FADE: f64 = 0.8;

fn flash_key() -> egui::Id {
    egui::Id::new("library-flash")
}

/// When the countdown actually began, written by the first frame that draws the flash rather than
/// by the editor. See [`flash_now`] for why those are not the same moment.
fn flash_started_key() -> egui::Id {
    egui::Id::new("library-flash-started")
}

/// Set with the flash and cleared by the row that used it, so the list is scrolled *once* rather
/// than pinned to that row for the whole two seconds.
fn flash_scroll_key() -> egui::Id {
    egui::Id::new("library-flash-scroll")
}

/// Names the expansion the library should point at as soon as it is on screen again.
///
/// The plan asks that saving return you to the search, folder and position you left — and then say
/// which row you just changed, because a list that comes back looking exactly as it did is a list
/// that says nothing happened. Called by the editor on its way out; nothing else writes here.
///
/// Kept in egui's temporary memory, like the open row and the folder filter: it is something the
/// screen is doing for two seconds, not a fact about the user's expansions.
pub(super) fn mark_saved(ctx: &egui::Context, trigger: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(flash_key(), trigger.to_owned());
        // A flash left over from an earlier save has no claim on this one's two seconds.
        d.remove::<f64>(flash_started_key());
        d.insert_temp(flash_scroll_key(), true);
    });
}

/// Which row is lit right now and how brightly, or `None` once its two seconds are up.
///
/// The clock starts here, on the first frame that can actually show the row, and **not** when
/// [`mark_saved`] was called. Between those two moments sits the whole of saving: the file is
/// written and flushed to the disk, which on a slow USB stick blocks this thread for a while. egui's
/// `time` is wall-clock, so the frame after a save can arrive seconds later than the one that asked
/// for the flash — stamping the start time in `mark_saved` meant the countdown was already spent
/// before a single frame was drawn, and the row was never lit at all.
fn flash_now(ctx: &egui::Context) -> Option<(egui::Id, f32)> {
    let trigger = ctx.data(|d| d.get_temp::<String>(flash_key()))?;
    // The clock is read *before* the data store is locked. Both of them live on the context, and
    // asking for one from inside the other deadlocks — it is not a borrow the compiler can catch.
    let now = ctx.input(|i| i.time);
    let started = match ctx.data(|d| d.get_temp::<f64>(flash_started_key())) {
        Some(started) => started,
        None => {
            ctx.data_mut(|d| d.insert_temp(flash_started_key(), now));
            now
        }
    };
    let left = FLASH_SECONDS - (now - started);
    if left <= 0.0 {
        ctx.data_mut(|d| {
            d.remove::<String>(flash_key());
            d.remove::<f64>(flash_started_key());
            d.remove::<bool>(flash_scroll_key());
        });
        return None;
    }
    // Nothing else is asking for frames while the pointer sits still, so without this the row
    // would stay lit until the user next moved the mouse.
    ctx.request_repaint();
    // With Windows' animation effects off the tint does not fade: it is there, and then it is not.
    let amount = if crate::theme::animations_enabled() { (left / FLASH_FADE).min(1.0) } else { 1.0 };
    Some((row_id(&trigger), amount as f32))
}

// ---------------------------------------------------------------------------------------------
// Glyph safety
// ---------------------------------------------------------------------------------------------

/// Picks the first glyph the installed fonts actually draw, falling back to plain text.
///
/// Asked of `family`, which has to be the family the caller then draws in, or the answer is about
/// the wrong fonts. For the buttons that is the icon family — Ubuntu-Light + NotoEmoji +
/// emoji-icon-font, and no face read off the machine. `Hack` is in none of them, so a symbol that
/// lives only there (U+25BE `▾`, for one) would come out as an empty box in an ordinary button,
/// which is exactly the bug this exists to make impossible. Rather than hand-picking glyphs and
/// hoping, we ask the font at runtime.
///
/// The asking is [`crate::fonts::can_draw`], and not egui's own `has_glyph`, which is wrong here
/// in a way that costs real glyphs: it reports every emoji as missing. That is why this used to
/// answer `?` for a light bulb and nothing at all for a warning sign.
///
/// The answer is cached in egui's own memory, keyed by the candidate list, so the fonts are asked
/// once per candidate set for the whole lifetime of the process rather than once per widget per
/// frame.
fn glyph(
    ctx: &egui::Context,
    family: egui::FontFamily,
    candidates: &[char],
    fallback: &str,
) -> String {
    let key = egui::Id::new("glyph_cache").with(candidates).with(&family);
    if let Some(cached) = ctx.data(|d| d.get_temp::<String>(key)) {
        return cached;
    }
    let found = candidates
        .iter()
        .copied()
        .find(|c| crate::fonts::can_draw(ctx, family.clone(), *c))
        .map(|c| c.to_string())
        .unwrap_or_else(|| fallback.to_string());
    ctx.data_mut(|d| d.insert_temp(key, found.clone()));
    found
}

/// "Show more" chevron. `⏷` lives in emoji-icon-font and `⬇` in NotoEmoji, both of which egui
/// bundles, so both are in the icon family; the plain-text fallback keeps this legible even if
/// neither resolves.
fn expand_glyph(ctx: &egui::Context) -> String {
    glyph(ctx, crate::fonts::icons_family(), &['⏷', '⬇'], "+")
}

// ---------------------------------------------------------------------------------------------
// Where the screen's own state lives
// ---------------------------------------------------------------------------------------------

/// Whether the library is in "pick several" mode. Kept in egui's temporary memory rather than in
/// `AppState`: it is a way of looking at the list, not a fact about the user's expansions, and it
/// should not survive a restart.
fn select_mode(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new("library-select-mode")).unwrap_or(false))
}

fn set_select_mode(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| {
        if on {
            d.insert_temp(egui::Id::new("library-select-mode"), true);
        } else {
            d.remove::<bool>(egui::Id::new("library-select-mode"));
        }
    });
}

/// The current row, if any: the one marked with the accent bar, that the arrows move from, Enter
/// and Delete act on, and the list comes back to after the editor closes.
fn open_row(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(egui::Id::new("library-open-row")))
}

fn set_open_row(ctx: &egui::Context, trigger: Option<&str>) {
    ctx.data_mut(|d| match trigger {
        Some(t) => {
            d.insert_temp(egui::Id::new("library-open-row"), t.to_owned());
        }
        None => d.remove::<String>(egui::Id::new("library-open-row")),
    });
}

fn move_targets_key() -> egui::Id {
    egui::Id::new("library-move-targets")
}

fn create_folder_key() -> egui::Id {
    egui::Id::new("library-create-folder")
}

/// The expansion being given a new trigger, and the trigger as typed so far.
fn rename_key() -> egui::Id {
    egui::Id::new("library-rename")
}

/// Whether this card is what an open question is about: its right-click menu, or the rename,
/// move or delete that menu went on to ask. A whole selection is already marked as selected.
fn in_question(ctx: &egui::Context, state: &AppState, drag_id: egui::Id, trigger: &str) -> bool {
    // The id `Popup::context_menu` gives the card's menu (`Popup::default_response_id`).
    if egui::Popup::is_id_open(ctx, drag_id.with("popup")) {
        return true;
    }
    if ctx.data(|d| d.get_temp::<(String, String)>(rename_key())).is_some_and(|(old, _)| old == trigger) {
        return true;
    }
    if ctx
        .data(|d| d.get_temp::<Vec<String>>(move_targets_key()))
        .is_some_and(|targets| matches!(targets.as_slice(), [only] if only == trigger))
    {
        return true;
    }
    match &state.pending_confirm {
        Some(crate::app::PendingConfirm { kind: crate::app::PendingConfirmKind::DeleteOne { index }, .. }) => {
            state.match_file.entries.get(*index).is_some_and(|e| e.trigger_str() == trigger)
        }
        _ => false,
    }
}

/// Whether what is open is about some other card. The current card gives its mark up to that one
/// meanwhile: two marked alike would not say which the menu is for.
fn another_in_question(ctx: &egui::Context, state: &AppState, list: &ListCache, visible: &[usize], trigger: &str) -> bool {
    let asking = egui::Popup::is_any_open(ctx)
        || state.pending_confirm.is_some()
        || ctx.data(|d| d.get_temp::<(String, String)>(rename_key()).is_some() || d.get_temp::<Vec<String>>(move_targets_key()).is_some());
    asking
        && visible.iter().map(|&i| list.rows[i].trigger.as_str())
            .any(|other| other != trigger && in_question(ctx, state, row_id(other), other))
}

/// What a card's right-click menu was asked to do.
enum RowMenu {
    Favorite,
    Move,
    Rename,
    Switch,
    Delete,
}

/// Opens the "move to a folder" question for a set of expansions.
fn ask_to_move(ctx: &egui::Context, triggers: Vec<String>) {
    if triggers.is_empty() {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(move_targets_key(), triggers));
}

// ---------------------------------------------------------------------------------------------
// Rows: measurement and virtualization
// ---------------------------------------------------------------------------------------------

/// The things every row would otherwise ask egui for on its own, read once for the whole pass.
///
/// Both questions were being asked per row, and both were being asked *before* the virtualization
/// check that throws most rows away — so a list of a few thousand expansions paid for them a few
/// thousand times a frame to draw fifteen. `Context::is_being_dragged` is the expensive one: it
/// resolves to `interaction_snapshot`, which takes an exclusive lock on the whole context
/// (egui 0.36.2, `context.rs`), not the cheap read it reads like.
///
/// Hoisting is exact rather than an approximation: `dragged_id` is a snapshot fixed for the length
/// of a pass, the row height is measured from rows drawn in this same density, and the hovered row
/// is only ever written by [`begin_hover_frame`], before any row draws.
#[derive(Clone, Copy)]
struct RowPass<'a> {
    dragged_id: Option<egui::Id>,
    /// Last frame's answer to which row the pointer is over — see [`hovered_row_pending_key`].
    hovered: Option<egui::Id>,
    /// How far the trigger sits below centre to share the replacement's baseline. It turns on the
    /// two text styles and nothing else, so the first row drawn measures it, in its own `Ui`, and
    /// every other row of the pass reuses that answer — see [`controls::baseline_drop`].
    baseline_drop: &'a std::cell::Cell<Option<f32>>,
    /// `None` until the first row has ever been measured, which draws the whole list in full for
    /// exactly one frame — the list can be slow once, never wrong.
    known_height: Option<f32>,
    compact: bool,
    /// Cards in a grid instead of rows — see [`show_grid`]. In it, `known_height` is the height of
    /// one line of cards, the gap below it included.
    grid: bool,
    select_mode: bool,
    /// Width of the "when you type" column, so every replacement in the list starts on one line.
    trigger_w: f32,
    /// The row saved a moment ago and how lit it still is — see [`flash_now`]. Hoisted like the
    /// rest: it is one answer for the whole pass, and it reads the clock to get it.
    flash: Option<(egui::Id, f32)>,
    /// Where the hover wash stands — see [`glide_band`]. Filled in inside the scroll area, the
    /// only place that knows where the list's content starts.
    glide: Option<egui::Rangef>,
    /// What the search box holds, lowercased: drawn in the accent wherever a row contains it, so
    /// the list shows where each row matched.
    needle: &'a str,
    /// What a form's mark says under the pointer, in the app's language.
    form_tip: &'a str,
    /// The row another was dropped on, asking for the name of the folder the two will share — see
    /// [`Pairing`]. Always drawn, wherever it is.
    paired: Option<egui::Id>,
    /// Several expansions are being carried at once: every chosen row but the one held rides along
    /// with it — see [`Ride`].
    riding: bool,
    /// The ride is over and its cards are on their way back to their places.
    returning: bool,
    /// The rows that have joined the ride so far, drawn wherever they are until it ends.
    joined: &'a std::collections::HashSet<egui::Id>,
}

fn row_pass<'a>(
    ui: &egui::Ui,
    compact: bool,
    grid: bool,
    select_mode: bool,
    trigger_w: f32,
    baseline_drop: &'a std::cell::Cell<Option<f32>>,
    needle: &'a str,
    form_tip: &'a str,
    joined: &'a std::collections::HashSet<egui::Id>,
    returning: bool,
) -> RowPass<'a> {
    let dragged_id = ui.ctx().dragged_id();
    RowPass {
        dragged_id,
        hovered: ui.ctx().data(|d| d.get_temp::<egui::Id>(hovered_row_key())),
        baseline_drop,
        known_height: ui
            .ctx()
            .data(|d| d.get_temp::<f32>(row_height_key(compact, grid, select_mode))),
        compact,
        grid,
        select_mode,
        trigger_w,
        flash: flash_now(ui.ctx()),
        glide: None,
        needle,
        form_tip,
        paired: ui.ctx().data(|d| d.get_temp::<Pairing>(pairing_key())).map(|p| row_id(&p.onto)),
        riding: dragged_id.is_some()
            && egui::DragAndDrop::payload::<DragPayload>(ui.ctx()).is_some_and(|p| p.len() > 1),
        returning,
        joined,
    }
}

fn row_height_key(compact: bool, grid: bool, select_mode: bool) -> egui::Id {
    egui::Id::new("row_advance").with(compact).with(grid).with(select_mode)
}

/// Width of the trigger column: a share of what there is, never below the plan's minimum and never
/// so wide that the replacement loses its own column.
///
/// The reference lays the two out as `.65fr` against `1.7fr`; this is that ratio, bounded. It is a
/// *minimum* for the label inside it — a longer trigger is allowed to push past rather than being
/// cut short, because the name of the thing is what you are scanning for.
fn trigger_column(available: f32) -> f32 {
    (available * 0.28).clamp(92.0, 210.0)
}

/// The triggers a Shift-click range is allowed to run over: what the filter leaves visible, in the
/// order it is drawn.
///
/// Built at the moment of the click rather than kept beside the list: a range is only ever needed on
/// the frame a row is actually clicked, which is at most one row in the whole list.
fn visible_order(list: &ListCache, visible: &[usize]) -> Vec<String> {
    visible.iter().map(|&i| list.rows[i].trigger.clone()).collect()
}

// ---------------------------------------------------------------------------------------------
// The box drawn to pick several
// ---------------------------------------------------------------------------------------------

/// A box being dragged across the list from somewhere no expansion is, picking every one it
/// touches, as in File Explorer. Its corner is kept in the list's own coordinates, so it stays on
/// the expansions it started beside while the list scrolls under it.
#[derive(Clone)]
struct Marquee {
    anchor: egui::Vec2,
    /// What was already picked when the box began with Ctrl held, and stays picked whatever the
    /// box does. Empty without Ctrl: the box alone says what is picked.
    kept: std::collections::BTreeSet<String>,
}

fn marquee_key() -> egui::Id {
    egui::Id::new("library-marquee")
}

/// This frame's box on screen, for each card to tell whether it is inside.
fn marquee_rect_key() -> egui::Id {
    egui::Id::new("library-marquee-rect")
}

/// The cards the box touched this frame, as they are drawn.
fn marquee_hits_key() -> egui::Id {
    egui::Id::new("library-marquee-hits")
}

/// The box as it was let go, in the list's coordinates, and when: it fades rather than vanishes.
fn marquee_fade_key() -> egui::Id {
    egui::Id::new("library-marquee-fade")
}

/// How long the box takes to fade once it is let go.
const MARQUEE_FADE: f64 = 0.15;

/// This frame's box, for a card deciding whether it may be left undrawn.
fn marquee_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(marquee_rect_key()))
}

/// Whether the band `top..top + height` of the list lies under the box: such a card is drawn
/// even far off screen, since the box picks it only by drawing it.
fn under_marquee(ctx: &egui::Context, top: f32, height: f32) -> bool {
    marquee_rect(ctx).is_some_and(|r| r.y_range().intersects(egui::Rangef::new(top, top + height)))
}

/// Starts, follows and ends the box. Called inside the list's scroll area before any card, so
/// every card is laid over the empty space it answers for and keeps its own presses and drags;
/// `origin` is the top-left of the list's content. Returns the box on screen while there is one,
/// and whether this is the frame it was let go.
fn marquee_begin(ui: &egui::Ui, state: &AppState, origin: egui::Pos2) -> Option<(egui::Rect, bool)> {
    let ctx = ui.ctx();
    let resp = ui.interact(ui.clip_rect(), egui::Id::new("library-marquee-area"), egui::Sense::DRAG);
    if resp.drag_started()
        && let Some(press) = ui.input(|i| i.pointer.press_origin())
    {
        let kept = if ui.input(|i| i.modifiers.command) { state.selected.clone() } else { Default::default() };
        ctx.data_mut(|d| d.insert_temp(marquee_key(), Marquee { anchor: press - origin, kept }));
    }
    let ending = resp.drag_stopped();
    let held = resp.dragged() || ending;
    let pointer = ctx.pointer_latest_pos();
    let marquee = ctx.data(|d| d.get_temp::<Marquee>(marquee_key()));
    match (marquee, pointer, held) {
        (Some(m), Some(pointer), true) => {
            let rect = egui::Rect::from_two_pos(origin + m.anchor, pointer);
            ctx.data_mut(|d| {
                d.insert_temp(marquee_rect_key(), rect);
                d.insert_temp(marquee_hits_key(), Vec::<String>::new());
            });
            Some((rect, ending))
        }
        (Some(_), ..) => {
            // Lost without being let go (the window lost the pointer): drop it as it stands.
            ctx.data_mut(|d| {
                d.remove::<Marquee>(marquee_key());
                d.remove::<egui::Rect>(marquee_rect_key());
            });
            None
        }
        _ => None,
    }
}

/// After the cards: picks what the box touched, draws it over them, and on the frame it is let
/// go hands the pick to the picking mode, as a Ctrl-click does.
fn marquee_end(ui: &egui::Ui, state: &mut AppState, origin: egui::Pos2, boxed: Option<(egui::Rect, bool)>) {
    let ctx = ui.ctx().clone();
    let accent_color = accent(ui.visuals());
    let paint = |rect: egui::Rect, amount: f32| {
        // Explorer's box: square, the accent thinly round it and faintly through it.
        ui.painter().rect(
            rect,
            0.0,
            accent_color.gamma_multiply(0.18 * amount),
            egui::Stroke::new(1.0, accent_color.gamma_multiply(amount)),
            egui::StrokeKind::Inside,
        );
    };

    if let Some((rect, ending)) = boxed {
        let hits = ctx.data_mut(|d| d.remove_temp::<Vec<String>>(marquee_hits_key())).unwrap_or_default();
        if let Some(m) = ctx.data(|d| d.get_temp::<Marquee>(marquee_key())) {
            let mut picked = m.kept;
            picked.extend(hits);
            if picked != state.selected {
                state.set_selection(picked);
            }
        }
        paint(rect, 1.0);
        if ending {
            // Read before `data_mut`: both lock the context, and nesting them never returns.
            let now = ctx.input(|i| i.time);
            ctx.data_mut(|d| {
                d.remove::<Marquee>(marquee_key());
                d.remove::<egui::Rect>(marquee_rect_key());
                d.insert_temp(marquee_fade_key(), (rect.translate(-origin.to_vec2()), now));
            });
            if !state.selected.is_empty() {
                set_select_mode(&ctx, true);
                set_open_row(&ctx, None);
            }
        }
        ctx.request_repaint();
        return;
    }

    if let Some((rect, since)) = ctx.data(|d| d.get_temp::<(egui::Rect, f64)>(marquee_fade_key())) {
        let gone = if crate::theme::animations_enabled() {
            ((ctx.input(|i| i.time) - since) / MARQUEE_FADE) as f32
        } else {
            1.0
        };
        if gone >= 1.0 {
            ctx.data_mut(|d| d.remove::<(egui::Rect, f64)>(marquee_fade_key()));
        } else {
            paint(rect.translate(origin.to_vec2()), 1.0 - egui::emath::easing::cubic_out(gone));
            ctx.request_repaint();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Drag auto-scroll
// ---------------------------------------------------------------------------------------------

/// Height of the band at each edge of the list that starts auto-scrolling, in points.
const AUTOSCROLL_ZONE: f32 = 46.0;
/// The much thinner band right at the very edge that always scrolls at full speed.
const AUTOSCROLL_TURBO_ZONE: f32 = 12.0;
const AUTOSCROLL_MIN_SPEED: f32 = 90.0;
const AUTOSCROLL_MAX_SPEED: f32 = 900.0;

/// While a row drag is in flight, scrolls the list when the pointer nears its top or bottom edge,
/// so items can be dropped somewhere far away without letting go.
///
/// Must be called from *inside* the `ScrollArea`'s closure: `Ui::scroll_with_delta` writes into the
/// per-pass state that the enclosing scroll area consumes, so calling it elsewhere would silently
/// do nothing.
///
/// Speed is expressed in points per second and multiplied by the frame's own delta time, so the
/// scroll feels identical regardless of frame rate; and it only requests continuous repaints while
/// it is actually scrolling, leaving the app's normal idle throttling untouched the rest of the time.
fn drag_autoscroll(ui: &egui::Ui) {
    let boxing = ui.ctx().data(|d| d.get_temp::<Marquee>(marquee_key())).is_some();
    if !boxing && !egui::DragAndDrop::has_payload_of_type::<DragPayload>(ui.ctx()) {
        return;
    }
    let Some(pointer) = ui.ctx().pointer_latest_pos() else {
        return;
    };

    // The visible window into the list, in screen coordinates.
    let view = ui.clip_rect();
    if view.height() <= AUTOSCROLL_ZONE * 2.0 {
        return; // Too short to have meaningful edges.
    }

    let from_top = pointer.y - view.top();
    let from_bottom = view.bottom() - pointer.y;

    // Ignore the pointer entirely once it has left the list horizontally or vertically, so hovering
    // over the chips above the list never scrolls it.
    if pointer.x < view.left() || pointer.x > view.right() {
        return;
    }
    // Nor while it is over the drop island, which floats over the list's foot.
    let pill = ui.ctx().data(|d| d.get_temp::<egui::Rect>(drop_island_key()));
    if pill.is_some_and(|p| p.expand(controls::GAP_SECTION).contains(pointer)) {
        return;
    }
    if from_top < -AUTOSCROLL_TURBO_ZONE || from_bottom < -AUTOSCROLL_TURBO_ZONE {
        return;
    }

    // `depth` is 0 at the inner edge of the band and 1 at the outer edge (or beyond).
    let (direction, depth) = if from_top < AUTOSCROLL_ZONE {
        (-1.0, (AUTOSCROLL_ZONE - from_top) / AUTOSCROLL_ZONE)
    } else if from_bottom < AUTOSCROLL_ZONE {
        (1.0, (AUTOSCROLL_ZONE - from_bottom) / AUTOSCROLL_ZONE)
    } else {
        return;
    };

    let in_turbo = from_top < AUTOSCROLL_TURBO_ZONE || from_bottom < AUTOSCROLL_TURBO_ZONE;
    let speed = if in_turbo {
        AUTOSCROLL_MAX_SPEED
    } else {
        // Squared easing: gentle for most of the band, ramping up as you push further into it.
        let t = depth.clamp(0.0, 1.0);
        AUTOSCROLL_MIN_SPEED + (AUTOSCROLL_MAX_SPEED - AUTOSCROLL_MIN_SPEED) * t * t
    };

    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 1.0 / 20.0);
    let distance = speed * dt * direction;

    // `PassState::scroll_delta` is negated by the scroll area before being applied, so a *negative*
    // y here moves the view further down the list.
    ui.scroll_with_delta_animation(
        egui::vec2(0.0, -distance),
        egui::style::ScrollAnimation::none(),
    );
    ui.ctx().request_repaint();
}

// ---------------------------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------------------------

/// The list never gets less than this, however small the window: below it the list stops being a
/// list. One full row.
const LIST_MIN_HEIGHT: f32 = 56.0;
/// The star at the far end of a favourite's row: a step under an icon in a control, as a mark
/// beside text is.
const ROW_STAR: f32 = 14.0;
/// The widest the search box gets. A search box across the whole window is a search box nobody's
/// eye goes to.
const SEARCH_MAX: f32 = 340.0;
const SEARCH_MIN: f32 = 180.0;

fn search_id() -> egui::Id {
    egui::Id::new("library-search")
}

/// Whether the search box had the keyboard at the end of the last frame. egui takes focus away on
/// Esc before this screen runs, so without it the Esc that should empty the search could not be
/// told apart from the Esc that should let go of the current row.
fn search_had_focus_key() -> egui::Id {
    egui::Id::new("library-search-had-focus")
}

/// Set when the choice moved by keyboard, so the row that is now chosen scrolls itself into view
/// once, the way the row saved a moment ago does.
fn scroll_to_open_key() -> egui::Id {
    egui::Id::new("library-scroll-to-open")
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    let ctx = ui.ctx().clone();
    begin_hover_frame(&ctx);
    // Read before anything on this screen draws a popup: a popup closes itself on the Esc of this
    // frame, and that Esc is then spent — it must not also let go of the row behind it.
    let popup_was_open = egui::Popup::is_any_open(&ctx);
    let is_light = !ui.visuals().dark_mode;
    // A drag the window loses the focus in is over. Windows hands the button's release to whatever
    // took the focus (Alt+Tab, a notification), egui never hears it, and the row would come back
    // still on the hand, to be dropped by the next click wherever that lands.
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))))
        && (ctx.dragged_id().is_some() || egui::DragAndDrop::has_any_payload(&ctx))
    {
        egui::DragAndDrop::clear_payload(&ctx);
        ctx.stop_dragging();
    }
    // Text let go on the list from another program: a new expansion that says it, as Ctrl+V.
    if state.pending_confirm.is_none()
        && state.pending_transfer.is_none()
        && !state.settings_open
        && !state.whats_new_open
        && !popup_was_open
    {
        crate::textdrop::list_ready(&ctx);
        if let Some(text) = crate::textdrop::take() {
            studio::create_from_paste(&ctx, state, &text);
        }
    }

    // A folder that has since been renamed or deleted would filter the list down to nothing and
    // give no way back. Falling back to "all" is the only honest answer.
    let mut active = studio::filter(&ctx);
    if let Some(folder) = active.clone().filter(|f| !f.is_empty())
        && !state.list().folder_names.contains(&folder)
    {
        studio::set_filter(&ctx, state, None);
        active = None;
    }

    let list = state.list();
    if list.live && !dock::put_away(&ctx) {
        // A date row shows the time it is; it is redrawn when the minute turns, and not before.
        ui.ctx().request_repaint_after(crate::app::seconds_to_next_minute());
    }
    // Which rows the filter leaves, in the order the file has them. Borrowed from the cache's own
    // grouping, so a frame costs neither a scan of the expansions nor a copy of the indices.
    let visible: &[usize] = match active.as_deref() {
        None => &list.all,
        Some("") => &list.ungrouped,
        Some(folder) => list
            .grouped
            .iter()
            .find(|(name, _)| name == folder)
            .map_or(&[], |(_, indices)| indices.as_slice()),
    };
    // The star narrows whatever the folder picker shows. Only then is a list of its own built; the
    // rest of the time the cache's grouping is borrowed as it is.
    let starred: Vec<usize>;
    let visible: &[usize] = if studio::favorites_only(&ctx) {
        starred = visible.iter().copied().filter(|&i| list.rows[i].favorite).collect();
        &starred
    } else {
        visible
    };

    // The current row has to be one the list is showing: the arrows move from a row on the screen,
    // not from one the search has just filtered away.
    if open_row(&ctx).is_some_and(|t| !visible.iter().any(|&i| list.rows[i].trigger == t)) {
        set_open_row(&ctx, None);
    }

    header(ui, state, is_light);
    ui.add_space(controls::GAP_WIDE);
    search_row(ui, state, &list, active.as_deref());
    ui.add_space(controls::GAP_WIDE);
    let full = ui.available_rect_before_wrap();
    ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
        library(ui, state, &list, visible, active.as_deref(), is_light);
    });
    // After the list, so it is drawn over the rows and answers the click before them.
    dock(ui, state, &list, visible, full);
    ui.advance_cursor_after_rect(full);

    keyboard(ui, state, &list, visible, active.as_deref(), popup_was_open);
    end_hover_frame(&ctx);
}

// --- The top of the screen --------------------------------------------------------------------

/// The size of the dot beside «Activo».
const STATUS_DOT: f32 = 8.0;

/// Whether expansions are working, as a word and a dot. The word says it for everyone; the dot's
/// colour says it at a glance, and its shape changes too — full while running, a ring while paused
/// — so no one needs to tell green from amber to read it.
fn status_parts(state: &AppState, is_light: bool) -> (egui::Color32, &'static str, bool) {
    if crate::typing_watch::failed() {
        (
            crate::app::danger(is_light),
            studio::text(state, "Sin respuesta", "Not responding", "Hindi tumutugon", "जवाब नहीं"),
            true,
        )
    } else if state.paused || crate::typing_watch::yielded() {
        (
            crate::app::caution(is_light),
            studio::text(state, "Pausado", "Paused", "Naka-pause", "रुका हुआ"),
            false,
        )
    } else {
        (
            crate::app::success(is_light),
            studio::text(state, "Activo", "Active", "Aktibo", "सक्रिय"),
            true,
        )
    }
}

fn status_width(ui: &egui::Ui, state: &AppState, is_light: bool) -> f32 {
    let (_, word, _) = status_parts(state, is_light);
    let galley = ui.painter().layout_no_wrap(
        word.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        egui::Color32::PLACEHOLDER,
    );
    STATUS_DOT + controls::GAP + galley.size().x
}

fn status(ui: &mut egui::Ui, state: &AppState, is_light: bool) {
    let (colour, word, filled) = status_parts(state, is_light);
    let galley = ui.painter().layout_no_wrap(
        word.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        crate::app::secondary_text(is_light),
    );
    let size = egui::vec2(STATUS_DOT + controls::GAP + galley.size().x, controls::FIELD_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let top = rect.center().y - galley.size().y * 0.5;
    // Centred on the letters, not on the line box: the box keeps room for descenders and line
    // spacing, so its middle sits above the word and a dot there looks pinned to the top. The
    // letters' own middle is halfway between the baseline and the top of the capitals, which are
    // drawn a lift above where they are laid out (see [`crate::fonts::TEXT_LIFT`]).
    let font_size = egui::TextStyle::Body.resolve(ui.style()).size;
    let letters_middle =
        top + controls::baseline(&galley) - crate::fonts::TEXT_LIFT - font_size * controls::CAP_HEIGHT * 0.5;
    let centre = egui::pos2(rect.left() + STATUS_DOT * 0.5, letters_middle);
    if filled {
        ui.painter().circle_filled(centre, STATUS_DOT * 0.5, colour);
    } else {
        ui.painter()
            .circle_stroke(centre, STATUS_DOT * 0.5 - 0.75, egui::Stroke::new(1.5, colour));
    }
    ui.painter().galley(
        egui::pos2(rect.left() + STATUS_DOT + controls::GAP, top),
        galley,
        egui::Color32::PLACEHOLDER,
    );
    if crate::typing_watch::failed() {
        response.on_hover_text(studio::text(
            state,
            "Las expansiones al escribir se detuvieron. Cierra Khipu desde la bandeja y vuelve a abrirlo.",
            "Expansions stopped working as you type. Quit Khipu from the system tray and open it again.",
            "Huminto ang mga expansion habang nagta-type. Isara ang Khipu mula sa system tray at buksan itong muli.",
            "टाइप करते समय विस्तार काम नहीं कर रहे हैं। सिस्टम ट्रे से Khipu बंद करके दोबारा खोलें।",
        ));
    }
}

/// How wide the three command buttons are together.
fn commands_width() -> f32 {
    3.0 * controls::FIELD_HEIGHT + 2.0 * controls::GAP_TIGHT
}

/// Whether expansions are working on the left, the title in the middle, three commands on the right. On a
/// window too narrow for the three on one line, the title moves to a line of its own below them —
/// it is never cut short.
fn header(ui: &mut egui::Ui, state: &mut AppState, is_light: bool) {
    let title = controls::h1(studio::text(
        state,
        "Expansiones",
        "Expansions",
        "Mga expansion",
        "विस्तार",
    ));
    let title_line = controls::widget_line(ui, title.clone(), egui::TextStyle::Body);
    let width = ui.available_width();
    let side = status_width(ui, state, is_light).max(commands_width()) + controls::GAP_WIDE;
    let one_line = title_line.size().x + 2.0 * side <= width;

    let row_height = title_line.size().y.max(controls::FIELD_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, row_height), egui::Sense::hover());
    let mut left = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    status(&mut left, state, is_light);
    let commands_rect = egui::Rect::from_min_max(
        egui::pos2(rect.right() - commands_width(), rect.top()),
        rect.max,
    );
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(commands_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    right.spacing_mut().item_spacing.x = controls::GAP_TIGHT;
    commands(&mut right, state);

    if one_line {
        let at = rect.center() - title_line.size() * 0.5;
        ui.painter().galley(at, title_line, egui::Color32::PLACEHOLDER);
    } else {
        ui.add_space(controls::GAP_TIGHT);
        ui.vertical_centered(|ui| {
            ui.add(egui::Label::new(title).wrap());
        });
    }
}

fn next_layout(compact: bool, grid: bool) -> (bool, bool) {
    match (compact, grid) {
        (_, true) => (false, false),
        (false, false) => (true, false),
        (true, false) => (true, true),
    }
}

/// Cycle the view, pause or resume, and the rest behind «…». A new expansion has a button of its
/// own, floating over the list: [`new_button`].
fn commands(ui: &mut egui::Ui, state: &mut AppState) {
    let t = state.t();
    let views = [
        (Glyph::ViewComfortable, t.view_comfortable),
        (Glyph::ViewCompact, t.view_compact),
        (Glyph::ViewGrid, t.view_grid),
    ];
    let index = |compact, grid| if grid { 2 } else { usize::from(compact) };
    let shown = index(state.settings.compact_view, state.settings.grid_view);
    let (compact, grid) = next_layout(state.settings.compact_view, state.settings.grid_view);
    let next = index(compact, grid);
    let tip = format!("{} · {} → {}", t.view_label, views[shown].1, views[next].1);
    if controls::cycle_button(ui, views[shown].0, views[next].0, &tip).clicked() {
        state.set_list_view(compact, grid);
    }
    let (glyph, tip) = if state.paused {
        (Glyph::Play, t.tray_resume)
    } else {
        (Glyph::Pause, t.tray_pause)
    };
    if controls::icon_button(ui, glyph, tip, true).clicked() {
        // The tray owns the daemon. The view can only ask. See [`AppState::paused`].
        state.pause_toggle_requested = true;
    }
    let more = controls::icon_button(
        ui,
        Glyph::More,
        studio::text(state, "Más opciones", "More options", "Iba pang opsyon", "और विकल्प"),
        true,
    );
    let picking = select_mode(ui.ctx());
    let mut toggle_picking = false;
    let mut go: Option<View> = None;
    let mut step: Option<bool> = None;
    let mut settings = false;
    menu(&more, MENU_WIDTH, |ui| {
        let lang = state.settings.lang;
        let undo_keys = keys::text(keys::UNDO, lang);
        if controls::menu_item(ui, Some(Glyph::Undo), t.undo, Some(&undo_keys), Tone::Normal, state.can_undo()).clicked() {
            step = Some(true);
        }
        let redo_keys = keys::text(keys::REDO, lang);
        if controls::menu_item(ui, Some(Glyph::Redo), t.redo, Some(&redo_keys), Tone::Normal, state.can_redo()).clicked() {
            step = Some(false);
        }
        controls::menu_separator(ui);
        let label = if picking {
            studio::text(state, "Terminar selección", "Stop selecting", "Tapusin ang pagpili", "चयन समाप्त करें")
        } else {
            studio::text(state, "Seleccionar varias", "Select several", "Pumili ng ilan", "कई चुनें")
        };
        if controls::menu_item(ui, Some(Glyph::MultiSelect), label, None, Tone::Normal, true).clicked() {
            toggle_picking = true;
        }
        controls::menu_separator(ui);
        let guide = t.tips_button_tip;
        if controls::menu_item(ui, Some(Glyph::Help), guide, None, Tone::Normal, true).clicked() {
            go = Some(View::Tips);
        }
        let news = studio::text(state, "Novedades", "What's new", "Mga bago", "नया क्या है");
        if controls::menu_item(ui, Some(Glyph::News), news, None, Tone::Normal, true).clicked() {
            state.whats_new_open = true;
        }
        if controls::menu_item(ui, Some(Glyph::Settings), t.settings_button, None, Tone::Normal, true)
            .clicked()
        {
            settings = true;
        }
    });
    match step {
        Some(true) => undo(ui.ctx(), state, false),
        Some(false) => redo(ui.ctx(), state),
        None => {}
    }
    if toggle_picking {
        set_select_mode(ui.ctx(), !picking);
        if picking {
            state.clear_selection();
        }
        set_open_row(ui.ctx(), None);
    }
    if let Some(view) = go {
        state.view = view;
    }
    if settings {
        state.open_settings();
    }
}

/// How wide a flyout is, unless its words need more.
const MENU_WIDTH: f32 = 240.0;
/// How tall the list of folders in the folder menu grows before it scrolls.
const MENU_FOLDERS_MAX_HEIGHT: f32 = 320.0;

/// A flyout under `button`, opened and closed by it, laid out the way every flyout here is.
///
/// Opened from the keyboard, the first line takes the focus, so the arrows can walk the menu at
/// once; opened with the mouse, nothing is focused and no ring appears.
fn menu(button: &egui::Response, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let by_keyboard = button.clicked() && button.has_focus();
    egui::Popup::menu(button)
        // Each command closes the flyout itself (see [`controls::menu_item`]); a click on the
        // choice of view must not, so the list can be seen changing behind it.
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(controls::GAP_TIGHT)
        .width(width)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let first = ui.next_auto_id();
            add(ui);
            if by_keyboard {
                ui.memory_mut(|m| m.request_focus(first));
            }
        });
}

/// The search box and, beside it, which folder the list is showing. Centred together as one group
/// while they fit side by side; on a narrow window, one above the other.
fn search_row(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    active: Option<&str>,
) {
    let t = state.t();
    let lang = state.settings.lang;
    let all = studio::text(state, "Todas las carpetas", "All folders", "Lahat ng folder", "सभी फ़ोल्डर");
    let folder_label: String = match active {
        None => all.to_owned(),
        Some("") => t.no_folder.to_owned(),
        Some(folder) => truncate(folder, 28),
    };
    // The room kept for the picker and the star is sized for the longest name the picker can
    // show, not the one it shows now, so the search box keeps its size and its place when the
    // folder changes; only the picker's own words change.
    let widest = [all, t.no_folder, folder_label.as_str()]
        .into_iter()
        .map(str::to_owned)
        .chain(list.folder_names.iter().map(|f| truncate(f, 28)))
        .map(|label| controls::subtle_button_width(ui, true, &label, true))
        .fold(0.0, f32::max);
    let picker_w = widest + controls::GAP_TIGHT + controls::FIELD_HEIGHT;
    let starred = studio::favorites_only(ui.ctx());
    let star_tip = if starred {
        studio::text(state, "Mostrar todas", "Show all", "Ipakita lahat", "सभी दिखाएँ")
    } else {
        studio::text(state, "Mostrar solo favoritos", "Show favorites only", "Mga paborito lang", "केवल पसंदीदा दिखाएँ")
    };
    let mut star = None;
    let width = ui.available_width();
    let side_by_side = SEARCH_MIN + controls::GAP + picker_w <= width;
    let search_w = if side_by_side {
        (width - controls::GAP - picker_w).min(SEARCH_MAX)
    } else {
        width.min(SEARCH_MAX)
    };

    let hint = studio::text(state, "Buscar", "Search", "Maghanap", "खोजें");
    let find_tip = keys::tip(t.search_label, keys::FIND, lang);
    let mut picker = None;
    let mut field_changed = false;
    let mut field_focused = false;
    let mut search = |ui: &mut egui::Ui, state: &mut AppState| {
        let field = controls::search_field(ui, search_id(), &mut state.search, hint, search_w)
            .on_hover_text(&find_tip);
        field_changed = field.changed();
        field_focused = field.has_focus();
    };
    if side_by_side {
        let group = search_w + controls::GAP + picker_w;
        ui.horizontal(|ui| {
            ui.add_space(((width - group) * 0.5).max(0.0));
            ui.spacing_mut().item_spacing.x = controls::GAP;
            search(ui, state);
            picker = Some(controls::subtle_button(
                ui,
                Some(Glyph::Folder),
                &folder_label,
                Some(Glyph::ChevronDown),
            ));
            ui.add_space(controls::GAP_TIGHT - controls::GAP);
            star = Some(controls::star_button(ui, starred, star_tip));
        });
    } else {
        ui.vertical_centered(|ui| search(ui, state));
        ui.add_space(controls::GAP_TIGHT);
        controls::quiet_row(ui, |ui| {
            picker = Some(controls::subtle_button(
                ui,
                Some(Glyph::Folder),
                &folder_label,
                Some(Glyph::ChevronDown),
            ));
            ui.add_space(controls::GAP_TIGHT - ui.spacing().item_spacing.x);
            star = Some(controls::star_button(ui, starred, star_tip));
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(search_had_focus_key(), field_focused));
    // A selection made under one search cannot be seen under the next one. Rather than carry it
    // invisibly, it goes — and the banner says so, because a selection that vanishes without a
    // word reads as a bug.
    if field_changed && !state.selected.is_empty() {
        forget_selection(ui.ctx(), state);
    }
    if star.is_some_and(|s| s.clicked()) {
        studio::set_favorites_only(ui.ctx(), state, !starred);
        start_list_fade(ui.ctx());
    }
    if let Some(picker) = picker {
        folder_menu(ui, state, list, active, &picker, all);
    }
}

/// The folders, as a flyout: every one with its count, «Sin carpeta», and at the foot the two
/// things done *to* folders.
fn folder_menu(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    active: Option<&str>,
    picker: &egui::Response,
    all: &str,
) {
    let t = state.t();
    let lang = state.settings.lang;
    let mut pick: Option<Option<String>> = None;
    let mut create = false;
    let mut options = false;
    let room = ui.ctx().content_rect().bottom() - picker.rect.bottom() - 160.0;
    let real_folder = active.filter(|f| !f.is_empty());
    let options_label = studio::text(
        state,
        "Opciones de carpeta",
        "Folder options",
        "Mga opsyon ng folder",
        "फ़ोल्डर विकल्प",
    );

    let by_keyboard = picker.clicked() && picker.has_focus();
    // The picker is drawn on every frame and its menu is open on almost none of them, so what only
    // the open menu shows is worked out inside it.
    egui::Popup::menu(picker)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(controls::GAP_TIGHT)
        .width(MENU_WIDTH)
        .show(|ui| {
            let counts: Vec<usize> = list
                .folder_names
                .iter()
                .map(|folder| {
                    list.grouped
                        .iter()
                        .find(|(name, _)| name == folder)
                        .map_or(0, |(_, indices)| indices.len())
                })
                .collect();
            // The menu line draws its own plus; the string carries one for the places that have
            // no icon.
            let new_folder = t.new_folder;
            let rename_keys = keys::text(keys::RENAME, lang);
            ui.spacing_mut().item_spacing.y = 0.0;
            // All filters share one scrolling coordinate space and one hover wash.
            egui::ScrollArea::vertical()
                .id_salt("library-folder-menu")
                .max_height(room.clamp(controls::FIELD_HEIGHT * 3.0, MENU_FOLDERS_MAX_HEIGHT))
                .show(ui, |ui| {
                    let total = list.rows.len().to_string();
                    let first = controls::menu_check_item(ui, all, Some(&total), active.is_none());
                    if first.clicked() {
                        pick = Some(None);
                    }
                    if by_keyboard {
                        first.request_focus();
                    }
                    for (folder, count) in list.folder_names.iter().zip(&counts) {
                        let count = count.to_string();
                        let chosen = active == Some(folder.as_str());
                        if controls::menu_check_item(ui, &truncate(folder, 32), Some(&count), chosen)
                            .clicked()
                        {
                            pick = Some(Some(folder.clone()));
                        }
                    }
                    if !list.ungrouped.is_empty() || active == Some("") {
                        let loose = list.ungrouped.len().to_string();
                        if controls::menu_check_item(ui, t.no_folder, Some(&loose), active == Some("")).clicked() {
                            pick = Some(Some(String::new()));
                        }
                    }
                });
            controls::menu_separator(ui);
            if controls::menu_item(ui, Some(Glyph::Add), new_folder, None, Tone::Normal, true).clicked() {
                create = true;
            }
            if controls::menu_item(
                ui,
                Some(Glyph::Rename),
                options_label,
                Some(&rename_keys),
                Tone::Normal,
                real_folder.is_some(),
            )
            .clicked()
            {
                options = true;
            }
        });

    if create {
        ui.ctx().data_mut(|d| d.insert_temp(create_folder_key(), String::new()));
    }
    if let (true, Some(folder)) = (options, real_folder) {
        state.view = View::FolderOptions(folder.to_owned());
    }
    if let Some(folder) = pick {
        pick_folder(ui.ctx(), state, folder.as_deref());
    }
}

/// Shows one folder, or all of them — and says so if that threw away a selection.
fn pick_folder(ctx: &egui::Context, state: &mut AppState, folder: Option<&str>) {
    let had_selection = !state.selected.is_empty();
    studio::set_filter(ctx, state, folder);
    start_list_fade(ctx);
    set_select_mode(ctx, false);
    set_open_row(ctx, None);
    if had_selection {
        say_selection_cleared(state);
    }
}

/// Empties the selection and says out loud that it happened.
fn forget_selection(ctx: &egui::Context, state: &mut AppState) {
    state.clear_selection();
    set_select_mode(ctx, false);
    say_selection_cleared(state);
}

fn say_selection_cleared(state: &mut AppState) {
    let message = studio::text(
        state,
        "Se quitó la selección al cambiar de carpeta o de búsqueda.",
        "The selection was cleared when the folder or search changed.",
        "Inalis ang pinili nang magbago ang folder o paghahanap.",
        "फ़ोल्डर या खोज बदलने पर चयन हटा दिया गया।",
    );
    state.set_info_banner(message);
}

// --- The keyboard -------------------------------------------------------------------------------

/// Every key the library answers to, read once at the end of the frame. The table of which keys
/// those are lives in [`keys`]; this decides only what each means here.
fn keyboard(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    visible: &[usize],
    active: Option<&str>,
    popup_was_open: bool,
) {
    let ctx = ui.ctx().clone();
    // Everything below answers a key pressed this frame, and almost no frame has one; then there
    // is nothing to look up, least of all whether the focus sits on any of the rows. Ctrl+V counts
    // although it comes as a `Paste` event: egui-winit sends no key for it.
    if !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Paste(_)))) {
        return;
    }
    if state.pending_confirm.is_some() || state.pending_transfer.is_some() || state.settings_open || state.whats_new_open {
        return;
    }
    if ctx.data(|d| d.get_temp::<Vec<String>>(move_targets_key()).is_some())
        || ctx.data(|d| d.get_temp::<String>(create_folder_key()).is_some())
        || ctx.data(|d| d.get_temp::<(String, String)>(rename_key()).is_some())
        || ctx.data(|d| d.get_temp::<Pairing>(pairing_key()).is_some())
        || crate::ui::drop_island::naming(&ctx)
    {
        return;
    }
    // A menu that is open has the keyboard: its lines take the arrows and Enter, and Esc closes it.
    if popup_was_open || egui::Popup::is_any_open(&ctx) {
        return;
    }

    if keys::pressed(&ctx, keys::NEW) {
        studio::create_expansion(&ctx, state);
        return;
    }
    if keys::pressed(&ctx, keys::FIND) || keys::pressed(&ctx, keys::FIND_ALT) {
        focus_search(&ctx, state);
        return;
    }

    let open = open_row(&ctx);
    let picking = select_mode(&ctx);

    // Esc steps back one layer at a time: out of the search, then off the current row, then out
    // of the picking.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        let in_search = ctx.data(|d| d.get_temp::<bool>(search_had_focus_key())).unwrap_or(false);
        if in_search {
            if !state.search.is_empty() {
                state.search.clear();
                ctx.memory_mut(|m| m.request_focus(search_id()));
            }
        } else if open.is_some() {
            set_open_row(&ctx, None);
        } else if picking {
            set_select_mode(&ctx, false);
            state.clear_selection();
        }
        return;
    }

    if keys::typing(&ctx) {
        return;
    }
    // Ctrl+V with no box to paste into: what was copied becomes a new expansion's text.
    let pasted = ctx.input(|i| i.events.iter().find_map(|e| match e {
        egui::Event::Paste(text) => Some(text.clone()),
        _ => None,
    }));
    if let Some(text) = pasted {
        if !text.trim().is_empty() {
            studio::create_from_paste(&ctx, state, &text);
        }
        return;
    }
    if keys::pressed(&ctx, keys::UNDO) {
        undo(&ctx, state, false);
        return;
    }
    if keys::pressed(&ctx, keys::REDO) {
        redo(&ctx, state);
        return;
    }
    // A button or a menu line that has the keyboard owns Enter and the arrows; only a row, or
    // nothing, lets the list have them.
    let focused = ctx.memory(|m| m.focused());
    let on_row = focused.is_none_or(|id| visible.iter().any(|&i| row_id(&list.rows[i].trigger) == id));
    if !on_row {
        return;
    }

    // In the grid Up and Down go a line of cards at a time, and Left and Right one card.
    let line = if state.settings.grid_view {
        ctx.data(|d| d.get_temp::<usize>(grid_columns_key())).unwrap_or(1) as isize
    } else {
        1
    };
    let step = if keys::pressed(&ctx, keys::DOWN) {
        Some(line)
    } else if keys::pressed(&ctx, keys::UP) {
        Some(-line)
    } else if state.settings.grid_view && keys::pressed(&ctx, keys::RIGHT) {
        Some(1)
    } else if state.settings.grid_view && keys::pressed(&ctx, keys::LEFT) {
        Some(-1)
    } else {
        None
    };
    if let Some(step) = step {
        if picking || visible.is_empty() {
            return;
        }
        let trigger_at = |n: usize| list.rows[visible[n]].trigger.as_str();
        let here = open.as_deref().and_then(|t| (0..visible.len()).position(|n| trigger_at(n) == t));
        let next = match here {
            Some(i) => (i as isize + step).clamp(0, visible.len() as isize - 1) as usize,
            None if step > 0 => 0,
            None => visible.len() - 1,
        };
        set_open_row(&ctx, Some(trigger_at(next)));
        ctx.data_mut(|d| d.insert_temp(scroll_to_open_key(), true));
        if focused.is_some() {
            ctx.memory_mut(|m| m.request_focus(row_id(trigger_at(next))));
        }
        return;
    }

    if keys::pressed(&ctx, keys::DELETE) {
        if picking && !state.selected.is_empty() {
            state.request_delete_selected();
        } else if let Some(index) = open.as_deref().and_then(|t| entry_index(state, t)) {
            state.request_delete(index);
        }
        return;
    }
    if keys::pressed(&ctx, keys::RENAME) {
        if let Some(folder) = active.filter(|f| !f.is_empty()) {
            state.view = View::FolderOptions(folder.to_owned());
        }
        return;
    }
    // Enter on a focused row arrives as that row's click, and the row opens the editor itself.
    if focused.is_none() && keys::pressed(&ctx, keys::OPEN)
        && let Some(trigger) = open
    {
        open_edit_for(state, &trigger);
    }
}

/// The search box takes the keyboard, with what is already in it selected, so typing replaces it.
fn focus_search(ctx: &egui::Context, state: &AppState) {
    let id = search_id();
    ctx.memory_mut(|m| m.request_focus(id));
    if let Some(mut edit) = egui::TextEdit::load_state(ctx, id) {
        let end = state.search.chars().count();
        edit.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(end),
        )));
        edit.store(ctx, id);
    }
}

// ---------------------------------------------------------------------------------------------
// The list itself
// ---------------------------------------------------------------------------------------------

/// Everything under the search: the picking bar when there is one, then the rows, down to the
/// bottom of the window.
fn library(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    visible: &[usize],
    active: Option<&str>,
    is_light: bool,
) {
    let picking = select_mode(ui.ctx());
    let fade = list_fade(ui.ctx());
    ui.scope(|ui| {
        ui.set_opacity(fade);
        show_list(ui, state, list, visible, active, picking, is_light);
    });
}

fn list_fade_key() -> egui::Id {
    egui::Id::new("list-fade-started")
}

/// How long the list takes to come in after its folder, or its favorites-only filter, changes.
const LIST_FADE: f64 = 0.12;

/// The list fades in when what it shows is swapped for something else, so a new folder arrives
/// instead of replacing the old one in a single frame.
fn start_list_fade(ctx: &egui::Context) {
    if crate::theme::animations_enabled() {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(list_fade_key(), now));
    }
}

/// The list's opacity on this frame: 1 unless a fade is under way.
fn list_fade(ctx: &egui::Context) -> f32 {
    let Some(start) = ctx.data(|d| d.get_temp::<f64>(list_fade_key())) else { return 1.0 };
    let p = ((ctx.input(|i| i.time) - start) / LIST_FADE) as f32;
    if p >= 1.0 {
        ctx.data_mut(|d| d.remove::<f64>(list_fade_key()));
        return 1.0;
    }
    ctx.request_repaint();
    let p = p.max(0.0);
    1.0 - (1.0 - p) * (1.0 - p)
}

/// Takes back the last change, from the keyboard or the ⋯ menu, the rows gliding to where it puts
/// them. The island's own «Deshacer» comes here too, with `quiet`: see [`AppState::undo`].
pub(super) fn undo(ctx: &egui::Context, state: &mut AppState, quiet: bool) {
    if state.can_undo() {
        start_shuffle(ctx);
        state.undo(quiet);
    }
}

pub(super) fn redo(ctx: &egui::Context, state: &mut AppState) {
    if state.can_redo() {
        start_shuffle(ctx);
        state.redo();
    }
}

fn show_list(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    visible: &[usize],
    active: Option<&str>,
    picking: bool,
    is_light: bool,
) {
    let t = state.t();
    let trigger_w = trigger_column(ui.available_width());
    let (joined, returning) = ride_begin(ui.ctx());
    let baseline_drop = std::cell::Cell::new(None);
    // Lowercased the way the list was filtered, in [`AppState::build_list`].
    let needle = state.search.trim().to_lowercase();
    let pass = row_pass(
        ui,
        state.settings.compact_view,
        state.settings.grid_view,
        picking,
        trigger_w,
        &baseline_drop,
        &needle,
        studio::text(state, "Con preguntas", "With questions", "May mga tanong", "सवालों के साथ"),
        &joined,
        returning,
    );
    let open = open_row(ui.ctx());
    let height = ui.available_height().max(LIST_MIN_HEIGHT);
    // The one row Tab stops on: the chosen one, or the first. The arrows do the rest, as in every
    // Windows list — Tab does not walk through a few hundred rows to reach the pane beside them.
    let tab_stop = open
        .clone()
        .or_else(|| visible.first().map(|&i| list.rows[i].trigger.clone()));

    egui::ScrollArea::vertical()
        .id_salt(("library", active))
        .max_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            drag_autoscroll(ui);
            // How far a dragged row may go sideways: the rows' own span, not the clip, which reaches
            // the window's edges to leave the cards room for their shadows.
            ui.ctx().data_mut(|d| d.insert_temp(list_span_key(), ui.max_rect().x_range()));

            if list.total_entries == 0 {
                empty_state(ui, t.empty_title, t.empty_hint, is_light);
                return;
            }
            if visible.is_empty() {
                // Three different nothings, and telling them apart matters: a brand new folder
                // that reported "nothing matches your search" when nothing had been searched for
                // was the first thing this screen got wrong out loud.
                let (title, hint) = if !state.search.trim().is_empty() {
                    (t.no_matches, "")
                } else if studio::favorites_only(ui.ctx()) {
                    (
                        studio::text(
                            state,
                            "Aquí no hay favoritos todavía.",
                            "No favorites here yet.",
                            "Wala pang paborito rito.",
                            "यहाँ अभी कोई पसंदीदा नहीं है।",
                        ),
                        studio::text(
                            state,
                            "Abre una expansión y toca su estrella.",
                            "Open an expansion and click its star.",
                            "Buksan ang isang expansion at i-click ang bituin nito.",
                            "कोई विस्तार खोलें और उसके तारे पर क्लिक करें।",
                        ),
                    )
                } else if matches!(active, Some("")) {
                    (
                        studio::text(
                            state,
                            "Todas tus expansiones están en alguna carpeta.",
                            "Every expansion is filed in a folder.",
                            "Nasa folder na ang lahat ng expansion mo.",
                            "आपके सभी विस्तार किसी फ़ोल्डर में हैं।",
                        ),
                        "",
                    )
                } else if active.is_some() {
                    (
                        studio::text(
                            state,
                            "Esta carpeta está vacía.",
                            "This folder is empty.",
                            "Walang laman ang folder na ito.",
                            "यह फ़ोल्डर खाली है।",
                        ),
                        studio::text(
                            state,
                            "En «Todas las carpetas», arrastra una expansión y suéltala en esta, o usa Mover en su clic derecho.",
                            "In “All folders”, drag an expansion and drop it on this one, or right-click it and choose Move.",
                            "Sa “Lahat ng folder”, i-drag ang isang expansion at bitawan ito rito, o i-right-click ito at piliin ang Ilipat.",
                            "“सभी फ़ोल्डर” में किसी विस्तार को खींचकर इस पर छोड़ें, या उस पर दायाँ क्लिक करके “ले जाएँ” चुनें।",
                        ),
                    )
                } else {
                    (t.no_matches, "")
                };
                empty_state(ui, title, hint, is_light);
                return;
            }

            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let content = ui.cursor().min;
            let boxed = marquee_begin(ui, state, content);
            let mut travels = Travels::begin(ui, state);
            if pass.grid {
                show_grid(ui, state, list, visible, pass, open.as_deref(), tab_stop.as_deref(), &mut travels);
                ride_end(ui, pass);
                travels.end(ui);
                marquee_end(ui, state, content, boxed);
                ui.add_space(NEW_BUTTON_ROOM);
                return;
            }
            // The hover wash goes under every row, so its place in the paint order is taken now
            // and filled in once the rows have said which of them the pointer is over.
            let origin = ui.cursor().top();
            let slot = ui.painter().add(egui::Shape::Noop);
            let pass = RowPass { glide: glide_band(ui.ctx(), origin), ..pass };
            // With nothing dragged and nothing just saved, the only row exempt from becoming a gap
            // is the one Tab stops on, so whole runs of the rest can go at once — see [`skip_run`].
            let skippable = pass
                .known_height
                .filter(|_| pass.dragged_id.is_none() && pass.flash.is_none() && boxed.is_none());
            let mut previous_lit = true; // No rule above the first row.
            let mut next = 0;
            while next < visible.len() {
                if let Some(height) = skippable {
                    let skipped = skip_run(ui, list, &visible[next..], height, tab_stop.as_deref());
                    if skipped > 0 {
                        next += skipped;
                        previous_lit = false;
                        continue;
                    }
                }
                let row = &list.rows[visible[next]];
                let is_open = open.as_deref() == Some(row.trigger.as_str());
                let focusable = tab_stop.as_deref() == Some(row.trigger.as_str());
                previous_lit = travels.row(ui, row_id(&row.trigger), |ui| {
                    show_row(ui, state, list, row, visible, pass, is_open, focusable, previous_lit)
                });
                next += 1;
            }
            glide(ui, slot, origin, is_light);
            ride_end(ui, pass);
            travels.end(ui);
            marquee_end(ui, state, content, boxed);
            // Room to scroll the last row clear of the round button, so nothing stays under it.
            ui.add_space(NEW_BUTTON_ROOM);
        });
}

/// How many cards the grid put on a line last frame, which is what Up and Down step over.
fn grid_columns_key() -> egui::Id {
    egui::Id::new("library-grid-columns")
}

/// The grid: the same expansions as the list, in the same order, as cards — as many to a line as
/// fit at [`GRID_CARD_MIN`] or wider, sharing the width between them so each line ends flush with
/// the list's edge. Widening the window fits more on a line; narrowing it, fewer, down to one.
///
/// Everything a row does, a card does — choosing, ticking, dragging, opening with a double click —
/// because a card *is* a row drawn otherwise: see [`show_row_inner`]. The one thing it does not
/// share is the gliding wash, which would pass behind the cards and be seen nowhere.
///
/// Virtualized a line at a time, the way the list is a row at a time: a line far outside the view
/// is a gap the height of one that was drawn, unless one of its cards must be drawn wherever it is
/// (chosen, Tab's stop, dragged, just saved).
fn show_grid(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    visible: &[usize],
    pass: RowPass<'_>,
    open: Option<&str>,
    tab_stop: Option<&str>,
    travels: &mut Travels,
) {
    let gap = controls::GAP;
    let width = ui.available_width();
    let columns = (((width + gap) / (GRID_CARD_MIN + gap)).floor() as usize).max(1);
    let card_w = ((width - gap * (columns - 1) as f32) / columns as f32).floor();
    ui.ctx().data_mut(|d| d.insert_temp(grid_columns_key(), columns));
    let known_height = pass.known_height.or_else(|| {
        ui.ctx().data(|d| d.get_temp::<f32>(row_height_key(pass.compact, pass.grid, pass.select_mode)))
    });

    for line in visible.chunks(columns) {
        let must_draw = line.iter().any(|&index| {
            let trigger = list.rows[index].trigger.as_str();
            let id = row_id(trigger);
            open == Some(trigger)
                || tab_stop == Some(trigger)
                || pass.dragged_id == Some(id)
                || pass.joined.contains(&id)
                || pass.flash.is_some_and(|(lit, _)| lit == id)
        });
        if !must_draw
            && let Some(height) = known_height
        {
            let top = ui.cursor().top();
            let view = ui.clip_rect();
            let band = height * 2.0;
            let far = top + height < view.top() - band || top > view.bottom() + band;
            if far && !under_marquee(ui.ctx(), top, height) {
                ui.add_space(height);
                continue;
            }
        }

        let before = ui.cursor().top();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &index in line {
                let row = &list.rows[index];
                let trigger = row.trigger.as_str();
                let is_open = open == Some(trigger);
                let focusable = tab_stop == Some(trigger);
                travels.row(ui, row_id(trigger), |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(card_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(card_w);
                            show_row_inner(ui, state, list, row, row_id(trigger), visible, pass, is_open, focusable, true);
                        },
                    );
                });
            }
        });
        ui.add_space(gap);
        let dragging = pass.dragged_id.is_some_and(|id| line.iter().any(|&i| row_id(&list.rows[i].trigger) == id));
        let height = ui.cursor().top() - before;
        // Under half a point is not a change: see the same test in [`show_row`].
        if !dragging && height > 1.0 && pass.known_height.is_none_or(|known| (known - height).abs() >= 0.5) {
            ui.ctx().data_mut(|d| {
                d.insert_temp(row_height_key(pass.compact, pass.grid, pass.select_mode), height)
            });
        }
    }
}

fn empty_state(ui: &mut egui::Ui, title: &str, hint: &str, is_light: bool) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        ui.add(egui::Label::new(controls::muted(title, is_light)).wrap());
        if !hint.is_empty() {
            ui.add_space(controls::GAP);
            ui.add(egui::Label::new(controls::small_muted(hint, is_light)).wrap());
        }
    });
    ui.add_space(48.0);
}

fn open_edit_for(state: &mut AppState, trigger: &str) {
    let Some(index) = entry_index(state, trigger) else {
        return;
    };
    if let crate::yaml::model::MatchEntry::Simple(m) = &state.match_file.entries[index] {
        let folder = state.settings.folder_of(&m.trigger).map(str::to_string);
        state.view = View::Edit(EditState {
            favorite: state.settings.is_favorite(&m.trigger),
            ..EditState::new_for_edit(index, m, folder)
        });
    }
}

fn entry_index(state: &AppState, trigger: &str) -> Option<usize> {
    state
        .match_file
        .entries
        .iter()
        .position(|e| e.trigger_str() == trigger)
}

/// The drag handle's id for a row, used both to drive the drag and to tint the hovered row.
fn row_id(trigger: &str) -> egui::Id {
    egui::Id::new("expansion_row").with(trigger)
}

/// Lets go, in one step, of the run of rows at the head of `rows` that [`show_row`] would each
/// have replaced by a gap, and says how many that was. Zero means the first of them is to be drawn.
///
/// Off screen is most of a long list on every frame, and going through `show_row` for each of
/// those rows only to be told "gap" cost more than drawing the fifteen that can be seen. The test
/// here is that same test, asked in the same order with the same arithmetic, on a running copy of
/// the cursor — `Ui::add_space` adds `height.round_ui()` — so the run stops on exactly the row the
/// one-by-one path would have drawn. The caller only asks when nothing is being dragged and nothing
/// was just saved, which leaves the row Tab stops on (the chosen one, when there is one) as the
/// only row that has to be drawn wherever it is.
///
/// The cursor then moves once, when one move lands it exactly where the row-by-row moves would
/// have; when rounding along the way says otherwise, it moves row by row, as it always did.
fn skip_run(
    ui: &mut egui::Ui,
    list: &ListCache,
    rows: &[usize],
    height: f32,
    tab_stop: Option<&str>,
) -> usize {
    use egui::emath::GuiRounding as _;
    let view = ui.clip_rect();
    let band = height * 3.0;
    let step = height.round_ui();
    let start = ui.cursor().top();
    let mut top = start;
    let mut skipped = 0;
    for &index in rows {
        if tab_stop == Some(list.rows[index].trigger.as_str())
            || !(top + height < view.top() - band || top > view.bottom() + band)
        {
            break;
        }
        top += step;
        skipped += 1;
    }
    if skipped > 0 {
        if start + (top - start).round_ui() == top {
            ui.add_space(top - start);
        } else {
            for _ in 0..skipped {
                ui.add_space(height);
            }
        }
    }
    skipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycling_views_returns_to_comfortable_from_either_saved_grid_density() {
        let comfortable = (false, false);
        let compact = next_layout(false, false);
        assert_eq!(compact, (true, false));
        let grid = next_layout(compact.0, compact.1);
        assert_eq!(grid, (true, true));
        assert_eq!(next_layout(grid.0, grid.1), comfortable);
        assert_eq!(next_layout(false, true), comfortable);
    }
}
