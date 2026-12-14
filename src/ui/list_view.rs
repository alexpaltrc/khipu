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
//! The screen reads top to bottom — the real state of espanso on the left of the title, the three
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
//! `base.yml`. The targets are a strip of folder names laid over the top of the list only while
//! something is being dragged. `DRAG_START_DISTANCE` keeps an ordinary click from becoming a drag,
//! and `drag_autoscroll` must be called from *inside* the `ScrollArea` closure.
//!
//! **Choosing several.** An explicit mode, entered from the `…` menu and never by accident — except by
//! Ctrl- or Shift-clicking a row, which is what someone who already knows Windows will try first.
//! Changing folder or search empties the selection and says so, because a selection that survives a
//! filter change is a selection nobody can see.

use crate::app::{
    accent, hairline, truncate, AppState, DragPayload, ListCache, ListRow, PendingConfirmKind, View,
};
use crate::i18n::fill;
use crate::ui::controls::{self, Tone};
use crate::ui::edit_form::EditState;
use crate::ui::glyphs::{self, Glyph};
use crate::ui::island::Source;
use crate::ui::keys;
use crate::ui::studio;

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
/// written and then `espansod` is restarted with a six-second deadline, all of it blocking this
/// thread. egui's `time` is wall-clock, so the frame after a save can arrive seconds later than the
/// one that asked for the flash — stamping the start time in `mark_saved` meant the countdown was
/// already spent before a single frame was drawn, and the row was never lit at all. This was not
/// visible in the code: it looked like two lines of the same function.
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
/// (`egui-0.36.1/src/context.rs:4189-4191`), not the cheap read it reads like.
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
    let resp = ui.interact(ui.clip_rect(), egui::Id::new("library-marquee-area"), egui::Sense::drag());
    if resp.drag_started() {
        if let Some(press) = ui.input(|i| i.pointer.press_origin()) {
            let kept = if ui.input(|i| i.modifiers.command) { state.selected.clone() } else { Default::default() };
            ctx.data_mut(|d| d.insert_temp(marquee_key(), Marquee { anchor: press - origin, kept }));
        }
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
    if state.pending_confirm.is_none() && state.pending_transfer.is_none() && !state.settings_open && !popup_was_open {
        crate::textdrop::list_ready(&ctx);
        if let Some(text) = crate::textdrop::take() {
            studio::create_from_paste(&ctx, state, &text);
        }
    }

    // A folder that has since been renamed or deleted would filter the list down to nothing and
    // give no way back. Falling back to "all" is the only honest answer.
    let mut active = studio::filter(&ctx);
    if let Some(folder) = active.clone().filter(|f| !f.is_empty()) {
        if !state.list().folder_names.contains(&folder) {
            studio::set_filter(&ctx, state, None);
            active = None;
        }
    }

    let list = state.list();
    if list.live {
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
    search_row(ui, state, &list, active.as_deref(), is_light);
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

/// What espanso is doing, as a word and a dot. The word says it for everyone; the dot's colour
/// says it at a glance, and its shape changes too — full while running, a ring while paused — so
/// no one needs to tell green from amber to read it.
///
/// «Activo» is only said once espanso has actually replied (see [`AppState::espanso_confirmed`]);
/// a daemon that never answered is not described as running because nobody paused it.
fn status_parts(state: &AppState, is_light: bool) -> (egui::Color32, &'static str, bool) {
    if crate::typing_watch::failed() || !state.espanso_confirmed {
        (
            crate::app::danger(is_light),
            studio::text(state, "Sin respuesta", "Not responding", "Hindi tumutugon", "जवाब नहीं"),
            true,
        )
    } else if state.paused {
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

/// Segoe UI's capitals stand this fraction of the font size above the baseline.
const CAP_HEIGHT: f32 = 0.7;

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
        top + controls::baseline(&galley) - crate::fonts::TEXT_LIFT - font_size * CAP_HEIGHT * 0.5;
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
            "Typing shortcuts stopped working. Quit Khipu from the system tray and open it again.",
            "Huminto ang mga shortcut sa pag-type. Isara ang Khipu mula sa system tray at buksan itong muli.",
            "टाइप करते समय शॉर्टकट काम नहीं कर रहे हैं। सिस्टम ट्रे से Khipu बंद करके दोबारा खोलें।",
        ));
    } else if !state.espanso_confirmed {
        let t = state.t();
        let why = studio::text(
            state,
            "Khipu no logró confirmar que las expansiones estén activas. «{pause}» o «{resume}» vuelve a intentarlo.",
            "Khipu could not confirm that expansions are on. “{pause}” or “{resume}” tries again.",
            "Hindi makumpirma ng Khipu na aktibo ang mga expansion. Susubok muli ang “{pause}” o “{resume}”.",
            "Khipu पुष्टि नहीं कर सका कि विस्तार सक्रिय हैं। “{pause}” या “{resume}” फिर से कोशिश करता है।",
        );
        response.on_hover_text(fill(why, &[("pause", t.tray_pause), ("resume", t.tray_resume)]));
    }
}

/// How wide the three command buttons are together.
fn commands_width() -> f32 {
    3.0 * controls::FIELD_HEIGHT + 2.0 * controls::GAP_TIGHT
}

/// The state of espanso on the left, the title in the middle, three commands on the right. On a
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

/// Cycle the view, pause or resume, and the rest behind «…». A new expansion has a button of its own, floating
/// over the list: [`new_button`].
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
    is_light: bool,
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
        folder_menu(ui, state, list, active, &picker, all, is_light);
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
    is_light: bool,
) {
    let _ = is_light;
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
            if controls::menu_item(ui, Some(Glyph::Add), &new_folder, None, Tone::Normal, true).clicked() {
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
        let message = studio::text(
            state,
            "Se quitó la selección al cambiar de carpeta o de búsqueda.",
            "The selection was cleared when the folder or search changed.",
            "Inalis ang pinili nang magbago ang folder o paghahanap.",
            "फ़ोल्डर या खोज बदलने पर चयन हटा दिया गया।",
        );
        state.set_info_banner(message);
    }
}

/// Empties the selection and says out loud that it happened.
fn forget_selection(ctx: &egui::Context, state: &mut AppState) {
    state.clear_selection();
    set_select_mode(ctx, false);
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
    if state.pending_confirm.is_some() || state.pending_transfer.is_some() || state.settings_open {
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
    if focused.is_none() && keys::pressed(&ctx, keys::OPEN) {
        if let Some(trigger) = open {
            open_edit_for(state, &trigger);
        }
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

/// Every row glides from where it was to where the change about to be made puts it. Called before it.
fn start_shuffle(ctx: &egui::Context) {
    if crate::theme::animations_enabled() {
        begin_travel(ctx, None, Vec::new());
    }
}

/// A confirmed deletion: the rows it takes shrink and fade where they stood, and the ones after
/// them slide up into the room they leave. Called before the rows are removed.
fn start_vanish(ctx: &egui::Context) {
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
struct Travels {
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
    fn begin(ui: &egui::Ui, state: &AppState) -> Self {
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
    fn row<R>(&mut self, ui: &mut egui::Ui, id: egui::Id, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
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

    fn end(self, ui: &egui::Ui) {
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
        studio::text(state, "Formulario", "Form", "Form", "फ़ॉर्म"),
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
                            "In \"All folders\", drag an expansion and drop it on this one, or right-click it and choose Move.",
                            "Sa \"Lahat ng folder\", i-drag ang isang expansion at bitawan ito rito, o i-right-click ito at piliin ang Ilipat.",
                            "«सभी फ़ोल्डर» में किसी विस्तार को खींचकर इस पर छोड़ें, या उस पर दायाँ क्लिक करके «ले जाएँ» चुनें।",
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
        if !must_draw {
            if let Some(height) = known_height {
                let top = ui.cursor().top();
                let view = ui.clip_rect();
                let band = height * 2.0;
                let far = top + height < view.top() - band || top > view.bottom() + band;
                if far && !under_marquee(ui.ctx(), top, height) {
                    ui.add_space(height);
                    continue;
                }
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

// --- The round «+» -----------------------------------------------------------------------------

/// The round button's width, which is also its height.
pub(crate) const NEW_BUTTON: f32 = 52.0;
/// From the foot of the list to the foot of the button.
pub(crate) const NEW_BUTTON_LIFT: f32 = controls::GAP_WIDE;
/// The space left after the last row: the button, the lift, and a gap above the button.
const NEW_BUTTON_ROOM: f32 = NEW_BUTTON + NEW_BUTTON_LIFT + controls::GAP_SECTION;
/// The plus drawn on it: how long each bar is, and how thick.
pub(crate) const PLUS_ARM: f32 = 18.0;
pub(crate) const PLUS_STROKE: f32 = 2.0;
/// The entrance: a moment after the screen appears, the button rises from below the window and
/// settles with one small bounce.
const RISE_DELAY: f64 = 0.15;
const RISE: f64 = 0.6;
/// How far past its place the bounce carries it, as a share of the way it travelled. Small, so
/// it reads as settling rather than as springing.
const BOUNCE: f32 = 1.25;

/// When the round button began to rise, and the last frame it was drawn in.
#[derive(Clone, Copy)]
struct Rise {
    since: f64,
    frame: u64,
}

fn rise_id() -> egui::Id {
    egui::Id::new("new-button-rise")
}

/// Makes the round button rise again the next time it is drawn. Called when the window is put
/// away: a frame drawn while it was hidden must not use up the entrance nobody saw.
pub fn rewind_new_button(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Rise>(rise_id()));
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
    const C1: f32 = 2.5;
    1.0 + (C1 + 1.0) * (x - 1.0).powi(3) + C1 * (x - 1.0).powi(2)
}

/// Ease-out with an overshoot: arrives past 1, comes back to it, and stops.
fn ease_out_back(x: f32) -> f32 {
    let c1 = BOUNCE;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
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
fn dock(ui: &mut egui::Ui, state: &mut AppState, list: &ListCache, visible: &[usize], area: egui::Rect) {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    // A frame without the list in between means the screen has just appeared: rise again.
    let since = ctx.data_mut(|d| {
        let since = d
            .get_temp::<Rise>(rise_id())
            .filter(|r| frame <= r.frame + 1)
            .map_or(now, |r| r.since);
        d.insert_temp(rise_id(), Rise { since, frame });
        since
    });
    let motion = crate::theme::animations_enabled();
    let progress = if motion { ((now - since - RISE_DELAY) / RISE).clamp(0.0, 1.0) as f32 } else { 1.0 };
    if progress < 1.0 {
        ctx.request_repaint();
    }

    let rest = egui::Rect::from_center_size(
        egui::pos2(area.center().x, area.bottom() - NEW_BUTTON_LIFT - NEW_BUTTON * 0.5),
        egui::Vec2::splat(NEW_BUTTON),
    );
    // Starts wholly below the window, shadow and all, so it comes in rather than fading up.
    let window = ctx.content_rect();
    let travel = window.bottom() + controls::GAP_SECTION - rest.top();
    let circle = rest.translate(egui::vec2(0.0, travel * (1.0 - ease_out_back(progress))));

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
                        ctx.data_mut(|d| {
                            let recent = d.get_temp_mut_or_default::<Vec<String>>(recent_folders_key());
                            recent.retain(|r| r != name);
                            recent.insert(0, name.clone());
                        });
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
    let page = crate::app::win_background_for(is_light);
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

/// Draws one row, or a gap of exactly its height when it is far enough off screen not to matter.
///
/// Returns whether the row ended up highlighted, which is what the next row needs in order to know
/// whether to draw a rule above itself: a hairline through a tinted block reads as damage.
#[allow(clippy::too_many_arguments)]
fn show_row(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    row: &ListRow,
    visible: &[usize],
    pass: RowPass<'_>,
    is_open: bool,
    focusable: bool,
    previous_lit: bool,
) -> bool {
    let id = row_id(&row.trigger);
    let dragging = pass.dragged_id == Some(id);
    let flashed = pass.flash.is_some_and(|(lit, _)| lit == id);

    // Rows far outside the visible window are replaced by a gap of exactly their own height.
    //
    // Nothing off-screen can be seen, hovered or clicked, so laying one out in full is work with no
    // observable effect — and with a few thousand expansions in a single flat list, that work was
    // the entire cost of a scroll. The height is not guessed: it is measured from rows that *were*
    // drawn, in this same density, so the gap is the exact size of the thing it stands in for and
    // the scrollbar stays truthful. Until a row has been measured, rows are drawn normally, so the
    // list can never be wrong.
    //
    // The band kept either side of the viewport means a row is already laid out by the time it
    // scrolls into view. A row being dragged is always drawn wherever it is, and so are the chosen
    // row — the arrows may have just moved the choice off screen, and it has to scroll itself back
    // — the one Tab stops on, and the one saved a moment ago, which asks to be scrolled into view.
    //
    // "Until a row has been measured" means a row of this very frame, not of an earlier one. Waiting
    // for the next frame to use a height measured in this one used to lay out every row of the
    // list on the first frame of every start: with 2,000 expansions, 75 MB taken and given back
    // before the window had even been shown.
    let known_height = pass.known_height.or_else(|| {
        ui.ctx().data(|d| d.get_temp::<f32>(row_height_key(pass.compact, pass.grid, pass.select_mode)))
    });
    if !dragging && !is_open && !flashed && !focusable && pass.paired != Some(id) && !pass.joined.contains(&id) {
        if let Some(height) = known_height {
            let top = ui.cursor().top();
            let view = ui.clip_rect();
            let band = height * 3.0;
            let far = top + height < view.top() - band || top > view.bottom() + band;
            if far && !under_marquee(ui.ctx(), top, height) {
                ui.add_space(height);
                return false;
            }
        }
    }

    let before = ui.cursor().top();
    let lit =
        show_row_inner(ui, state, list, row, id, visible, pass, is_open, focusable, previous_lit);
    if !dragging {
        let height = ui.cursor().top() - before;
        // `known_height` is this frame's snapshot, so on the one frame where the height actually
        // changes — a switch between the two densities, or entering the picking mode — every drawn
        // row writes it once instead of just the first.
        //
        // A difference under half a point is not a change. Were two rows ever a hair apart again,
        // each frame would otherwise write the other's height, and the gaps standing in for the
        // skipped rows would grow and shrink by turns: rows shaking for as long as the window is open.
        if height > 1.0 && pass.known_height.is_none_or(|known| (known - height).abs() >= 0.5) {
            ui.ctx().data_mut(|d| {
                d.insert_temp(row_height_key(pass.compact, pass.grid, pass.select_mode), height)
            });
        }
    }
    lit
}

#[allow(clippy::too_many_arguments)]
fn show_row_inner(
    ui: &mut egui::Ui,
    state: &mut AppState,
    list: &ListCache,
    row: &ListRow,
    drag_id: egui::Id,
    visible: &[usize],
    pass: RowPass<'_>,
    is_open: bool,
    focusable: bool,
    previous_lit: bool,
) -> bool {
    let t = state.t();
    let trigger = row.trigger.as_str();
    let is_selected = state.selected.contains(trigger);
    // Marked as chosen while its menu, or what the menu opened, is about it: otherwise nothing
    // says which card a right click landed on.
    // So is every card a box being drawn has picked: no tick boxes show until it is let go.
    let marked = is_open
        || in_question(ui.ctx(), state, drag_id, trigger)
        || (is_selected && marquee_rect(ui.ctx()).is_some());
    let is_light = !ui.visuals().dark_mode;
    let accent_color = accent(ui.visuals());
    let hovered_row = pass.hovered == Some(drag_id);
    let flash = pass
        .flash
        .and_then(|(lit, amount)| (lit == drag_id).then_some(amount));
    // The hover is not the row's to paint: see [`Glide`].
    let lit = is_selected || marked || flash.is_some();

    // The rule between two rows, drawn rather than implied by a box around each. It stops at
    // anything tinted, so a highlighted row reads as one continuous shape.
    let under_glide = pass.glide.is_some_and(|band| band.contains(ui.cursor().top()));
    if !previous_lit && !lit && !under_glide {
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            egui::Stroke::new(1.0, hairline(is_light)),
        );
    }

    // How many expansions a drag starting here would carry. The payload itself is only assembled
    // if a drag actually begins: building it eagerly meant copying the whole selection once for
    // every selected row, on every frame — quadratic work for something nobody had asked for yet.
    let drag_count = if is_selected { state.selected.len() } else { 1 };
    let make_payload = || -> DragPayload {
        if is_selected {
            state.selected.iter().cloned().collect()
        } else {
            vec![trigger.to_owned()]
        }
    };

    let mut bg = if marked || is_selected {
        if hovered_row {
            crate::app::selection_hover_tint(is_light)
        } else {
            crate::app::selection_tint(is_light, accent_color)
        }
    } else {
        egui::Color32::TRANSPARENT
    };
    // A row saved a moment ago is lit over whatever else it would have been, and fades from there
    // back to the list's own colour, behind the words rather than across them.
    if let Some(amount) = flash {
        bg = crate::app::wash(is_light, accent_color, if is_light { 0.11 } else { 0.20 } * amount);
    }

    // A card stands on the page in the card's own colour with the one line colour round it, as a
    // section does; the pointer over it moves it a step towards the hover wash, since in the grid
    // there is no wash to glide between cards. The chosen card is ringed in the accent instead of
    // wearing the row's bar, the way Windows 11 marks the chosen item of a grid.
    let frame = if pass.grid {
        let card = crate::app::win_card_for(is_light);
        let fill = if bg != egui::Color32::TRANSPARENT {
            bg
        } else if hovered_row && pass.dragged_id.is_none() {
            card.blend(crate::app::hover_tint(is_light).gamma_multiply(0.6))
        } else {
            card
        };
        // Under the pointer a card also rises a little off the page: the one shadow on something
        // that does not float, faint and short, and it comes and goes over a tenth of a second. A
        // contrast theme gets none, as it gets no other shadow.
        let rising = hovered_row && pass.dragged_id.is_none() && crate::app::contrast().is_none();
        let pace = if crate::theme::animations_enabled() { CARD_RISE } else { 0.0 };
        let rise = ui.ctx().animate_bool_with_time(drag_id.with("rise"), rising, pace);
        let shadow = egui::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: egui::Color32::from_black_alpha(((if is_light { 22.0 } else { 70.0 }) * rise) as u8),
        };
        // Always one point: the frame counts its stroke into its size, so the chosen card's ring is
        // painted over it afterwards rather than widening it.
        egui::Frame::default().fill(fill).stroke(egui::Stroke::new(1.0, hairline(is_light))).shadow(shadow)
    } else {
        egui::Frame::default().fill(bg)
    };

    let mut edit_clicked = false;
    let mut clicked_with: Option<(bool, bool)> = None;
    let mut menu: Option<RowMenu> = None;

    // Under the row's own fill: where it lights as something carried is held over it.
    let behind = ui.painter().add(egui::Shape::Noop);
    let framed = frame
        .corner_radius(controls::RADIUS_CONTROL)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The row dropped on gives way to the box for the folder's name as that comes in: on
            // Mica the box is a translucent wash, so the words under it must go, not be covered.
            if pass.paired == Some(drag_id) {
                ui.multiply_opacity((1.0 - 2.0 * pair_shown(ui.ctx())).max(0.0));
            }
            // The horizontal wrapper is what keeps a row as tall as its content: without it the
            // frame is handed the whole remaining height of the list and stretches to fill it.
            let outer = ui.horizontal(|ui| {
                // Chosen, while the chosen are carried by another of them: it rides along, and
                // once they are let go it rides back.
                let ride = if pass.returning {
                    pass.joined.contains(&drag_id).then_some(drag_id)
                } else {
                    pass.dragged_id.filter(|&held| pass.riding && is_selected && held != drag_id)
                };
                drag_source(ui, drag_id, drag_count, ride, focusable, make_payload, |ui| {
                    closed_row(ui, row, pass, is_selected, is_light);
                    egui::Rect::NOTHING
                })
            });

            if let Some(resp) = &outer.inner {
                // What a screen reader says for the card: the trigger, its name, what it writes and
                // what is special about it. Built only when one is listening.
                resp.widget_info(|| {
                    let mut said = vec![row.trigger.clone()];
                    said.extend(row.name.clone());
                    said.push(row.preview.clone());
                    if row.favorite {
                        said.push(studio::text(state, "favorita", "starred", "paborito", "पसंदीदा").into());
                    }
                    if row.form {
                        said.push(studio::text(state, "formulario", "form", "form", "फ़ॉर्म").into());
                    }
                    if row.off {
                        said.push(studio::text(state, "desactivada", "off", "naka-off", "बंद").into());
                    }
                    // A box to tick while picking several; otherwise a button that opens it.
                    if pass.select_mode {
                        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, is_selected, said.join(", "))
                    } else {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, said.join(", "))
                    }
                });
                if resp.hovered() {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(hovered_row_pending_key(), drag_id));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                }
                // The chosen row keeps the arrows for the list: without the lock, egui would move
                // the keyboard to whatever widget lies above or below it.
                if resp.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            drag_id,
                            egui::EventFilter {
                                vertical_arrows: true,
                                horizontal_arrows: pass.grid,
                                ..Default::default()
                            },
                        )
                    });
                }
                // `clicked()` on its own is not enough. egui stops calling a press a click once the
                // pointer has drifted more than six points, or once the button has been held past
                // 0.8 s — and neither of those makes it a drag *here*, where a drag has to clear
                // eighteen. Between the two thresholds sits a band that used to do nothing
                // whatsoever: a click with an unsteady hand, and a click held still while reading
                // the row it is aimed at. Both are clicks.
                //
                // The second arm has to be qualified, because a genuine drag ends here too: egui
                // forgets the drag on the release frame, so the row is drawn as an ordinary row
                // again and reports `drag_stopped` exactly like a wobble does. The latch is what
                // still knows the difference, and without it dropping a whole selection into a
                // folder would collapse it to the one row that happened to be grabbed.
                let by_enter = resp.clicked()
                    && resp.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if resp.double_clicked() || (by_enter && !pass.select_mode) {
                    edit_clicked = true;
                } else if resp.clicked() || (resp.drag_stopped() && !drag_is_deliberate(ui)) {
                    clicked_with = Some(ui.input(|i| (i.modifiers.command, i.modifiers.shift)));
                }
                // A right click is the quick way to everything that can be done to a card besides
                // editing it, which a plain click already does. Not while picking several: there a
                // click ticks.
                if !pass.select_mode {
                    let lang = state.settings.lang;
                    egui::Popup::context_menu(resp).width(MENU_WIDTH).show(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let star_tip = if row.favorite {
                            studio::text(state, "Quitar de favoritos", "Remove from favorites", "Alisin sa mga paborito", "पसंदीदा से हटाएँ")
                        } else {
                            studio::text(state, "Añadir a favoritos", "Add to favorites", "Idagdag sa mga paborito", "पसंदीदा में जोड़ें")
                        };
                        let [star, move_it] = controls::menu_pair(
                            ui,
                            [
                                controls::PairItem {
                                    glyph: if row.favorite { Glyph::StarFilled } else { Glyph::Star },
                                    glyph_ink: row.favorite.then(|| accent(ui.visuals())),
                                    label: studio::text(state, "Favorita", "Favorite", "Paborito", "पसंदीदा"),
                                    tip: star_tip,
                                },
                                controls::PairItem {
                                    glyph: Glyph::MoveToFolder,
                                    glyph_ink: None,
                                    label: studio::text(state, "Mover", "Move", "Ilipat", "ले जाएँ"),
                                    tip: studio::text(
                                        state,
                                        "Mover a carpeta",
                                        "Move to folder",
                                        "Ilipat sa folder",
                                        "फ़ोल्डर में ले जाएँ",
                                    ),
                                },
                            ],
                        );
                        if star {
                            menu = Some(RowMenu::Favorite);
                        }
                        if move_it {
                            menu = Some(RowMenu::Move);
                        }
                        controls::menu_separator(ui);
                        let rename = studio::text(
                            state,
                            "Cambiar activador",
                            "Change trigger",
                            "Palitan ang trigger",
                            "ट्रिगर बदलें",
                        );
                        if controls::menu_item(ui, Some(Glyph::Tag), rename, None, Tone::Normal, true).clicked() {
                            menu = Some(RowMenu::Rename);
                        }
                        let switch = if row.off {
                            studio::text(state, "Encender", "Turn on", "Buksan", "चालू करें")
                        } else {
                            studio::text(state, "Apagar", "Turn off", "Patayin", "बंद करें")
                        };
                        if controls::menu_item(ui, Some(Glyph::Power), switch, None, Tone::Normal, true).clicked() {
                            menu = Some(RowMenu::Switch);
                        }
                        controls::menu_separator(ui);
                        let delete_keys = keys::text(keys::DELETE, lang);
                        if controls::menu_item(ui, Some(Glyph::Delete), t.delete, Some(&delete_keys), Tone::Danger, true)
                            .clicked()
                        {
                            menu = Some(RowMenu::Delete);
                        }
                    });
                }
            }
        });

    if marquee_rect(ui.ctx()).is_some_and(|r| r.intersects(framed.response.rect)) {
        ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<String>>(marquee_hits_key()).push(trigger.to_owned()));
    }

    pair_onto(ui, framed.response.rect, trigger, behind, is_light);
    if pass.paired == Some(drag_id) {
        pair_name_box(ui, state, framed.response.rect, is_light);
    }

    // Under the pointer: tell the wash where to go. Not while something is being dragged — the
    // wash following a drag across the list would compete with the drop targets.
    if !pass.grid
        && pass.dragged_id.is_none()
        && marquee_rect(ui.ctx()).is_none()
        && ui.rect_contains_pointer(framed.response.rect)
    {
        let rect = framed.response.rect;
        ui.ctx().data_mut(|d| d.insert_temp(glide_target_key(), rect));
    }

    // A short bar in the accent beside the chosen row; the only other accent in the list is the
    // favourites' star. It grows in when the row is chosen, and the card's ring fades in, and both
    // go the same way out when the choice moves on. Asked every frame, chosen or not, so the first
    // frame of a choice is the start of the way in rather than the end of it.
    let pace = if crate::theme::animations_enabled() { CHOSEN_GROW } else { 0.0 };
    let chosen = ui.ctx().animate_bool_with_time_and_easing(
        drag_id.with("chosen"),
        marked,
        pace,
        egui::emath::easing::cubic_out,
    );
    if chosen > 0.0 && pass.grid {
        ui.painter().rect_stroke(
            framed.response.rect,
            controls::RADIUS_CONTROL,
            egui::Stroke::new(2.0, crate::app::accent_fill(ui.visuals()).0.gamma_multiply(chosen)),
            egui::StrokeKind::Inside,
        );
    } else if chosen > 0.0 {
        controls::accent_bar_grown(ui, framed.response.rect, chosen);
    }

    // Brought into view once, on the first frame after the save, or after the arrows moved the
    // choice. `None` for the alignment means "only as far as it takes to see it", so a row that
    // was on screen anyway does not jump.
    let scroll_flash =
        flash.is_some() && ui.ctx().data(|d| d.get_temp::<bool>(flash_scroll_key())) == Some(true);
    if scroll_flash {
        ui.scroll_to_rect(framed.response.rect, None);
        ui.ctx().data_mut(|d| d.insert_temp(flash_scroll_key(), false));
    }
    if is_open && ui.ctx().data_mut(|d| d.remove_temp::<bool>(scroll_to_open_key())).is_some() {
        ui.scroll_to_rect(framed.response.rect, None);
    }

    if let Some((ctrl, shift)) = clicked_with {
        let picking = pass.select_mode;
        if picking || ctrl || shift {
            // Ctrl- or Shift-clicking a row is how someone who already knows Windows asks for
            // several, so it turns the mode on rather than being ignored.
            set_select_mode(ui.ctx(), true);
            set_open_row(ui.ctx(), None);
            let order = visible_order(list, visible);
            // In picking mode a plain click is a tick, which is what Ctrl already means here.
            state.click_select(trigger, ctrl || picking, shift, &order);
        } else {
            edit_clicked = true;
        }
        ui.ctx().request_repaint();
    }
    // The row stays the current one while it is edited, so the list comes back to it, marked and
    // in view, when the editor closes.
    if edit_clicked {
        set_open_row(ui.ctx(), Some(trigger));
        ui.ctx().data_mut(|d| d.insert_temp(scroll_to_open_key(), true));
        open_edit_for(state, trigger);
    }
    match menu {
        Some(RowMenu::Favorite) => {
            start_travel(ui.ctx(), trigger);
            state.set_favorite(trigger, !row.favorite);
        }
        Some(RowMenu::Switch) => state.set_off(&[trigger.to_owned()], !row.off),
        Some(RowMenu::Rename) => {
            ui.ctx().data_mut(|d| d.insert_temp(rename_key(), (trigger.to_owned(), trigger.to_owned())));
        }
        Some(RowMenu::Move) => ask_to_move(ui.ctx(), vec![trigger.to_owned()]),
        Some(RowMenu::Delete) => {
            if let Some(index) = entry_index(state, trigger) {
                state.request_delete(index);
            }
        }
        None => {}
    }

    lit
}

/// The row: a tick box when picking, the trigger in its column, and what it writes, quietly.
fn closed_row(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_selected: bool, is_light: bool) {
    if pass.grid {
        grid_card(ui, row, pass, is_selected, is_light);
        return;
    }
    if !pass.compact {
        comfortable_row(ui, row, pass, is_selected, is_light);
        return;
    }
    let pad_y = controls::ROW_PAD_DENSE;

    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: controls::ROW_PAD_X as i8,
            right: controls::ROW_PAD_X as i8,
            top: pad_y as i8,
            bottom: pad_y as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls::GAP_WIDE;

                if pass.select_mode {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::Vec2::splat(controls::CHECKBOX),
                        egui::Sense::hover(),
                    );
                    controls::paint_checkbox(ui, rect, is_selected);
                }

                // A switched-off expansion is still here to read and to switch back on, so it stays a
                // row like any other; it only steps back, trigger and text alike, to the colour of
                // something that cannot be used right now.
                let strong = if row.off {
                    crate::app::disabled_text(is_light)
                } else {
                    ui.visuals().strong_text_color()
                };
                // The trigger in the accent, as in the comfortable rows and the grid; where a search
                // found something in it, the rest steps back so the find is what stays lit.
                let code_ink = if row.off { strong } else { accent(ui.visuals()) };
                let trigger_text = || egui::RichText::new(&row.trigger).monospace().color(code_ink);
                let found = !row.off && !controls::find_ignoring_case(&row.trigger, pass.needle).is_empty();
                let trigger_ink = if found { crate::app::secondary_text(is_light) } else { code_ink };
                // A hard column, not a minimum: a trigger wider than the column is cut short here
                // and shown whole in the editor. Letting it push past instead would move the start
                // of the replacement from row to row.
                let spacing = ui.spacing().item_spacing.x;
                // Laid out and truncated the way a label would be, but painted by hand, a hair
                // below centre: centred, the smaller monospace stood a point above the
                // replacement. See [`controls::baseline_drop`].
                let mono = egui::TextStyle::Monospace.resolve(ui.style());
                let mut job = egui::text::LayoutJob::default();
                controls::marked(&mut job, &row.trigger, pass.needle, &mono, trigger_ink, accent(ui.visuals()));
                let trigger = egui::WidgetText::from(job).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    (pass.trigger_w - spacing).max(1.0),
                    egui::TextStyle::Body,
                );
                let (slot, hover) = ui.allocate_exact_size(trigger.size(), egui::Sense::hover());
                let drop = pass.baseline_drop.get().unwrap_or_else(|| {
                    let drop = controls::baseline_drop(
                        ui,
                        egui::RichText::new("x"),
                        egui::RichText::new("x").monospace(),
                    );
                    pass.baseline_drop.set(Some(drop));
                    drop
                });
                let elided = trigger.elided;
                ui.painter().galley(
                    slot.left_top() + egui::vec2(0.0, drop),
                    trigger,
                    egui::Color32::PLACEHOLDER,
                );
                if elided && pass.dragged_id.is_none() && ui.rect_contains_pointer(slot) {
                    pointer_tip(ui, hover.id, slot, trigger_text());
                }
                let padding = pass.trigger_w - slot.width() - spacing;
                if padding > 0.0 {
                    ui.add_space(padding);
                }
                let quiet = if row.off {
                    crate::app::disabled_text(is_light)
                } else {
                    crate::app::secondary_text(is_light)
                };
                // A favourite wears its star at the far end, in the accent, and a form its mark
                // just inside it, as in the comfortable rows; the text stops short of both rather
                // than running underneath.
                let marks = usize::from(row.favorite) + usize::from(row.form);
                let marks_room = marks as f32 * (ROW_STAR + spacing);
                let label = ui
                    .scope(|ui| {
                        ui.set_max_width((ui.available_width() - marks_room).max(1.0));
                        let text =
                            controls::named_text(ui, row.name.as_deref(), strong, &row.preview, row.live, quiet, pass.needle);
                        controls::label_with_pills(ui, text, is_light)
                    })
                    .inner;
                let mut mark_right = ui.max_rect().right();
                let mark_at = |right: f32| {
                    egui::Rect::from_center_size(
                        egui::pos2(right - ROW_STAR * 0.5, label.rect.center().y),
                        egui::Vec2::splat(ROW_STAR),
                    )
                };
                if row.favorite {
                    let ink = if row.off {
                        crate::app::disabled_text(is_light)
                    } else {
                        accent(ui.visuals())
                    };
                    let star = mark_at(mark_right);
                    glyphs::paint(ui, star, Glyph::StarFilled, ROW_STAR, ink);
                    mark_right = star.left() - controls::GAP;
                }
                if row.form {
                    let mark = mark_at(mark_right);
                    let ink = if row.off { strong } else { crate::app::secondary_text(is_light) };
                    glyphs::paint(ui, mark, Glyph::Rename, ROW_STAR, ink);
                    if pass.dragged_id.is_none() && ui.rect_contains_pointer(mark) {
                        pointer_tip(ui, hover.id.with("form"), mark, pass.form_tip);
                    }
                }
            });
        });
}

/// The share of a comfortable row's first line a trigger may take before it is cut short; the name
/// beside it gets the rest.
const COMFORTABLE_TRIGGER_SHARE: f32 = 0.45;

/// The comfortable row: an expansion as a small card of two lines. The first says what it is — its
/// name, and the trigger at the far end in the accent, the way a trigger is always written — and
/// the second, quietly, what it writes. Without a name, the trigger takes the name's place.
///
/// Every row is exactly two lines tall, whatever it holds, because the list stands rows it has not
/// drawn in for gaps of the height of one it has: see [`show_row`].
fn comfortable_row(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_selected: bool, is_light: bool) {
    let pad_y = controls::ROW_PAD_COMFORTABLE as i8;
    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: controls::ROW_PAD_X as i8,
            right: controls::ROW_PAD_X as i8,
            top: pad_y,
            bottom: pad_y,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = controls::GAP_WIDE;
                if pass.select_mode {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::Vec2::splat(controls::CHECKBOX),
                        egui::Sense::hover(),
                    );
                    controls::paint_checkbox(ui, rect, is_selected);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = controls::GAP_TIGHT;
                    comfortable_first_line(ui, row, pass, is_light);
                    let quiet = if row.off {
                        crate::app::disabled_text(is_light)
                    } else {
                        crate::app::secondary_text(is_light)
                    };
                    let text = controls::named_text(ui, None, quiet, &row.preview, row.live, quiet, pass.needle);
                    controls::label_with_pills(ui, text, is_light);
                });
            });
        });
}

/// How long the chosen row's bar takes to grow in, and a card's ring to show.
const CHOSEN_GROW: f32 = 0.167;

/// How long a card takes to rise under the pointer, and to settle back.
const CARD_RISE: f32 = 0.1;

/// How narrow a card in the grid may get before a line holds one card fewer.
const GRID_CARD_MIN: f32 = 220.0;
/// How many lines of what an expansion writes a card shows before it cuts it short.
const GRID_PREVIEW_LINES: usize = 3;

/// A card in the grid: the comfortable row's first line — name, star and trigger — and under it up
/// to three lines of what it writes, wrapped instead of cut at the first.
///
/// The room for those three lines is kept whether the text fills them or not, so every card in the
/// grid is the same height and every line of cards is too: the grid stands lines it has not drawn
/// in for gaps the height of one it has, as the list does with rows — see [`show_grid`].
fn grid_card(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_selected: bool, is_light: bool) {
    let pad_y = controls::ROW_PAD_COMFORTABLE as i8;
    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: controls::ROW_PAD_X as i8,
            right: controls::ROW_PAD_X as i8,
            top: pad_y,
            bottom: pad_y,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = controls::GAP_WIDE;
                if pass.select_mode {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::Vec2::splat(controls::CHECKBOX),
                        egui::Sense::hover(),
                    );
                    controls::paint_checkbox(ui, rect, is_selected);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = controls::GAP;
                    comfortable_first_line(ui, row, pass, is_light);
                    let quiet = if row.off {
                        crate::app::disabled_text(is_light)
                    } else {
                        crate::app::secondary_text(is_light)
                    };
                    let width = ui.available_width().max(1.0);
                    let mut job = controls::named_text(ui, None, quiet, &row.preview, row.live, quiet, pass.needle);
                    job.wrap = egui::text::TextWrapping {
                        max_width: width,
                        // A date is one pill, and a pill broken over two lines reads as two.
                        max_rows: if row.live { 1 } else { GRID_PREVIEW_LINES },
                        break_anywhere: false,
                        overflow_character: Some('…'),
                    };
                    let body = egui::TextStyle::Body.resolve(ui.style());
                    let line = ui.fonts_mut(|f| f.row_height(&body));
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(width, line * GRID_PREVIEW_LINES as f32),
                        egui::Sense::hover(),
                    );
                    controls::paint_pills(ui, &galley, rect.min, is_light);
                    ui.painter().galley(rect.min, galley, egui::Color32::PLACEHOLDER);
                });
            });
        });
}

/// The name on the left, the trigger on the right, and a favourite's star just before the trigger;
/// a form's mark, quieter, before that.
/// Painted by hand rather than laid out as labels, for the same reason as the compact row's trigger:
/// the smaller monospace has to sit a hair low to share a baseline with the words.
fn comfortable_first_line(ui: &mut egui::Ui, row: &ListRow, pass: RowPass<'_>, is_light: bool) {
    let width = ui.available_width();
    let off = crate::app::disabled_text(is_light);
    let strong = if row.off { off } else { ui.visuals().strong_text_color() };
    let code_ink = if row.off { off } else { accent(ui.visuals()) };
    let marks = row.favorite as u8 + row.form as u8;
    let star_room = marks as f32 * (ROW_STAR + controls::GAP);
    let gap = controls::GAP_WIDE;
    let trigger_text = || egui::RichText::new(&row.trigger).monospace().color(code_ink);
    let hit = accent(ui.visuals());
    let body = egui::TextStyle::Body.resolve(ui.style());
    // A trigger is already in the accent, so where a search found something in it, the rest of it
    // steps back instead and the find is what stays lit.
    let trigger_job = || {
        let found = !row.off && !controls::find_ignoring_case(&row.trigger, pass.needle).is_empty();
        let ink = if found { crate::app::secondary_text(is_light) } else { code_ink };
        let mut job = egui::text::LayoutJob::default();
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        controls::marked(&mut job, &row.trigger, pass.needle, &mono, ink, hit);
        job
    };
    let galley = |ui: &egui::Ui, job: egui::text::LayoutJob, room: f32| {
        egui::WidgetText::from(job).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            room.max(1.0),
            egui::TextStyle::Body,
        )
    };
    // With a name, the trigger goes to the right; without one, it is what names the row.
    let (left, right) = match row.name.as_deref() {
        Some(name) => {
            let trigger = galley(ui, trigger_job(), width * COMFORTABLE_TRIGGER_SHARE - star_room);
            let room = width - trigger.size().x - star_room - gap;
            let semibold = egui::FontId::new(body.size, crate::fonts::semibold_family());
            let mut job = egui::text::LayoutJob::default();
            controls::marked(&mut job, name, pass.needle, &semibold, strong, hit);
            (galley(ui, job, room), Some(trigger))
        }
        None => (galley(ui, trigger_job(), width - star_room - gap), None),
    };
    let drop = pass.baseline_drop.get().unwrap_or_else(|| {
        let drop = controls::baseline_drop(ui, egui::RichText::new("x"), egui::RichText::new("x").monospace());
        pass.baseline_drop.set(Some(drop));
        drop
    });
    // The same height on every row, name or not, from the fonts alone and never from what a row
    // holds: a row with a name came out a sixteenth of a point taller at 150 %, and the list, which
    // measures rows to stand in for the ones it skips, then flipped between the two heights on every
    // frame, shaking the rows and never resting. See [`show_row`].
    let name_font = egui::FontId::new(
        egui::TextStyle::Body.resolve(ui.style()).size,
        crate::fonts::semibold_family(),
    );
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let ppp = ui.ctx().pixels_per_point();
    let height =
        (ui.fonts_mut(|f| f.row_height(&name_font).max(f.row_height(&mono))) * ppp).ceil() / ppp;
    let (rect, hover) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

    let left_is_trigger = right.is_none();
    let left_top = rect.center().y - left.size().y * 0.5 + if left_is_trigger { drop } else { 0.0 };
    let left_rect = egui::Rect::from_min_size(egui::pos2(rect.left(), left_top), left.size());
    let mut cut_trigger = left_is_trigger && left.elided;
    let mut trigger_rect = if left_is_trigger { left_rect } else { egui::Rect::NOTHING };
    ui.painter().galley(left_rect.min, left, egui::Color32::PLACEHOLDER);

    let mut star_right = rect.right();
    let mut form_mark = egui::Rect::NOTHING;
    if let Some(trigger) = right {
        let at = egui::pos2(
            rect.right() - trigger.size().x,
            rect.center().y - trigger.size().y * 0.5 + drop,
        );
        trigger_rect = egui::Rect::from_min_size(at, trigger.size());
        cut_trigger = trigger.elided;
        star_right = at.x - controls::GAP;
        ui.painter().galley(at, trigger, egui::Color32::PLACEHOLDER);
    }
    if row.favorite {
        let star = egui::Rect::from_center_size(
            egui::pos2(star_right - ROW_STAR * 0.5, rect.center().y),
            egui::Vec2::splat(ROW_STAR),
        );
        let ink = if row.off { off } else { accent(ui.visuals()) };
        glyphs::paint(ui, star, Glyph::StarFilled, ROW_STAR, ink);
        star_right = star.left() - controls::GAP;
    }
    if row.form {
        // In the secondary ink and never the accent: it tells a form from a text without asking to
        // be looked at. The same glyph the editor's «add a blank» wears.
        let mark = egui::Rect::from_center_size(
            egui::pos2(star_right - ROW_STAR * 0.5, rect.center().y),
            egui::Vec2::splat(ROW_STAR),
        );
        let ink = if row.off { off } else { crate::app::secondary_text(is_light) };
        glyphs::paint(ui, mark, Glyph::Rename, ROW_STAR, ink);
        form_mark = mark;
    }
    // Asked of the pointer, not of `hover`: the row's own click area is laid over this line after
    // it is drawn, so `hover` never hears the pointer while it is on a card.
    if pass.dragged_id.is_some() {
        return;
    }
    if cut_trigger && ui.rect_contains_pointer(trigger_rect) {
        pointer_tip(ui, hover.id.with("trigger"), trigger_rect, trigger_text());
    } else if ui.rect_contains_pointer(form_mark) {
        pointer_tip(ui, hover.id.with("form"), form_mark, pass.form_tip);
    }
}

/// A tooltip over `rect` for a row line that a later click area covers, so its own response never
/// hears the pointer: asked of the pointer instead, after the pause every other tooltip waits for.
fn pointer_tip(ui: &egui::Ui, id: egui::Id, rect: egui::Rect, text: impl Into<egui::WidgetText>) {
    let delay = ui.style().interaction.tooltip_delay;
    let still = ui.input(|i| i.pointer.time_since_last_movement());
    if still >= delay {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id, rect).show(|ui| ui.label(text));
    } else {
        ui.ctx().request_repaint_after_secs(delay - still);
    }
}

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
fn list_span_key() -> egui::Id {
    egui::Id::new("list_span")
}

/// Where the drop island is this frame, while a drag shows it.
fn drop_island_key() -> egui::Id {
    egui::Id::new("drop_island")
}

/// The folders dropped on lately, the latest first: when they do not all fit in the drop island,
/// these are the ones it keeps.
fn recent_folders_key() -> egui::Id {
    egui::Id::new("recent_folders")
}

/// Expansions dropped on another one, to go into a new folder together: the row dropped on asks
/// for the folder's name in its own place. Enter makes it and files them all there, as one step to
/// undo; Esc or a click elsewhere leaves everything where it was.
#[derive(Clone)]
struct Pairing {
    carried: std::sync::Arc<DragPayload>,
    onto: String,
    name: String,
    since: f64,
}

fn pairing_key() -> egui::Id {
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
fn pair_onto(ui: &egui::Ui, rect: egui::Rect, trigger: &str, behind: egui::layers::ShapeIdx, is_light: bool) {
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
    if over && ui.input(|i| i.pointer.any_released()) {
        if let Some(carried) = egui::DragAndDrop::take_payload::<DragPayload>(ctx) {
            let now = ctx.input(|i| i.time);
            ctx.data_mut(|d| {
                d.insert_temp(pairing_key(), Pairing { carried, onto: trigger.to_owned(), name: String::new(), since: now })
            });
        }
    }
}

/// How far the box for the shared folder's name has come in, 0 to 1: 0 with no [`Pairing`].
fn pair_shown(ctx: &egui::Context) -> f32 {
    let Some(since) = ctx.data(|d| d.get_temp::<Pairing>(pairing_key())).map(|p| p.since) else {
        return 0.0;
    };
    let pace = if crate::theme::animations_enabled() { 0.2 } else { 0.0 };
    if pace > 0.0 { ((ctx.input(|i| i.time) - since) / pace).clamp(0.0, 1.0) as f32 } else { 1.0 }
}

/// The row dropped on, as the box for the shared folder's name: a folder, the keyboard, and how
/// many will go in it.
fn pair_name_box(ui: &mut egui::Ui, state: &mut AppState, rect: egui::Rect, is_light: bool) {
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
    let count = crate::i18n::fill(
        studio::text(state, "{n} expansiones", "{n} expansions", "{n} expansion", "{n} विस्तार"),
        &[("n", &n.to_string())],
    );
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
            ctx.data_mut(|d| {
                let recent = d.get_temp_mut_or_default::<Vec<String>>(recent_folders_key());
                recent.retain(|r| *r != folder);
                recent.insert(0, folder.clone());
            });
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
fn drop_targets(ctx: &egui::Context, state: &AppState, list: &ListCache) -> Vec<crate::ui::drop_island::Target> {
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
/// When the count on the held card's corner comes, and how long it takes to settle there.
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
fn ride_begin(ctx: &egui::Context) -> (std::sync::Arc<std::collections::HashSet<egui::Id>>, bool) {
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
fn ride_end(ui: &egui::Ui, pass: RowPass<'_>) {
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
            let shift = (held.max + RIDE_STEP * k - home.max) * ease_out_back(p);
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
    let grow = ease_out_back(p);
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

/// The height of the count on the held card, which is also its width up to two digits.
const RIDE_COUNT: f32 = 22.0;

fn drag_is_deliberate(ui: &egui::Ui) -> bool {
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

/// Draws a row and makes its body both clickable (to select or unfold) and draggable (to re-file).
///
/// `add_contents` returns the screen rect of anything inside the row that takes its own clicks;
/// that region is excluded from the row's interactive area. egui resolves overlapping widgets by
/// taking the topmost, and this interaction is registered *after* the contents, so without the
/// exclusion the row would swallow their clicks entirely. The closed row has nothing of the sort
/// and returns `Rect::NOTHING`.
///
/// While a drag is in progress the row is redrawn on a floating layer that follows the pointer.
/// When several expansions are moving together, the others chosen ride along under it, their own
/// places left empty, and a count on its corner says how many go: see [`Ride`].
fn drag_source(
    ui: &mut egui::Ui,
    id: egui::Id,
    count: usize,
    ride: Option<egui::Id>,
    focusable: bool,
    payload: impl Fn() -> DragPayload,
    add_contents: impl FnOnce(&mut egui::Ui) -> egui::Rect,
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
        let inner = ui.scope(add_contents);
        let row_rect = inner.response.rect;
        let buttons_rect = inner.inner;

        let right_edge = if buttons_rect.is_positive() {
            buttons_rect.left() - 4.0
        } else {
            row_rect.right()
        };
        if right_edge <= row_rect.left() {
            return None;
        }
        let interact_rect =
            egui::Rect::from_min_max(row_rect.min, egui::pos2(right_edge, row_rect.max.y));
        // Only the one row Tab stops on is focusable; the arrows walk the rest (see `show_list`).
        let sense = if focusable {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::CLICK | egui::Sense::DRAG
        };
        let response = ui.interact(interact_rect, id, sense);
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

// ---------------------------------------------------------------------------------------------
// Modals
// ---------------------------------------------------------------------------------------------

/// "Where should these go?" — asked for one expansion from its open row, or for a whole selection
/// from the bulk bar. The same question either way, so the same dialog.
///
/// It opens with the keyboard in a field: typing narrows the folders, and a name no folder has
/// becomes «Crear «…»» at the foot, so a new folder is made and filled in the same gesture. Enter
/// takes the lit line, the arrows move it, one click takes any. Nothing else to press: Esc or a
/// click outside leaves.
pub fn show_move_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some(targets) = ctx.data(|d| d.get_temp::<Vec<String>>(move_targets_key())) else {
        return;
    };
    if targets.is_empty() {
        ctx.data_mut(|d| d.remove::<Vec<String>>(move_targets_key()));
        return;
    }

    /// What one line of the list does when taken.
    #[derive(Clone)]
    enum Pick {
        Folder(String),
        Loose,
        Create(String),
    }

    let t = state.t();
    let field_id = egui::Id::new("library-move-field");
    let query_key = egui::Id::new("library-move-query");
    let lit_key = egui::Id::new("library-move-lit");
    let mut query = ctx.data(|d| d.get_temp::<String>(query_key)).unwrap_or_default();
    let mut lit = ctx.data(|d| d.get_temp::<usize>(lit_key)).unwrap_or(0);

    let list = state.list();

    // Where they all are already, when they agree: that line is shown but cannot be taken.
    let here = {
        let mut places = targets.iter().map(|tr| state.settings.folder_of(tr));
        let first = places.next().flatten();
        places.all(|p| p == first).then_some(first)
    };
    let foldered = targets.iter().any(|tr| state.settings.folder_of(tr).is_some());

    // The folders used lately first, as the drop island offers them, then the rest A→Z.
    let recent = ctx.data(|d| d.get_temp::<Vec<String>>(recent_folders_key())).unwrap_or_default();
    let all = state.settings.all_folder_names();
    let mut ordered: Vec<&String> = recent.iter().filter(|r| all.contains(r)).collect();
    ordered.extend(all.iter().filter(|f| !recent.contains(f)));

    let wanted = query.trim().to_lowercase();
    let mut lines: Vec<(Pick, String, Option<String>, bool)> = ordered
        .into_iter()
        .filter(|f| wanted.is_empty() || f.to_lowercase().contains(&wanted))
        .map(|f| {
            let current = here == Some(Some(f.as_str()));
            let count = list.grouped.iter().find(|(name, _)| name == f).map_or(0, |(_, i)| i.len());
            let tail = if current {
                studio::text(state, "Aquí está", "It's here", "Nandito na", "यहीं है").to_owned()
            } else {
                count.to_string()
            };
            (Pick::Folder(f.clone()), truncate(f, 32), Some(tail), !current)
        })
        .collect();
    if foldered && (wanted.is_empty() || t.no_folder.to_lowercase().contains(&wanted)) {
        lines.push((Pick::Loose, t.no_folder.to_owned(), None, here != Some(None)));
    }
    let exact = all.iter().any(|f| f.trim().to_lowercase() == wanted);
    if !wanted.is_empty() && !exact {
        let name = query.trim().to_owned();
        let label = crate::i18n::fill(
            studio::text(state, "Crear «{name}»", "Create “{name}”", "Gumawa ng “{name}”", "“{name}” बनाएँ"),
            &[("name", &truncate(&name, 32))],
        );
        lines.push((Pick::Create(name), label, None, true));
    }
    let takeable: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].3).collect();
    // The list keeps the height it opened with while the name is typed: the dialog stays where it
    // is instead of shrinking under the field and jumping to the middle again with every letter.
    let rows_at_open = all.len() + usize::from(foldered);

    let mut chosen: Option<Pick> = None;
    let mut close = false;
    let modal = controls::dialog(ctx, "library-move").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 400.0));
        ui.label(controls::h3(studio::text(
            state,
            "Mover a una carpeta",
            "Move to a folder",
            "Ilipat sa isang folder",
            "किसी फ़ोल्डर में ले जाएँ",
        )));
        // Which expansion, or how many: the menu it came from is gone by now.
        ui.add_space(controls::GAP);
        let n = targets.len();
        if n == 1 {
            ui.label(controls::code(truncate(&targets[0], 48), ui.visuals()));
        } else {
            ui.label(controls::muted(
                crate::i18n::fill(
                    studio::text(state, "{n} expansiones", "{n} expansions", "{n} expansion", "{n} विस्तार"),
                    &[("n", &n.to_string())],
                ),
                is_light,
            ));
        }
        ui.add_space(controls::GAP_STACK);

        let before = query.clone();
        let hint = studio::text(
            state,
            "Busca o crea una carpeta",
            "Find or make a folder",
            "Maghanap o gumawa ng folder",
            "फ़ोल्डर खोजें या बनाएँ",
        );
        let field = controls::search_field(ui, field_id, &mut query, hint, ui.available_width());
        if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        if query != before {
            lit = 0;
        }
        let (down, up, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if !takeable.is_empty() {
            lit = lit.min(takeable.len() - 1);
            if down {
                lit = (lit + 1) % takeable.len();
            }
            if up {
                lit = (lit + takeable.len() - 1) % takeable.len();
            }
            if enter && (field.has_focus() || field.lost_focus()) {
                chosen = Some(lines[takeable[lit]].0.clone());
            }
        }

        ui.add_space(controls::GAP);
        let tall = (rows_at_open.max(1) as f32 * controls::MENU_ROW).min(260.0);
        egui::ScrollArea::vertical()
            .id_salt("library-move-list")
            .max_height(tall)
            .min_scrolled_height(tall)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (pick, label, tail, takes)) in lines.iter().enumerate() {
                    let glyph = match pick {
                        Pick::Folder(_) => Some(Glyph::Folder),
                        Pick::Loose => None,
                        Pick::Create(_) => Some(Glyph::Add),
                    };
                    let picked = takeable.get(lit) == Some(&i);
                    let line = controls::pick_line(ui, glyph, label, tail.as_deref(), *takes, picked);
                    if picked && (down || up) {
                        line.scroll_to_me(None);
                    }
                    if *takes && line.hovered() {
                        // The pointer and the arrows move one highlight: where the pointer last was
                        // is where Enter goes.
                        if let Some(at) = takeable.iter().position(|&k| k == i) {
                            lit = at;
                        }
                    }
                    if line.clicked() {
                        chosen = Some(pick.clone());
                    }
                }
            });
    });

    if modal.should_close() {
        close = true;
    }
    if let Some(pick) = chosen {
        // Filing them under a new name is what makes the folder, so one Deshacer takes back both
        // the move and the folder.
        let folder = match pick {
            Pick::Folder(name) | Pick::Create(name) => Some(name),
            Pick::Loose => None,
        };
        state.assign_folder_to_triggers(&targets, folder);
        close = true;
    }
    if close {
        ctx.data_mut(|d| {
            d.remove::<Vec<String>>(move_targets_key());
            d.remove::<String>(query_key);
            d.remove::<usize>(lit_key);
        });
    } else {
        ctx.data_mut(|d| {
            d.insert_temp(query_key, query);
            d.insert_temp(lit_key, lit);
        });
    }
}

/// Making a folder that holds nothing yet. It exists the moment it is named — see
/// [`crate::settings::Settings::create_folder`] — so the chip appears straight away and the user can
/// drop things into it.
pub fn show_create_folder_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some(mut name) = ctx.data(|d| d.get_temp::<String>(create_folder_key())) else {
        return;
    };
    let t = state.t();
    let mut close = false;
    let mut create = false;

    // The button says what it does: nothing is being saved, a folder is being made.
    let create_label = studio::text(state, "Crear", "Create", "Gumawa", "बनाएँ");
    let modal = controls::dialog(ctx, "library-create-folder").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 380.0));
        ui.label(controls::h3(studio::text(
            state,
            "Nueva carpeta",
            "New folder",
            "Bagong folder",
            "नया फ़ोल्डर",
        )));
        ui.add_space(controls::GAP);
        ui.label(controls::muted(
            studio::text(
                state,
                "Las carpetas solo ordenan tu lista. No cambian los activadores ni el texto.",
                "Folders only tidy your list. They change neither the triggers nor the text.",
                "Inaayos lang ng folder ang listahan mo. Walang binabago sa trigger o teksto.",
                "फ़ोल्डर केवल सूची व्यवस्थित करते हैं। ट्रिगर या टेक्स्ट नहीं बदलते।",
            ),
            is_light,
        ));
        ui.add_space(controls::GAP_STACK);

        let field = ui.add(
            controls::text_field(&mut name)
                .id(egui::Id::new("library-create-folder-field"))
                .desired_width(ui.available_width())
                .hint_text(t.new_folder),
        );
        if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        ui.add_space(controls::GAP_STACK);
        controls::dialog_buttons(ui, |ui| {
            if controls::button(ui, t.cancel, Tone::Normal, true).clicked() {
                close = true;
            }
            let ready = !name.trim().is_empty();
            if controls::button(ui, create_label, Tone::Primary, ready).clicked() || (enter && ready) {
                create = true;
            }
        });
    });

    if modal.should_close() {
        close = true;
    }
    if create {
        let trimmed = name.trim().to_owned();
        if state.create_folder(&trimmed) {
            studio::set_filter(ctx, state, Some(&trimmed));
            close = true;
        }
    }
    if close {
        ctx.data_mut(|d| d.remove::<String>(create_folder_key()));
    } else {
        ctx.data_mut(|d| d.insert_temp(create_folder_key(), name));
    }
}

/// A new trigger for one expansion, from its right-click menu: the trigger as it is, its word
/// chosen so typing replaces it and the prefix stays.
pub fn show_rename_modal(ctx: &egui::Context, state: &mut AppState) {
    let Some((old, mut draft)) = ctx.data(|d| d.get_temp::<(String, String)>(rename_key())) else {
        return;
    };
    let t = state.t();
    let mut close = false;
    let mut rename = false;

    let new = draft.trim();
    let taken = new != old && state.match_file.entries.iter().any(|e| e.trigger_str() == new);
    let ready = !new.is_empty() && new != old && !taken;
    let change_label = studio::text(state, "Cambiar", "Change", "Palitan", "बदलें");
    let modal = controls::dialog(ctx, "library-rename").show(ctx, |ui| {
        let is_light = !ui.visuals().dark_mode;
        ui.set_width(controls::dialog_width(ctx, 380.0));
        ui.label(controls::h3(studio::text(
            state,
            "Cambiar activador",
            "Change trigger",
            "Palitan ang trigger",
            "ट्रिगर बदलें",
        )));
        ui.add_space(controls::GAP_STACK);

        let id = egui::Id::new("library-rename-field");
        let first = !ctx.memory(|m| m.has_focus(id)) && egui::TextEdit::load_state(ctx, id).is_none();
        let field = ui.add(
            controls::text_field(&mut draft)
                .id(id)
                .font(egui::TextStyle::Monospace)
                .desired_width(ui.available_width()),
        );
        if first {
            field.request_focus();
            if let Some(mut edit) = egui::TextEdit::load_state(ctx, id) {
                let (prefix, _) = crate::ui::edit_form::split_trigger(&old);
                let start = prefix.chars().count();
                let end = old.chars().count();
                edit.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(start),
                    egui::text::CCursor::new(end),
                )));
                edit.store(ctx, id);
            }
        } else if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if taken {
            ui.add_space(controls::GAP_TIGHT);
            ui.add(egui::Label::new(controls::small_muted(
                &fill(t.trigger_duplicate, &[("name", draft.trim())]),
                is_light,
            )).wrap());
        }

        ui.add_space(controls::GAP_STACK);
        controls::dialog_buttons(ui, |ui| {
            if controls::button(ui, t.cancel, Tone::Normal, true).clicked() {
                close = true;
            }
            if controls::button(ui, change_label, Tone::Primary, ready).clicked() || (enter && ready) {
                rename = true;
            }
        });
    });

    if modal.should_close() {
        close = true;
    }
    if rename {
        let new = draft.trim().to_owned();
        if state.rename_expansion(&old, &new) {
            if open_row(ctx).as_deref() == Some(old.as_str()) {
                set_open_row(ctx, Some(&new));
            }
            close = true;
        }
    }
    if close {
        ctx.data_mut(|d| d.remove::<(String, String)>(rename_key()));
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(egui::Id::new("library-rename-field")));
    } else {
        ctx.data_mut(|d| d.insert_temp(rename_key(), (old, draft)));
    }
}

// ---------------------------------------------------------------------------------------------
// The confirmation
// ---------------------------------------------------------------------------------------------

/// Fixed width of the confirmation modal, in points. Fixed rather than fitted, so that the same
/// question is always the same shape whether it is about one expansion or forty.
const MODAL_WIDTH: f32 = 460.0;

/// Horizontal padding inside the block that holds the renames.
const ITEM_BLOCK_PAD: i8 = 10;
/// How many renames the modal shows before it offers "ver más".
const ITEMS_SHOWN: usize = 5;
/// The tallest the list of renames may get. Past this it scrolls in place, so a prefix applied
/// to forty triggers still asks its question in a dialog rather than in a window
/// taller than the screen. Eight rows: it has to be comfortably more than [`ITEMS_SHOWN`], or
/// pressing "ver más" removes the button and shows nothing new, which is what 190.0 did when it
/// turned out to be exactly five rows tall.
const ITEM_LIST_MAX_HEIGHT: f32 = 300.0;

/// One rename in the prefix question: the trigger as it is now, quiet, and the one it becomes in
/// the accent, because that is the one the user will be typing from now on.
fn rename_line(
    ui: &mut egui::Ui,
    old: &str,
    new: &str,
    old_width: f32,
    accent: egui::Color32,
    quiet: egui::Color32,
) {
    ui.horizontal(|ui| {
        ui.scope(|ui| {
            ui.set_min_width(old_width);
            ui.label(egui::RichText::new(old).monospace().color(quiet));
        });
        ui.label(egui::RichText::new("→").color(quiet));
        ui.add(egui::Label::new(egui::RichText::new(new).monospace().color(accent)).truncate());
    });
}

/// Width of the old names' column: the widest of them, capped so that one absurdly long trigger
/// cannot push every new name past the right edge of the modal.
fn trigger_column_width(ui: &egui::Ui, items: &[(String, String)]) -> f32 {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    items
        .iter()
        .map(|(trigger, _)| {
            ui.painter()
                .layout_no_wrap(trigger.clone(), font.clone(), egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max)
        .min(150.0)
        + 10.0
}

/// A deletion, on the frame after it was asked for (see [`crate::app::PendingConfirm`]); and the
/// question a new prefix in Ajustes asks before renaming every trigger to it, in the app's own
/// modal.
///
/// The question has to survive a list of any length without ever growing into a giant window, so
/// the width is fixed, the list shows five with a "ver más" toggle for the rest, and past a
/// certain height it scrolls in place.
pub fn show_pending_confirm(ctx: &egui::Context, state: &mut AppState) {
    if let Some(pending) = state.pending_confirm.as_mut().filter(|p| !matches!(p.kind, PendingConfirmKind::RenamePrefix)) {
        // The list draws the rows once more this frame, keeping what they look like; the next
        // one sees them off.
        if !pending.seen {
            pending.seen = true;
            ctx.request_repaint();
            return;
        }
        start_vanish(ctx);
        state.confirm_pending();
        return;
    }
    let Some(pending) = &state.pending_confirm else {
        return;
    };

    let t = state.settings.t();
    let count = pending.items.len();
    let title = t.prefix_confirm_title;
    // The title names the action but not its size; the list below may be folded at five.
    let intro = crate::i18n::fill_count(t.prefix_confirm_body, count, &[]);
    let expanded = pending.expanded;

    let mut confirm = false;
    let mut keep = false;
    let mut cancel = false;
    let mut expand = false;

    let modal = controls::dialog(ctx, "pending_confirm").show(ctx, |ui| {
        ui.set_width(controls::dialog_width(ctx, MODAL_WIDTH));
        let is_light = !ui.visuals().dark_mode;
        let accent_color = accent(ui.visuals());
        let quiet = crate::app::secondary_text(is_light);
        let trigger_width = trigger_column_width(ui, &pending.items);
        // Taken before anything is drawn, so the block below spans the modal instead of hugging
        // its own longest line.
        let inner_width = ui.available_width().min(MODAL_WIDTH) - 2.0 * ITEM_BLOCK_PAD as f32;

        ui.add(egui::Label::new(controls::h3(title)).wrap());
        ui.add_space(controls::GAP_ROW);
        ui.add(egui::Label::new(intro).wrap());
        ui.add_space(controls::GAP_ROW);

        // The affected expansions in one contained block, so they read as a list of things rather
        // than as more of the sentence above them.
        egui::Frame::default()
            .fill(crate::app::win_control_for(is_light))
            .stroke(egui::Stroke::new(1.0, hairline(is_light)))
            .corner_radius(controls::RADIUS_CONTROL)
            .inner_margin(egui::Margin::symmetric(ITEM_BLOCK_PAD, 8))
            .show(ui, |ui| {
                ui.set_min_width(inner_width);
                let shown = if expanded { count } else { count.min(ITEMS_SHOWN) };
                // A solid scroll bar that takes up room, not egui's default floating one. The
                // floating bar is painted only while the pointer is inside the area, so a list
                // with seven more rows below the fold looked exactly like a list that ended —
                // measured on the real window, where the capture showed no bar at all. Solid, it
                // appears only when the rows really do overflow, and then it stays put.
                ui.spacing_mut().scroll.floating = false;
                // Every length reads the same way: the same aligned lines, five of them, and a
                // toggle for the rest. A folder of twelve used to draw a sideways-scrolling strip
                // of little cards instead, which asked the user to scroll a confirmation dialog
                // horizontally to find out what it was about to delete — and the strip was cut
                // off mid-word at the modal's own edge, measured on the real window.
                egui::ScrollArea::vertical()
                    .max_height(ITEM_LIST_MAX_HEIGHT)
                    // Full width, not the width of its own longest line: left to shrink, the
                    // scroll bar parks itself immediately after the longest preview instead of
                    // at the edge of the block, and reads as if it were slicing the text.
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (old, new) in pending.items.iter().take(shown) {
                            rename_line(ui, old, new, trigger_width, accent_color, quiet);
                        }
                    });
                if count > shown {
                    ui.add_space(2.0);
                    let label = format!(
                        "{} {}",
                        expand_glyph(ui.ctx()),
                        fill(t.see_more, &[("n", &(count - shown).to_string())])
                    );
                    if ui.small_button(crate::fonts::icon(label)).clicked() {
                        expand = true;
                    }
                }
            });

        ui.add_space(controls::GAP_WIDE);
        controls::dialog_buttons(ui, |ui| {
            // Windows' order for three answers: the two that keep the new prefix, which differ only
            // in what it reaches, and Cancelar, which keeps the old one, as anyone only looking
            // around Ajustes expects.
            if controls::button(ui, t.cancel, Tone::Normal, true).clicked() {
                cancel = true;
            }
            let only_new = studio::text(state, "Solo las nuevas", "Only new ones", "Bago lang", "सिर्फ़ नए");
            if controls::button(ui, only_new, Tone::Normal, true).clicked() {
                keep = true;
            }
            let label = studio::text(state, "Cambiarlas", "Change them", "Palitan", "बदलें");
            if controls::button(ui, label, Tone::Primary, true).clicked() {
                confirm = true;
            }
        });
    });

    // A click beside it or Esc is a «no» to all of it, never a choice between the answers.
    if modal.should_close() {
        cancel = true;
    }
    if expand {
        if let Some(p) = &mut state.pending_confirm {
            p.expanded = true;
        }
    }
    if confirm {
        state.confirm_pending();
    } else if keep {
        state.cancel_pending_confirm();
    } else if cancel {
        state.cancel_prefix_change();
    }
}

