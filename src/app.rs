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


//! The program with a window: the eframe `App`, and what it is made of.
//!
//! - [`state`]: `AppState`, everything the screens read and every change they can make.
//! - [`palette`]: the colours, the type ramp and the theme in force.
//! - [`window`]: the window's geometry, backdrop and title bar.
//! - [`studio_input`]: the preview build's clicks, for screenshots.
//!
//! What stays here is [`KhipuApp`]. It owns the tray and the theme watch, drains their queues and the
//! hotkey's once a frame, and hands the frame to a view. The hotkey itself is held by `AppState`,
//! because Settings changes it.
//!
//! `logic` runs every frame *including while the window is hidden in the tray*, and eframe forbids
//! drawing anything from it. `ui` runs only when there is a window. Work that must happen whether or
//! not anybody is looking goes in `logic`; anything that draws goes in `ui`. The search window looks
//! like the exception and is not: logic only keeps it alive and sends it commands, and it draws
//! itself in its own pass — see `ui::search_view`.

mod palette;
mod state;
mod studio_input;
mod window;
pub mod words;

pub use palette::*;
pub use state::*;
pub(crate) use studio_input::studio_clicks;

use crate::autostart;
use crate::fonts;
use crate::i18n::{Lang, Strings};
use crate::settings::{Settings, SettingsStore};
use crate::tray::{Tray, TrayEvents};
use crate::ui;
use crate::wake::Wake;
use crate::yaml::model::MatchFile;
use eframe::egui;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
use window::{WindowIcons, dpi_of, fit_window_to, set_cloaked, stand_on_mica, title_bar_is_dark, work_area_for};
use windows::Win32::Foundation::HWND;

/// The native handle behind the winit window, for everything asked of Windows directly.
fn hwnd_of(window: &winit::window::Window) -> Option<HWND> {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut std::ffi::c_void)),
        _ => None,
    }
}

/// Whatever has the keyboard is in the accessibility tree at the end of every pass, drawn or not.
///
/// A box is often given the focus in the frame before it is drawn — «+» asking for the new
/// folder's name, a step jumping to its first field — and egui names the focused id in AccessKit's
/// update whether or not a node was made for it. AccessKit takes that as a broken tree and panics,
/// which is a crash for anyone whose screen reader, Voice Access, or other UI Automation client is
/// listening; nobody else ever runs that code. An empty node under the window fills the gap for
/// that one frame; the next, the real widget writes its own.
pub(crate) fn keep_focus_in_accessibility_tree(ctx: &egui::Context) {
    ctx.on_end_pass(
        "focus-in-accessibility-tree",
        std::sync::Arc::new(|ui: &mut egui::Ui| {
            if let Some(id) = ui.ctx().memory(|m| m.focused()) {
                ui.ctx().accesskit_node_builder(id, |_| ());
            }
        }),
    );
}

/// Whether an input event brings Devanagari into a text box: typed, through an input method, or
/// dropped in from elsewhere with Ctrl+V.
fn typed_devanagari(event: &egui::Event) -> bool {
    use crate::yaml::model::has_devanagari;
    match event {
        egui::Event::Text(text) | egui::Event::Paste(text) => has_devanagari(text),
        egui::Event::Ime(egui::ImeEvent::Commit(text)) => has_devanagari(text),
        _ => false,
    }
}

pub struct KhipuApp {
    state: AppState,
    tray: Tray,
    /// Tray and menu events, delivered by the threads that wait on them rather than fetched by a
    /// timer. See [`crate::tray::spawn_event_pumps`].
    tray_events: TrayEvents,
    window: Option<Arc<winit::window::Window>>,
    /// The same window, as Windows knows it.
    hwnd: Option<HWND>,
    last_theme_check: Instant,
    /// Listens for Windows appearance broadcasts. `None` if it could not be started, in which
    /// case `poll_theme` falls back to its timer.
    theme_watch: Option<crate::sysevents::ThemeWatch>,
    /// The search window Alt+Space opens. See [`crate::ui::search_view`].
    search: crate::ui::search_view::SearchWindow,
    questions: std::sync::mpsc::Receiver<crate::typing_watch::Questions>,
    /// What arrived behind a Tab or an Enter in the launcher, kept for its next frame.
    launcher_held: Vec<egui::Event>,
    /// While `now` is before this, the appearance is re-read every frame: Windows announces a
    /// change slightly before all the values behind it have settled.
    theme_recheck_until: Instant,
    is_light: bool,
    /// The accent the current palette was built from, so a change to it in Windows can be noticed
    /// without re-reading the registry from drawing code.
    last_accent: egui::Color32,
    /// Native small/large window icons are reselected when this window moves between DPI scales.
    window_icons: Option<WindowIcons>,
    start_hidden_pending: bool,
    /// Set when this frame is drawn for a window nobody can see, or one about to be put away: the
    /// round «+» is then held, after drawing, until the window opens.
    hold_new_button: bool,
    /// Set as the window goes to the tray, so eframe saves its size and place at the end of that
    /// frame rather than at its next half-minute: a hidden window draws no frames, and an update or
    /// a shutdown that ends the program there would otherwise lose the size it was given.
    save_now: std::cell::Cell<bool>,
    /// Whether the frame just drawn is the main window's. See `auto_save_interval`.
    main_drawn: std::cell::Cell<bool>,
    /// Where the window was and how big, last frame, and when to save it since it changed. An idle
    /// window draws no frames, so eframe's half-minute would never come for the last change.
    place: Option<(winit::dpi::PhysicalPosition<i32>, winit::dpi::PhysicalSize<u32>)>,
    place_save_due: Option<Instant>,
    /// Set by the tray's Quit item. The window's close handler normally cancels the close and hides
    /// to the tray instead; this is what tells it that this particular close is meant.
    quitting: bool,
    /// Holds each visible frame until the compositor's next pass. See [`crate::pacing`].
    pacer: crate::pacing::Pacer,
    /// The theme `sync_title_bar` last put on the title bar itself, and when.
    title_bar_set: Option<(winit::window::Theme, Instant)>,
    /// Whether the font set installed now has the Devanagari face. See
    /// [`AppState::needs_devanagari`].
    devanagari_on: bool,
    /// The banner as it was last drawn, kept while it slides away after it has gone.
    banner_leaving: Option<Banner>,
    /// Whether the pointer was on the banner last frame: a message being read does not leave.
    banner_hovered: bool,
}

/// How long a correction of the title bar's theme stands before `sync_title_bar` makes it again.
/// See there for why it has to be made more than once.
const TITLE_BAR_RECHECK: Duration = Duration::from_millis(250);

pub struct StartupContext {
    pub match_file: MatchFile,
    pub match_file_path: PathBuf,
    pub backups_dir: PathBuf,
    pub settings: Settings,
    pub settings_store: SettingsStore,
    pub exe_path: PathBuf,
    pub tray: Tray,
    pub start_hidden: bool,
    /// What already went wrong before the window even opened, so we can surface it as soon as the
    /// UI is visible instead of it being silently lost.
    pub startup_warnings: Vec<String>,
    /// Set if the expansions file exists but could not be read. The model is the empty fallback,
    /// so saving stays refused until the app is restarted against a file it can parse.
    pub load_error: Option<String>,
}

impl KhipuApp {
    pub fn new(cc: &eframe::CreationContext<'_>, mut ctx: StartupContext) -> Self {
        refresh_contrast();
        let is_light = contrast_is_light().unwrap_or(ctx.settings.theme_mode.is_light());
        let window = cc.winit_window().cloned();
        let hwnd = window.as_deref().and_then(hwnd_of);
        let window_icons = hwnd.map(WindowIcons::put_on);
        // A size remembered on one machine travels with the folder to the next one, so a window
        // saved on a large monitor can arrive on a laptop taller than the screen. Correct it before
        // anything is drawn, and size the text to the screen that is actually here.
        let work_area = window
            .as_deref()
            .and_then(|w| crate::display::work_area(w.scale_factor() as f32))
            .or_else(|| crate::display::work_area(crate::display::system_scale()));
        if let Some(hwnd) = hwnd
            && let Some(area) = work_area_for(hwnd).or(work_area)
        {
            fit_window_to(hwnd, area);
        }
        // 1.0 when the screen cannot be measured, never more: the sizes in `apply_layout_style` are
        // Windows 11's own, so unscaled is already correct and a larger fallback would blow the
        // type up on precisely the machine we know least about.
        let text_scale = work_area.map_or(1.0, |a| crate::display::text_scale(a.height));
        apply_layout_style(&cc.egui_ctx, text_scale);
        // The preview build can draw itself at more pixels than the screen's scale gives it, for
        // images that have to stay sharp at 4K (the Store's screenshots): the whole window, type
        // and icons, rendered at that factor, not enlarged afterwards.
        if cfg!(feature = "preview")
            && let Some(zoom) = std::env::var("EM_PREVIEW_ZOOM").ok().and_then(|z| z.parse::<f32>().ok())
        {
            cc.egui_ctx.set_zoom_factor(zoom.clamp(1.0, 4.0));
        }
        crate::theme::refresh_animations();
        apply_motion(&cc.egui_ctx);
        keep_focus_in_accessibility_tree(&cc.egui_ctx);
        set_palette_for(ctx.settings.theme_mode);
        // The window stands on Mica — the wallpaper, blurred and tinted to the theme — as
        // Explorer's and Settings' do: the title bar wears it, and the page is left clear so it shows
        // through there too (`page_fill`). Set once, because DWM keeps it on the window for life,
        // hidden in the tray or not, and tints it light or dark from the theme `apply_theme` gives
        // the window. Like every Mica window it goes solid while another window is active. A Windows
        // older than build 22523 says no, and the window stays the solid colour it always was.
        if let Some(hwnd) = hwnd {
            MICA_READY.store(stand_on_mica(hwnd), std::sync::atomic::Ordering::Relaxed);
            // Text carried in from another program and let go on the list makes an expansion.
            crate::textdrop::install(hwnd, &cc.egui_ctx);
        }
        apply_theme(&cc.egui_ctx, window.as_deref(), hwnd, is_light);
        let devanagari_on = ctx.settings.lang == Lang::Hi;
        let devanagari_missing = fonts::install(&cc.egui_ctx, devanagari_on);

        let warnings = std::mem::take(&mut ctx.startup_warnings);
        let startup_warning = (!warnings.is_empty()).then(|| warnings.join("\n\n"));
        // The root window, always: `request_repaint` alone means whichever window is being drawn at that
        // moment, which from another thread can be the launcher, and `logic` runs for the root only.
        let wake = {
            let ctx = cc.egui_ctx.clone();
            Wake::new(move || ctx.request_repaint_of(egui::ViewportId::ROOT))
        };
        let hotkey = {
            let chosen = ctx.settings.launcher_shortcut.as_deref();
            crate::hotkey::start(&wake, chosen.and_then(crate::hotkey::Shortcut::from_config))
        };
        // Built before the tray is handed over to the app: the pump has to recognise the Quit item
        // by its own id, so that it can end the program without waiting for a frame that, hidden in
        // the tray, may never come.
        let tray_events = crate::tray::spawn_event_pumps(&wake, ctx.tray.quit_id());

        let mut state = AppState {
            match_file: ctx.match_file,
            match_file_path: ctx.match_file_path,
            backups_dir: ctx.backups_dir,
            settings: ctx.settings,
            settings_store: ctx.settings_store,
            view: View::List,
            settings_open: false,
            whats_new_open: false,
            prefix_before: None,
            settings_note: None,
            typing_trial: Default::default(),
            search: String::new(),
            banner: None,
            load_error: ctx.load_error,
            // Asked before `exe_path` is moved just below: the answer depends on which executable
            // this is, because a Run entry naming a different copy starts that one, not this one.
            autostart_enabled: autostart::is_enabled(&ctx.exe_path),
            exe_path: ctx.exe_path,
            selected: BTreeSet::new(),
            selection_anchor: None,
            paused: false,
            pause_toggle_requested: false,
            renaming_folder: None,
            pending_confirm: None,
            history: History::default(),
            pending_transfer: None,
            library_issues: vec![],
            review_open: false,
            pending_language_refresh: false,
            pending_theme_refresh: false,
            khipu_spotlight: None,
            welcome_trial: Default::default(),
            onboarding_expanded: false,
            search_shortcut: hotkey.current.unwrap_or(crate::hotkey::DEFAULT),
            hotkey: Some(hotkey),
            shortcut_capture: None,
            shortcut_taken: None,
            list_revision: 0,
            typing_published: 0,
            list_cache: None,
            list_cache_key: None,
            devanagari_cache: Default::default(),
            dialog_owner: DialogOwner::new(hwnd),
        };
        state.library_issues = crate::transfer::library_issues(&state.match_file);
        state.review_open = !state.settings.library_review_seen && !state.library_issues.is_empty();
        if state.library_issues.is_empty() {
            state.drop_orphan_folders();
        }

        if let Some(warning) = startup_warning {
            state.set_error_banner(warning);
        }

        // First run gets the welcome screen. The preview build can be shown the first run again, in
        // any saved language and theme, by a file beside the exe — a real first run can only ever speak Windows' language.
        let replay = cfg!(feature = "preview")
            && std::env::current_exe()
                .ok()
                .and_then(|exe| Some(exe.parent()?.join("preview-onboarding")))
                .is_some_and(|flag| flag.exists());
        if state.settings.onboarding_done && !replay {
            // After an update, the few new things worth trying, once. The studio shows it only when
            // asked, so that every other capture is of the screen it was meant to be of.
            let studio = cfg!(feature = "preview");
            state.whats_new_open = if studio {
                ui::whats_new_view::studio_wants_it()
            } else {
                state.settings.whats_new_seen.as_deref() != Some(ui::whats_new_view::RELEASE)
            };
        } else {
            // Starting with Windows is on from the first run: an expander that is not running is
            // one that does nothing, and the last step of the welcome says where to turn it off.
            // A first run only — whoever already has a settings file has already chosen.
            if !replay {
                state.enable_autostart();
            }
            state.view = View::Onboarding;
        }
        // Only ever true for somebody who has chosen Hindi: it is the one case where the face is
        // asked for at all. It used to be raised by a missing *symbols* font too, and raised
        // regardless of language — a red error about Devanagari at every start, on machines where
        // nobody had asked for it and nothing was actually wrong with what they could see.
        if devanagari_missing {
            state.set_error_banner(state.t().hindi_font_missing);
        }

        // Started in the tray after an update, the card waits behind a closed window: the dot on
        // the icon says so, until the window opens. Nothing jumps to the front by itself.
        if ctx.start_hidden && state.whats_new_open {
            ctx.tray.set_news(true, state.t());
        }

        Self {
            state,
            tray: ctx.tray,
            tray_events,
            window,
            hwnd,
            last_theme_check: Instant::now(),
            theme_watch: crate::sysevents::ThemeWatch::start(wake.clone()),
            search: Default::default(),
            questions: crate::typing_watch::start(wake),
            launcher_held: Vec::new(),
            theme_recheck_until: Instant::now(),
            is_light,
            last_accent: read_system_accent(is_light),
            window_icons,
            start_hidden_pending: ctx.start_hidden,
            hold_new_button: false,
            save_now: std::cell::Cell::new(false),
            main_drawn: std::cell::Cell::new(false),
            place: None,
            place_save_due: None,
            quitting: false,
            pacer: Default::default(),
            title_bar_set: None,
            devanagari_on,
            banner_leaving: None,
            banner_hovered: false,
        }
    }

    /// Applies a language change: swaps the font set (some scripts need a system font egui doesn't
    /// bundle) and re-labels the tray, neither of which `AppState` can reach on its own.
    fn apply_language_change(&mut self, ctx: &egui::Context) {
        // The font set is rebuilt, because one of its faces belongs to one language: the 5.3 MB
        // Devanagari collection is picked up when Hindi is chosen and let go again when it is not.
        // Everything else in the set is the same either way, so this is the only moment it can
        // change and the only moment the missing-font warning can become true or stop being true.
        self.devanagari_on = self.state.needs_devanagari();
        let missing = fonts::install(ctx, self.devanagari_on);
        if missing && self.state.settings.lang == Lang::Hi {
            self.state.set_error_banner(self.state.t().hindi_font_missing);
        }
        self.tray.relabel(self.state.t());
    }

    /// Picks the Devanagari face up the first frame something on screen needs it although the
    /// interface is not in Hindi — a month spelled in Hindi, an expansion written in it. Without
    /// it those came out as empty boxes. It is let go only with a language change: the font set is
    /// rebuilt then anyway, and rebuilding it back and forth on leaving the editor would only clear
    /// the glyph atlas for nothing.
    fn sync_devanagari(&mut self, ctx: &egui::Context) {
        if !self.devanagari_on && (self.state.needs_devanagari() || self.search.query_has_devanagari()) {
            self.devanagari_on = true;
            fonts::install(ctx, true);
            ctx.request_repaint();
        }
    }

    fn hide_to_tray(&self) {
        self.save_now.set(true);
        if let Some(window) = &self.window {
            window.set_visible(false);
        }
    }

    /// Saves the window's size and place once it has stayed as it is for two seconds.
    fn save_moved_window(&mut self, ctx: &egui::Context) {
        const SETTLED: Duration = Duration::from_secs(2);
        let place = self.window.as_ref().and_then(|w| Some((w.outer_position().ok()?, w.inner_size())));
        if place != self.place {
            // The first one is where it opened, which is saved already.
            if self.place.is_some() {
                self.place_save_due = Some(Instant::now() + SETTLED);
            }
            self.place = place;
        }
        if let Some(due) = self.place_save_due {
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.place_save_due = None;
                self.save_now.set(true);
            } else {
                ctx.request_repaint_after(left);
            }
        }
    }

    /// Shows the window from the tray — and makes sure it comes back somewhere it can be used.
    ///
    /// Three things can be wrong by the time this runs, none of them the user's doing: the size
    /// restored from `ui_state.ron` may have been recorded on a different machine, the position may
    /// be on a monitor that has since been unplugged, and the scale factor may have changed when
    /// the laptop was docked. Each of those on its own produces a window that is tiny, off-screen,
    /// or both — and a window with no taskbar button, in those states, is genuinely hard to get
    /// back. So the geometry is checked against the monitor it is actually on, every time, and
    /// corrected before anyone sees it.
    fn show_and_focus(&self) {
        let (Some(window), Some(hwnd)) = (&self.window, self.hwnd) else {
            return;
        };
        // Only ever set by a start hidden in the tray; clearing both is harmless every other time.
        set_cloaked(hwnd, false);
        self.tray.set_news(false, self.state.t());
        {
            use winit::platform::windows::WindowExtWindows as _;
            window.set_skip_taskbar(false);
        }
        window.set_visible(true);
        // Restored before it is measured: minimized to the taskbar and then opened from the tray,
        // it would otherwise be checked at the size of nothing.
        window.set_minimized(false);
        if let Some(area) = work_area_for(hwnd) {
            fit_window_to(hwnd, area);
        }
        window.focus_window();
        // winit's own focus call is `SetForegroundWindow`, which Windows ignores for a process that
        // does not own the last input event — and a click on a tray icon is input to the shell, not
        // to us. Without this the window reappears behind everything else on a busy desktop.
        crate::display::bring_to_front(hwnd);
    }

    /// Opens the search window when its shortcut is pressed, or closes it if it is already up, and
    /// passes what the shortcut box in Settings hears on to it.
    ///
    /// The window that had the keyboard is remembered here, before ours takes it — that is where
    /// the expansion has to end up, and by the time anything is chosen it is far too late to ask.
    fn poll_hotkey(&mut self, ctx: &egui::Context) {
        let Some(hotkey) = &self.state.hotkey else {
            return;
        };
        let mut pressed = None;
        for event in hotkey.take_events() {
            match event {
                crate::hotkey::Event::Pressed(target) => pressed = Some(target),
                crate::hotkey::Event::Held(mods) => {
                    if self.state.shortcut_capture.is_some() {
                        self.state.shortcut_capture = Some(mods);
                    }
                }
                crate::hotkey::Event::Captured(shortcut) => self.state.set_launcher_shortcut(shortcut),
                crate::hotkey::Event::Cancelled => self.state.shortcut_capture = None,
            }
        }
        let Some(target) = pressed else { return };
        if self.search.is_open() {
            self.search.close(ctx);
            return;
        }
        let over = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        let prefix = self.state.settings.prefix.clone();
        if self.state.paused { return; }
        let Some(revision) = crate::typing_watch::launcher_revision(target) else { return };
        // Nothing is written on this: a field between two owners of the keyboard is still there.
        if target.is_some_and(|target| target.left()) { return; }
        self.search.prepare_native(target, self.state.settings.lang, revision);
        self.search.open(ctx, self.state.list_all(), self.state.t(), &prefix, over);
    }

    /// The preview build opens the launcher for a screenshot when `preview-launcher.txt` appears
    /// beside the exe: its first line is what to have typed, its second where to put the window,
    /// `x,y` in screen pixels; a third line, `enter`, presses Enter in it. Off-screen and never
    /// focused, unlike the shortcut's way in.
    #[cfg(feature = "preview")]
    fn studio_launcher(&mut self, ctx: &egui::Context) {
        let Some(file) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("preview-launcher.txt"))) else {
            return;
        };
        // An idle preview draws no frames; look again shortly, so a file dropped in is seen.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let Ok(text) = std::fs::read_to_string(&file) else { return };
        let _ = std::fs::remove_file(&file);
        let mut lines = text.lines();
        let query = lines.next().unwrap_or("").trim();
        let mut xy = lines.next().unwrap_or("").split(',').filter_map(|n| n.trim().parse::<f32>().ok());
        let ppp = ctx.pixels_per_point();
        let at = egui::pos2(xy.next().unwrap_or(-3000.0) / ppp, xy.next().unwrap_or(100.0) / ppp);
        let enter = lines.next().is_some_and(|line| line.trim() == "enter");
        let prefix = self.state.settings.prefix.clone();
        // As if from Alt+Space now, so it is not closed at once as left over from before.
        let revision = crate::typing_watch::launcher_revision(None).unwrap_or_default();
        self.search.prepare_native(None, self.state.settings.lang, revision);
        self.search.open_for_studio(ctx, self.state.list_all(), self.state.t(), &prefix, query, at, enter);
    }

    /// Keeps the search window alive, and inserts the expansion once one is picked: on a thread
    /// of its own, which confirms the original field is still there before anything is written.
    fn show_search_window(&mut self, ctx: &egui::Context) {
        self.search.keep_alive(ctx);
        if let Ok(request) = self.questions.try_recv() {
            self.search.ask(ctx, request, self.state.settings.lang);
        }
        match self.search.take_chosen() {
            Some(crate::ui::search_view::Chosen::Native(target, text, launcher, revision)) => {
                std::thread::spawn(move || target.insert_after_launcher(launcher, &text, revision));
            }
            Some(crate::ui::search_view::Chosen::Create(trigger)) => self.create_from_search(ctx, &trigger),
            None => {}
        }
    }

    /// A search that found nothing, left with Enter: the window comes up with a new expansion
    /// already holding that trigger, so all that is left is to write what it says. An expansion
    /// already being written, or the first-run screens, are left as they are: the window comes up
    /// and nothing is lost.
    fn create_from_search(&mut self, ctx: &egui::Context, trigger: &str) {
        // The preview build, opened behind everything, stays there.
        if !(cfg!(feature = "preview") && std::env::var_os("EM_PREVIEW_BACKGROUND").is_some()) {
            self.show_and_focus();
        }
        if matches!(self.state.view, View::Edit(_) | View::Onboarding) {
            return;
        }
        crate::ui::studio::create_expansion(ctx, &mut self.state);
        if let View::Edit(edit) = &mut self.state.view {
            (edit.prefix, edit.word) = crate::ui::edit_form::split_trigger(trigger);
        }
    }

    fn drain_tray_events(&self) {
        loop {
            match self.tray_events.tray.try_recv() {
                Ok(TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }) => self.show_and_focus(),
                Ok(_) => {}
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
            }
        }
    }

    fn drain_menu_events(&mut self, ctx: &egui::Context) {
        let t = self.state.t();
        while let Ok(event) = self.tray_events.menu.try_recv() {
            if self.tray.is_quit(&event.id) {
                // Only the polite half of quitting happens here: let the close through, so eframe
                // shuts the window down in order and writes its saved size and position. Ending the
                // process belongs to the menu pump — see `tray::finish_quit`
                // — because those must happen whether or not this frame ever runs, and on a
                // machine hiding in the tray with nothing to repaint, it may not.
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.tray.handle_menu_id(&event.id, t);
        }
    }

    /// Keeps the window's title bar — which Windows draws, not us — matching the theme the rest of
    /// the window is using.
    ///
    /// Setting it once when the theme changes isn't enough: at startup the window is still being
    /// set up and winit applies the *system* theme to it after our call, which is how a light
    /// window could end up under a dark title bar. Comparing against what the window actually
    /// reports and correcting any mismatch fixes that case and any other.
    ///
    /// What the window reports is not what its title bar shows, though. winit only ever records the
    /// theme it picked itself — the system's, when the window is made and on every settings
    /// broadcast — and never one it is asked for, so with the app light over a dark Windows, or dark
    /// over a light one, the two never agree however often the bar is corrected. It used to be
    /// corrected on every frame, and each correction is two calls into the window manager: 0.65 ms
    /// of every frame, measured, three times what drawing the whole list takes. Now a correction
    /// stands for [`TITLE_BAR_RECHECK`] before the next one. The only thing that can undo it
    /// meanwhile is a settings broadcast, which winit answers by putting the system's theme back.
    ///
    /// And it is only made again once something has undone it: what the bar is wearing is read off
    /// the window first ([`title_bar_is_dark`]), which costs next to nothing. Where Windows will not
    /// say, the correction is remade every [`TITLE_BAR_RECHECK`] regardless, as it always was.
    fn sync_title_bar(&mut self) {
        let Some(window) = &self.window else {
            return;
        };
        let wanted = if self.is_light {
            winit::window::Theme::Light
        } else {
            winit::window::Theme::Dark
        };
        if window.theme() == Some(wanted) {
            return;
        }
        if self.hwnd.and_then(title_bar_is_dark) == Some(wanted == winit::window::Theme::Dark) {
            return;
        }
        let now = Instant::now();
        let fresh = self
            .title_bar_set
            .is_some_and(|(theme, at)| theme == wanted && now.duration_since(at) < TITLE_BAR_RECHECK);
        if !fresh {
            window.set_theme(Some(wanted));
            self.title_bar_set = Some((wanted, now));
        }
    }

    /// Keeps the palette in step with Windows' own appearance settings: light/dark, and the user's
    /// accent colour.
    ///
    /// Normally nothing here touches the registry at all. Windows announces both changes by
    /// broadcasting a message, and [`crate::sysevents::ThemeWatch`] is listening for it on a thread
    /// of its own; the check below is then a single atomic read, and the registry is only consulted
    /// on the frame where something actually changed. That also makes the change *immediate*
    /// instead of arriving up to two seconds late.
    ///
    /// The timer survives as a fallback for the case where that listener could not be created. It
    /// is better to update a couple of seconds late than to sit on a stale palette forever.
    fn poll_theme(&mut self, ctx: &egui::Context) {
        let now = Instant::now();

        if let Some(hwnd) = self.hwnd
            && self.window_icons.as_ref().is_none_or(|icons| icons.dpi != dpi_of(hwnd))
        {
            self.window_icons = Some(WindowIcons::put_on(hwnd));
        }

        if let Some(watch) = &self.theme_watch
            && watch.take_changed()
        {
            // Windows announces the change before everything behind it has settled — the
            // accent palette in particular is written by a different component than the
            // light/dark flag. Reading once, immediately, can therefore pick up the old value
            // and then not look again for half a minute. So an announcement opens a short
            // window during which we keep re-reading.
            self.theme_recheck_until = now + Duration::from_millis(1500);
        }

        if now < self.theme_recheck_until {
            // Keep frames coming while the window is open, so the re-reads actually happen.
            ctx.request_repaint_after(Duration::from_millis(150));
        } else {
            // How often to look when nothing has been announced. Every two seconds if there is no
            // listener at all, which is the one case that books frames for it; with one, on the
            // first frame drawn after half a minute, purely so a notification we never received — a
            // tool that edits the registry without telling anyone, a broadcast lost while the
            // machine was busy — repairs itself the next time the window is used instead of leaving
            // the palette wrong until the app restarts.
            let backstop = if self.theme_watch.is_some() {
                Duration::from_secs(30)
            } else {
                if self.window.as_ref().and_then(|w| w.is_visible()).unwrap_or(true) {
                    ctx.request_repaint_after(Duration::from_secs(2));
                }
                Duration::from_secs(2)
            };
            if self.last_theme_check.elapsed() < backstop {
                return;
            }
        }
        self.last_theme_check = now;

        if crate::theme::refresh_animations() {
            apply_motion(ctx);
        }

        if let Err(message) = self.tray.refresh_appearance(self.state.t()) {
            self.state.set_error_banner(message);
        }

        let mode = self.state.settings.theme_mode;
        // A contrast theme switched on or off (or swapped for another) changes every colour at once,
        // and says nothing about light or dark through the flag read above.
        let contrast_changed = refresh_contrast();
        let is_light = contrast_is_light().unwrap_or_else(|| mode.is_light());
        let accent_now = read_system_accent(is_light);
        if contrast_changed || is_light != self.is_light || accent_now != self.last_accent {
            self.is_light = is_light;
            self.last_accent = accent_now;
            apply_theme(ctx, self.window.as_deref(), self.hwnd, is_light);
        }
    }

    fn show_banner(&mut self, ui: &mut egui::Ui) {
        let t = self.state.t();
        let Some(banner) = &self.state.banner else {
            return;
        };
        if infobar(ui, banner, t) {
            self.state.banner = None;
        }
    }
}

/// One message in Windows' InfoBar, the full width of `ui`. Returns whether it was closed.
///
/// Drawn at the top of the window, on the screens that have no island (see `ui::island`).
pub fn infobar(ui: &mut egui::Ui, banner: &Banner, t: &Strings) -> bool {
    let is_light = !ui.visuals().dark_mode;
    // Windows' InfoBar: a quiet tint of the severity, the one line colour around it, and the
    // severity said twice — by the icon's colour and by the icon's shape — never by colour
    // alone. The words stay in the ordinary text colour, where they are easiest to read.
    let (fill, glyph, ink) = match banner.kind {
        BannerKind::Info => (infobar_info(is_light), ui::glyphs::Glyph::Info, accent(ui.visuals())),
        BannerKind::Error => (infobar_error(is_light), ui::glyphs::Glyph::Error, danger(is_light)),
    };
    let mut close = false;
    egui::Frame::default()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, hairline(is_light)))
        .corner_radius(ui::controls::RADIUS_SECTION)
        .inner_margin(egui::Margin { left: 14, right: 6, top: 6, bottom: 6 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The buttons take their place first, and the message fills what is left of the
            // row, wrapping into as many lines as it needs.
            //
            // The obvious order was what stood here -- message, then buttons pushed to the
            // right -- and it cut long messages off at the window edge without a mark: a
            // label laid out along a horizontal row is offered unlimited width, so it never
            // wraps, and the frame just clips whatever overruns. These messages carry the
            // reason something failed, usually with Windows' own words at the end of the
            // sentence, which is exactly the part that went over the edge.
            ui.horizontal_top(|ui| {
                let (slot, _) = ui.allocate_exact_size(
                    egui::vec2(ui::glyphs::SIZE, ui::controls::FIELD_HEIGHT),
                    egui::Sense::hover(),
                );
                ui::glyphs::paint(ui, slot, glyph, ui::glyphs::SIZE, ink);
                ui.add_space(ui::controls::GAP_WIDE - ui.spacing().item_spacing.x);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    ui.spacing_mut().item_spacing.x = ui::controls::GAP_TIGHT;
                    if ui::controls::icon_button(ui, ui::glyphs::Glyph::Close, t.banner_close_tip, true)
                        .clicked()
                    {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        // Centred on the buttons' line while it is one line; from the top once
                        // it wraps, like the InfoBar's own message.
                        let line = ui.text_style_height(&egui::TextStyle::Body);
                        ui.add_space(((ui::controls::FIELD_HEIGHT - line) * 0.5).max(0.0));
                        ui.add(egui::Label::new(&banner.message).wrap());
                    });
                });
            });
        });
    close
}

impl eframe::App for KhipuApp {
    /// What is under the page: nothing over Mica, so the backdrop shows; the window's grey otherwise.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if mica() { [0.0; 4] } else { win_background(self.is_light).to_normalized_gamma_f32() }
    }

    /// eframe's half-minute, except for a frame that has something to save: see `save_now`. And never
    /// after a frame of the launcher: eframe asks then too, and would save the launcher's size and
    /// place as the main window's.
    fn auto_save_interval(&self) -> std::time::Duration {
        if !self.main_drawn.take() {
            std::time::Duration::MAX
        } else if self.save_now.take() {
            std::time::Duration::ZERO
        } else {
            std::time::Duration::from_secs(30)
        }
    }

    /// The main window's focus comes from Windows on every frame, not from the last notice winit
    /// passed on: one lost notice used to leave every text box without its caret and highlight
    /// until the window was hidden and opened again. See [`crate::display::has_keyboard_focus`].
    /// The launcher's viewport keeps winit's answer: it is a window of its own, with its own focus.
    /// Its questions hold back what is typed right behind a Tab or an Enter for the next frame, so
    /// it lands in the field the key moved to. See [`crate::ui::keys::hold_after_focus_move`].
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // The glyph atlas is as wide as the largest texture the graphics card accepts, up to
        // 16 384 pixels, and only its height grows to fit. On an NVIDIA card that is a strip
        // 16 384 wide, four bytes a pixel, kept once by egui and again by the driver — most of it
        // empty, for the few sizes of one typeface this window uses. 2048, egui's own portable
        // default, holds them all. Set for every window, before the first frame builds the atlas.
        raw_input.max_texture_side = Some(raw_input.max_texture_side.map_or(2048, |side| side.min(2048)));
        if raw_input.viewport_id != egui::ViewportId::ROOT {
            if crate::ui::keys::hold_after_focus_move(&mut raw_input.events, &mut self.launcher_held) {
                ctx.request_repaint_of(raw_input.viewport_id);
            }
            return;
        }
        if cfg!(feature = "preview") && std::env::var_os("EM_PREVIEW_BACKGROUND").is_some() {
            studio_clicks(ctx, raw_input);
        }
        if let Some(focused) = self.hwnd.and_then(crate::display::has_keyboard_focus) {
            raw_input.focused = focused;
        }
        // The studio is never brought to the front, so without this no capture could show what a
        // focused field looks like.
        if cfg!(feature = "preview") && std::env::var_os("EM_PREVIEW_FOCUSED").is_some() {
            raw_input.focused = true;
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.window.as_ref().and_then(|w| w.is_visible()).unwrap_or(true) {
            self.pacer.wait_for_compositor();
            ui::list_view::raise_new_button(ctx);
            self.save_moved_window(ctx);
        } else {
            self.hold_new_button = true;
        }

        // `with_visible(false)` in main.rs is not enough on its own: eframe shows the root window
        // after painting its first frame whatever the builder said (`post_rendering`, eframe
        // 0.36.2), which is after this runs. So the window is cloaked before that frame reaches
        // the screen, and the hide goes out as a viewport command, which eframe applies after its
        // own show. Hiding it directly here, as this used to, was undone a moment later: starting
        // with Windows opened the window at every login.
        if self.start_hidden_pending {
            self.start_hidden_pending = false;
            self.hold_new_button = true;
            if let Some(hwnd) = self.hwnd {
                set_cloaked(hwnd, true);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        self.drain_tray_events();
        self.drain_menu_events(ctx);
        self.poll_hotkey(ctx);
        #[cfg(feature = "preview")]
        self.studio_launcher(ctx);
        self.show_search_window(ctx);

        self.tray.tick(self.state.t());

        // Settings changes that need more than `AppState` to take effect are applied here, once,
        // rather than from inside the settings screen's own rendering.
        if std::mem::take(&mut self.state.pending_language_refresh) {
            self.apply_language_change(ctx);
        }
        self.sync_devanagari(ctx);
        if std::mem::take(&mut self.state.pending_theme_refresh) {
            set_palette_for(self.state.settings.theme_mode);
            refresh_contrast();
            self.is_light = contrast_is_light().unwrap_or(self.state.settings.theme_mode.is_light());
            self.last_accent = read_system_accent(self.is_light);
            apply_theme(ctx, self.window.as_deref(), self.hwnd, self.is_light);
        }

        self.poll_theme(ctx);
        self.sync_title_bar();

        // The folder picker is a modal too, and it opens from Ajustes rather than from the list,
        // so its Esc cannot live inside the list-only block below.
        // Each Esc that closes a dialog is spent on it: left in the queue, the list would read it
        // as well and close the screen behind the dialog in the same keystroke.
        let esc = |ctx: &egui::Context| {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        };
        if self.state.review_open && esc(ctx) {
            self.state.close_library_review();
        } else if self.state.pending_transfer.is_some() && esc(ctx) {
            self.state.cancel_pending_transfer();
        }

        // Esc backs out of a pending confirmation. The rest of what Esc means on the list — the
        // search, then the open row, then the picking — is the list's own (`list_view::keyboard`),
        // and in the editor it is Cancelar. The confirmation is drawn over every screen, so this is.
        // egui reports it as a physical key, so it works the same on a keyboard that prints "Esc",
        // "Escape" or nothing at all.
        // The prefix's question backs out all the way, to the prefix there was before.
        if let Some(pending) = &self.state.pending_confirm {
            let prefix = matches!(pending.kind, PendingConfirmKind::RenamePrefix);
            if esc(ctx) {
                if prefix {
                    self.state.cancel_prefix_change();
                } else {
                    self.state.cancel_pending_confirm();
                }
            }
        }
        // Ajustes last: the picker it opens sits in front of it and has already had its Esc. An
        // open drop-down (the language) takes its own Esc and closes, and Ajustes stays.
        if self.state.settings_open && !egui::Popup::is_any_open(ctx) && esc(ctx) {
            self.state.close_settings();
        }

        // The X hides to the tray rather than quitting — except when the tray's own Quit item is
        // what asked for the close, which is the one way out of the program.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && !crate::EXPERIMENTAL {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray();
            self.hold_new_button = true;
        }

        // Idle, in the tray or in view, the app schedules nothing at all. Everything there is to
        // find out about arrives on its own: a tray click and a menu pick wake it through
        // `spawn_event_pumps`, a Windows appearance change through `sysevents`. The one exception is
        // a ten-minute pause, which ends at a time rather than on an event, so that alone books a
        // frame — and books it for the moment it is actually due.
        if let Some(until) = self.tray.timed_pause_deadline() {
            ctx.request_repaint_after(until.saturating_duration_since(Instant::now()));
        }
        // Windows can leave this thread with no keyboard focus while the window is still visible and
        // active, and then nothing typed reaches the text box the person just clicked.
        // `restore_keyboard_focus` explains what that state is and why clicking cannot get out of
        // it. It is checked on every frame the window is up, and between frames by a timer that
        // draws nothing, because the repair has to arrive without being asked for.
        if self.window.as_ref().and_then(|w| w.is_visible()).unwrap_or(true)
            && let Some(hwnd) = self.hwnd
        {
            crate::display::restore_keyboard_focus(hwnd);
            crate::display::watch_keyboard_focus(hwnd);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.main_drawn.set(true);
        // Whatever box it is typed into — a folder's name, a form's blank, the prefix — Hindi
        // arriving from the keyboard brings its letters with it, without each box having to ask.
        if !self.devanagari_on && ui.input(|i| i.events.iter().any(typed_devanagari)) {
            self.devanagari_on = true;
            fonts::install(ui.ctx(), true);
            ui.ctx().request_repaint();
        }
        // `show_collapsible` slides the panel in/out and correctly shrinks the space given to
        // everything below it as it animates, so the banner appearing or disappearing never
        // overlaps the rest of the interface — it always pushes it, never covers it.
        //
        // A message that needs nothing from anyone leaves by itself once it has been read, unless
        // the pointer is on it; one that went away is drawn as it was while it slides out. On the
        // list nothing is drawn here at all, nor is one that offers an undo: the island says it
        // (see `ui::island`), and holds it itself while the pointer is there.
        self.state.drop_stale_undo();
        let on_list = matches!(self.state.view, View::List);
        if let Some(banner) = &self.state.banner {
            let island = on_list || banner.undo.is_some();
            match banner.lifetime() {
                Some(life) if island || !self.banner_hovered => {
                    let left = life.saturating_sub(banner.posted.elapsed());
                    if left.is_zero() {
                        self.state.banner = None;
                    } else {
                        ui.ctx().request_repaint_after(left);
                    }
                }
                _ => {}
            }
        }
        // What is said inside Ajustes runs out the same way; the island there holds it.
        if let Some(note) = &self.state.settings_note
            && note.lifetime().is_some_and(|life| note.posted.elapsed() >= life)
        {
            self.state.settings_note = None;
        }
        let top = self.state.banner.as_ref().filter(|b| !on_list && b.undo.is_none());
        if let Some(banner) = top {
            self.banner_leaving = Some(Banner {
                kind: banner.kind,
                message: banner.message.clone(),
                undo: None,
                posted: banner.posted,
                seq: banner.seq,
            });
        }
        let mut live = top.is_some();
        // Both animations are told every frame, banner or not: egui starts an animation it has not
        // seen at its target, so one first asked when the banner arrives would not slide at all.
        let fade = ui.ctx().animate_bool(egui::Id::new("banner-fade"), live);
        if !live && self.banner_leaving.is_none() {
            ui.ctx().animate_bool_responsive(egui::Id::new("banner").with("animation"), false);
        }
        if live || self.banner_leaving.is_some() {
            let gutter = ui::controls::page_margin(ui.available_width());
            let shown = egui::Panel::top("banner")
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::default()
                        .fill(page_fill(self.is_light))
                        .inner_margin(egui::Margin {
                            left: gutter,
                            right: gutter,
                            top: gutter.saturating_sub(4),
                            bottom: 0,
                        }),
                )
                .show_collapsible(ui, &mut live, |ui| {
                    ui.set_opacity(fade);
                    if !on_list && self.state.banner.as_ref().is_some_and(|b| b.undo.is_none()) {
                        self.show_banner(ui);
                    } else if let Some(leaving) = &self.banner_leaving {
                        infobar(ui, leaving, self.state.t());
                    }
                });
            self.banner_hovered = shown.as_ref().is_some_and(|s| ui.rect_contains_pointer(s.response.rect));
            if shown.is_none() {
                self.banner_leaving = None;
            }
        }

        // The pause state belongs to the tray; the library only shows it. Copied in before the
        // frame is drawn and the request read back after, so a view never holds the tray and never
        // pauses typing itself. See [`AppState::paused`].
        self.state.paused = self.tray.is_paused();

        // The gutter is the first thing that gives on a narrow window — before any control is
        // allowed to shrink. See [`ui::controls::page_margin`].
        let gutter = ui::controls::page_margin(ui.available_width());
        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(page_fill(self.is_light))
                    .inner_margin(egui::Margin::symmetric(gutter, gutter.saturating_sub(4))),
            )
            .show(ui, |ui| match &self.state.view {
                View::List => ui::list_view::show(ui, &mut self.state),
                View::Edit(_) => ui::edit_form::show(ui, &mut self.state),
                View::Tips => ui::tips_view::show(ui, &mut self.state),
                View::Onboarding => ui::onboarding_view::show(ui, &mut self.state),
                View::FolderOptions(_) => ui::folder_view::show(ui, &mut self.state),
            });

        ui::list_view::show_move_modal(ui.ctx(), &mut self.state);
        ui::list_view::show_create_folder_modal(ui.ctx(), &mut self.state);
        ui::list_view::show_rename_modal(ui.ctx(), &mut self.state);
        // Before the folder picker, which opens from it and has to be the one on top.
        ui::whats_new_view::show(ui.ctx(), &mut self.state);
        ui::settings_view::show(ui.ctx(), &mut self.state);
        // After Ajustes: the prefix question opens from it, and has to be the one on top.
        ui::list_view::show_pending_confirm(ui.ctx(), &mut self.state);
        ui::settings_view::show_folder_picker(ui.ctx(), &mut self.state);
        // Publish edits and exclusions even if this is the last frame before hiding.
        self.state.publish_typing();
        ui::glide::end_frame(ui.ctx());
        if std::mem::take(&mut self.hold_new_button) {
            ui::list_view::hold_new_button(ui.ctx());
        }

        if std::mem::take(&mut self.state.pause_toggle_requested) {
            self.tray.toggle(self.state.t());
            self.state.paused = self.tray.is_paused();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box given the focus before it is drawn — what «+» does for the new folder's name — still
    /// leaves the focused node in AccessKit's update; without it, a screen reader crashed the app.
    #[test]
    fn the_focused_widget_is_always_in_the_accessibility_tree() {
        let ctx = egui::Context::default();
        keep_focus_in_accessibility_tree(&ctx);
        ctx.enable_accesskit();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.memory_mut(|m| m.request_focus(egui::Id::new("drawn next frame")));
        });
        // No painter here takes the font atlas; a debug build insists it is let go on purpose.
        output.textures_delta.clear();
        let update = output.platform_output.accesskit_update.expect("AccessKit is on");
        assert!(update.nodes.iter().any(|(id, _)| *id == update.focus));
    }
}
