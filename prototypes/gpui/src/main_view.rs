//! The window: the bar at the top, the search, the list, the «+» and the menus, and what each of
//! them does. An expansion being written is the editor's (`editor.rs`), which takes the whole page.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, App, BoxShadow, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton, Pixels, Point,
    ScrollStrategy, SharedString, UniformListScrollHandle, Window, WindowAppearance, WindowBackgroundAppearance,
    accesskit::Role, actions, anchored, canvas, deferred, div, fill, linear_color_stop, linear_gradient, point,
    prelude::*, px, size, uniform_list,
};
use khipu_i18n::{Lang, Strings};

use crate::Args;
use crate::chrome;
use crate::demo::{self, Expansion};
use crate::editor::{Editor, Left};
use crate::field::{Changed, Field};
use crate::glide::{Glide, Look};
use crate::menu::{self, Entry, Item, Tip};
use crate::motion::{Tween, Wheel, back_out, cubic_out};
use crate::palette::{Palette, mix};
use crate::row::{self, Shown};
use crate::theme::{self, ThemeMode};
use crate::type_scale::{BODY, TITLE, icon};

actions!(khipu, [New, Search, Escape, Next, Previous, Open, Delete, Undo, Redo, Tab, BackTab, RowMenu]);

pub fn bind(cx: &mut App) {
    let at = Some("Khipu");
    cx.bind_keys([
        KeyBinding::new("ctrl-n", New, at),
        KeyBinding::new("ctrl-f", Search, at),
        KeyBinding::new("ctrl-l", Search, at),
        KeyBinding::new("escape", Escape, at),
        KeyBinding::new("down", Next, at),
        KeyBinding::new("up", Previous, at),
        KeyBinding::new("enter", Open, at),
        KeyBinding::new("delete", Delete, at),
        KeyBinding::new("ctrl-z", Undo, at),
        KeyBinding::new("ctrl-y", Redo, at),
        KeyBinding::new("tab", Tab, at),
        KeyBinding::new("shift-tab", BackTab, at),
        KeyBinding::new("shift-f10", RowMenu, at),
        KeyBinding::new("menu", RowMenu, at),
    ]);
    crate::editor::bind(cx);
}

pub const GUTTER: f32 = 24.0;
const PLUS: f32 = 52.0;

/// The same words in the app's four languages, for the few that are not in `khipu-i18n`.
pub fn say(lang: Lang, es: &'static str, en: &'static str, fil: &'static str, hi: &'static str) -> &'static str {
    match lang {
        Lang::Es => es,
        Lang::En => en,
        Lang::Fil => fil,
        Lang::Hi => hi,
    }
}

#[derive(Clone, PartialEq)]
enum Folder {
    All,
    Named(SharedString),
    None,
}

#[derive(Clone, PartialEq)]
enum Open_ {
    More,
    Folders,
    Row(usize, Point<Pixels>),
}

#[derive(Clone)]
enum Act {
    Undo,
    Redo,
    NextTheme,
    Show(Folder),
    Star(usize),
    Power(usize),
    Edit(usize),
    Delete(usize),
}

pub struct MainView {
    focus: FocusHandle,
    lang: Lang,
    strings: &'static Strings,
    mode: ThemeMode,
    opaque: bool,
    palette: Palette,

    all: Rc<Vec<Expansion>>,
    past: Vec<Rc<Vec<Expansion>>>,
    future: Vec<Rc<Vec<Expansion>>>,
    /// What the list shows: places in `all`.
    rows: Rc<Vec<usize>>,

    search: Entity<Field>,
    folder: Folder,
    starred: bool,
    compact: bool,
    paused: bool,
    /// The row the keyboard is on.
    chosen: Option<usize>,

    menu: Option<Open_>,
    menu_at: Option<usize>,
    editor: Option<Entity<Editor>>,

    list: UniformListScrollHandle,
    wheel: Wheel,
    rows_glide: Glide,
    bar_glide: Glide,
    menu_glide: Glide,
    plus_rise: Tween,
    plus_press: Tween,
    plus_over: Tween,
    plus_held: bool,
    bar_seen: Tween,
    /// Where the pointer took hold of the scroll bar, from the top of its thumb's way.
    held: Option<Pixels>,
}

impl Focusable for MainView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MainView {
    pub fn new(args: Args, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let palette = Palette::of(args.theme);
        let hint = say(args.lang, "Buscar", "Search", "Maghanap", "खोजें");
        let search = cx.new(|cx| Field::new(hint, hint, false, BODY, palette, window, cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.chosen = None;
            this.sift(cx);
        })
        .detach();
        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();

        // Windows changing its colours, its contrast theme or its animations reaches the window at
        // once, without asking it over and over.
        let heard = if cfg!(test) { async_channel::bounded(1).1 } else { chrome::watch_windows() };
        cx.spawn_in(window, async move |this, cx| {
            while heard.recv().await.is_ok() {
                // One change arrives as several messages.
                cx.background_executor().timer(Duration::from_millis(60)).await;
                while heard.try_recv().is_ok() {}
                theme::refresh_animations();
                let done = this.update_in(cx, |this: &mut Self, window, cx| {
                    cx.set_reduce_motion(!theme::animations_enabled());
                    this.dress(window, cx);
                });
                if done.is_err() {
                    break;
                }
            }
        })
        .detach();

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut rise = Tween::rest(0.0);
        rise.go(1.0, 0.6, |p| back_out(p, 1.25));
        let mut this = Self {
            focus,
            lang: args.lang,
            strings: args.lang.strings(),
            mode: args.theme,
            opaque: args.opaque,
            palette,
            all: Rc::new(demo::library(args.count)),
            past: Vec::new(),
            future: Vec::new(),
            rows: Rc::default(),
            search,
            folder: Folder::All,
            starred: false,
            compact: args.compact,
            paused: false,
            chosen: None,
            menu: None,
            menu_at: None,
            editor: None,
            list: UniformListScrollHandle::new(),
            wheel: Wheel::default(),
            rows_glide: Glide::default(),
            bar_glide: Glide::default(),
            menu_glide: Glide::default(),
            plus_rise: rise.after(0.15),
            plus_press: Tween::rest(0.0),
            plus_over: Tween::rest(0.0),
            plus_held: false,
            bar_seen: Tween::rest(0.0),
            held: None,
        };
        this.sift(cx);
        this.dress(window, cx);
        this
    }

    /// Puts the theme on everything: the page, Mica behind it, and the title bar.
    fn dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut p = Palette::of(self.mode);
        p.mica &= !self.opaque && chrome::has_mica();
        self.palette = p;
        let light = if p.light { WindowAppearance::Light } else { WindowAppearance::Dark };
        cx.set_window_appearance(Some(light));
        let back = if p.mica { WindowBackgroundAppearance::MicaBackdrop } else { WindowBackgroundAppearance::Opaque };
        window.set_background_appearance(back);
        chrome::colour_title(window, p.caption);
        self.search.update(cx, |field, cx| field.set_palette(p, cx));
        if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| editor.set_palette(p, cx));
        }
        cx.notify();
    }

    /// Works out what the list shows: favourites first, and what is off last.
    fn sift(&mut self, cx: &mut Context<Self>) {
        let needle = self.search.read(cx).text().trim().to_lowercase();
        let mut rows: Vec<usize> = (0..self.all.len())
            .filter(|&i| {
                let e = &self.all[i];
                let here = match &self.folder {
                    Folder::All => true,
                    Folder::Named(name) => e.folder.as_ref() == Some(name),
                    Folder::None => e.folder.is_none(),
                };
                here && (!self.starred || e.favorite) && (needle.is_empty() || e.matches(&needle))
            })
            .collect();
        rows.sort_by_key(|&i| (self.all[i].off, !self.all[i].favorite));
        self.chosen = self.chosen.filter(|&c| c < rows.len());
        self.rows = Rc::new(rows);
        self.wheel.stop();
        cx.notify();
    }

    fn change(&mut self, cx: &mut Context<Self>, how: impl FnOnce(&mut Vec<Expansion>)) {
        self.past.push(self.all.clone());
        self.future.clear();
        how(Rc::make_mut(&mut self.all));
        self.sift(cx);
    }

    /// A change that sorts the list again: the keyboard stays on the expansion it was on.
    fn mark(&mut self, cx: &mut Context<Self>, how: impl FnOnce(&mut Vec<Expansion>)) {
        let on = self.chosen.and_then(|c| self.rows.get(c).copied());
        self.change(cx, how);
        self.chosen = on.and_then(|i| self.rows.iter().position(|&r| r == i));
        if let Some(at) = self.chosen {
            self.list.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn travel(&mut self, back: bool, cx: &mut Context<Self>) {
        let (from, to) = if back { (&mut self.past, &mut self.future) } else { (&mut self.future, &mut self.past) };
        if let Some(then) = from.pop() {
            to.push(std::mem::replace(&mut self.all, then));
            // A menu speaks of a place in the list that may be another expansion's now.
            self.close_menu(cx);
            self.sift(cx);
        }
    }

    fn edit(&mut self, which: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let start = which.and_then(|i| self.all.get(i).cloned());
        let (lang, palette) = (self.lang, self.palette);
        let editor = cx.new(|cx| Editor::new(start, lang, palette, window, cx));
        cx.subscribe_in(&editor, window, move |this, _, left: &Left, window, cx| {
            if let Left::Saved(expansion) = left {
                this.change(cx, |all| match which {
                    Some(i) => all[i] = (**expansion).clone(),
                    None => all.insert(0, (**expansion).clone()),
                });
            }
            this.editor = None;
            window.focus(&this.focus, cx);
            cx.notify();
        })
        .detach();
        self.editor = Some(editor);
        cx.notify();
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        // The theme is tried on with the menu open, one click after another.
        if !matches!(act, Act::NextTheme) {
            self.close_menu(cx);
        }
        match act {
            Act::Undo => self.travel(true, cx),
            Act::Redo => self.travel(false, cx),
            Act::NextTheme => {
                self.mode = match self.mode {
                    ThemeMode::System => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::UltraDark,
                    ThemeMode::UltraDark => ThemeMode::Khipu,
                    ThemeMode::Khipu => ThemeMode::System,
                };
                self.dress(window, cx);
            }
            Act::Show(folder) => {
                self.folder = folder;
                self.chosen = None;
                self.list.scroll_to_item(0, ScrollStrategy::Top);
                self.sift(cx);
            }
            Act::Star(i) => self.mark(cx, |all| all[i].favorite = !all[i].favorite),
            Act::Power(i) => self.mark(cx, |all| all[i].off = !all[i].off),
            Act::Edit(i) => self.edit(Some(i), window, cx),
            Act::Delete(i) => self.change(cx, |all| {
                all.remove(i);
            }),
        }
        cx.notify();
    }

    fn open_menu(&mut self, which: Open_, cx: &mut Context<Self>) {
        let same = self.menu.as_ref() == Some(&which);
        self.menu = (!same).then_some(which);
        self.menu_at = None;
        self.menu_glide = Glide::default();
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.menu_at = None;
        cx.notify();
    }

    fn choose_row(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() - 1;
        let to = self.chosen.map_or(if by > 0 { 0 } else { last }, |at| at.saturating_add_signed(by).min(last));
        self.chosen = Some(to);
        self.wheel.stop();
        self.list.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Up or Down: in the menu that is open, or else in the list.
    fn walk(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(open) = self.menu.clone() else { return self.choose_row(by, cx) };
        let choices = menu::choices(&self.entries(&open));
        let count = choices.len() as isize;
        let mut at = self.menu_at.map_or(if by > 0 { -1 } else { count }, |at| at as isize);
        for _ in 0..count {
            at = (at + by).rem_euclid(count);
            if choices[at as usize].enabled {
                break;
            }
        }
        self.menu_at = Some(at as usize);
        cx.notify();
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.menu.clone() {
            let picked = self.menu_at.and_then(|at| menu::choices(&self.entries(&open)).into_iter().nth(at));
            if let Some(item) = picked {
                self.act(item.act, window, cx);
            }
        } else if !self.focus.is_focused(window) && !self.search.focus_handle(cx).is_focused(window) {
            // A button has the keyboard: the key is its click.
            cx.propagate();
        } else if let Some(row) = self.chosen.or((!self.rows.is_empty()).then_some(0))
            && let Some(&i) = self.rows.get(row)
        {
            self.edit(Some(i), window, cx);
        }
    }

    /// Escape undoes one layer at a time: the menu, the search, the row chosen with the keyboard.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            self.close_menu(cx);
        } else if !self.search.read(cx).text().is_empty() {
            self.search.update(cx, |field, cx| field.set_text("", cx));
            self.sift(cx);
        } else if self.search.focus_handle(cx).is_focused(window) {
            window.focus(&self.focus, cx);
        } else {
            self.chosen = None;
            cx.notify();
        }
    }

    fn entries(&self, which: &Open_) -> Vec<Entry<Act>> {
        let (s, lang) = (self.strings, self.lang);
        match which {
            Open_::More => {
                let theme = match self.mode {
                    ThemeMode::System => s.theme_system,
                    ThemeMode::Light => s.theme_light,
                    ThemeMode::Dark => s.theme_dark,
                    ThemeMode::UltraDark => s.theme_ultra_dark,
                    ThemeMode::Khipu => s.theme_khipu,
                };
                vec![
                    Entry::Item(Item::new("\u{E7A7}", s.undo, Act::Undo).tail("Ctrl+Z").enabled(!self.past.is_empty())),
                    Entry::Item(Item::new("\u{E7A6}", s.redo, Act::Redo).tail("Ctrl+Y").enabled(!self.future.is_empty())),
                    Entry::Rule,
                    Entry::Item(Item::new("\u{E790}", s.appearance_section, Act::NextTheme).tail(theme)),
                ]
            }
            Open_::Folders => {
                let count = |f: &dyn Fn(&Expansion) -> bool| self.all.iter().filter(|e| f(e)).count();
                let mut names: Vec<SharedString> = self.all.iter().filter_map(|e| e.folder.clone()).collect();
                names.sort();
                names.dedup();
                let all = say(lang, "Todas las carpetas", "All folders", "Lahat ng folder", "सभी फ़ोल्डर");
                let mut out = vec![Entry::Item(
                    Item::new("\u{E8B7}", all, Act::Show(Folder::All))
                        .tail(self.all.len().to_string())
                        .checked(self.folder == Folder::All),
                )];
                for name in names {
                    let n = count(&|e| e.folder.as_ref() == Some(&name));
                    let on = self.folder == Folder::Named(name.clone());
                    out.push(Entry::Item(
                        Item::new("\u{E8B7}", name.clone(), Act::Show(Folder::Named(name))).tail(n.to_string()).checked(on),
                    ));
                }
                let loose = count(&|e| e.folder.is_none());
                if loose > 0 {
                    out.push(Entry::Item(
                        Item::new("\u{E8B7}", s.no_folder, Act::Show(Folder::None))
                            .tail(loose.to_string())
                            .checked(self.folder == Folder::None),
                    ));
                }
                out
            }
            Open_::Row(i, _) => {
                let i = *i;
                let Some(e) = self.all.get(i) else { return vec![] };
                let star = Item::new(
                    if e.favorite { "\u{E735}" } else { "\u{E734}" },
                    say(lang, "Favorita", "Favorite", "Paborito", "पसंदीदा"),
                    Act::Star(i),
                )
                .lit(e.favorite);
                let edit = Item::new("\u{E70F}", say(lang, "Editar", "Edit", "I-edit", "बदलें"), Act::Edit(i));
                let power = if e.off {
                    say(lang, "Encender", "Turn on", "Buksan", "चालू करें")
                } else {
                    say(lang, "Apagar", "Turn off", "Patayin", "बंद करें")
                };
                vec![
                    Entry::Pair(star, edit),
                    Entry::Rule,
                    Entry::Item(Item::new("\u{E7E8}", power, Act::Power(i))),
                    Entry::Rule,
                    Entry::Item(
                        Item::new("\u{E74D}", s.delete, Act::Delete(i)).danger().tail(say(lang, "Supr", "Del", "Del", "Del")),
                    ),
                ]
            }
        }
    }

    fn menu_panel(&self, which: &Open_, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let choose = Rc::new(move |act: Act, window: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |this, cx| this.act(act, window, cx));
        });
        self.menu_glide.set_key(self.menu_at);
        div()
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                // Its own button closes it with the click that is coming.
                let own = match this.menu {
                    Some(Open_::More) => Some(2),
                    Some(Open_::Folders) => Some(3),
                    _ => None,
                };
                if own.is_none() || event.button != MouseButton::Left || this.bar_glide.at(event.position) != own {
                    this.close_menu(cx);
                }
            }))
            .child(menu::panel(&self.entries(which), &self.menu_glide, choose, &self.palette, window))
    }

    /// A button of the bar: a glyph in a square, lit by the highlight the bar shares.
    fn command(
        &self,
        id: &'static str,
        key: usize,
        glyph: &'static str,
        ink: gpui::Hsla,
        tip: String,
        window: &Window,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(tip.clone())
            .relative()
            .size(px(32.0))
            .flex()
            .justify_center()
            .text_color(ink)
            .cursor_pointer()
            .child(self.bar_glide.target(key))
            .child(icon(16.0).line(32.0, window).child(glyph))
            .map(|el| reachable(el, 0.0, &self.palette))
            .tooltip(Tip::on(tip, self.palette))
    }

    fn header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (p, s, lang) = (self.palette, self.strings, self.lang);
        let (state, colour) = if self.paused {
            (say(lang, "Pausado", "Paused", "Naka-pause", "रुका हुआ"), p.caution)
        } else {
            (say(lang, "Activo", "Active", "Aktibo", "सक्रिय"), p.success)
        };
        let dot = div().size(px(8.0)).rounded_full().map(|el| {
            if self.paused { el.border_color(colour).border(px(1.5)) } else { el.bg(colour) }
        });
        let views = [s.view_comfortable, s.view_compact];
        let now = usize::from(self.compact);
        let view_tip = format!("{} · {} → {}", s.view_label, views[now], views[1 - now]);
        let (pause_glyph, pause) = if self.paused { ("\u{E768}", s.tray_resume) } else { ("\u{E769}", s.tray_pause) };
        let more = say(lang, "Más opciones", "More options", "Iba pang opsyon", "और विकल्प");
        let title = say(lang, "Expansiones", "Expansions", "Mga expansion", "विस्तार");
        div()
            .relative()
            .h(px(34.0))
            .flex()
            .items_center()
            .child(dot)
            .child(BODY.line(34.0, window).pl(px(8.0)).text_color(p.secondary).child(state))
            .child(div().absolute().inset_0().flex().justify_center().child(TITLE.line(34.0, window).child(title)))
            .child(div().flex_1())
            .child(
                div()
                    .relative()
                    .flex()
                    .gap(px(4.0))
                    .child(self.command("view", 0, if self.compact { "\u{E15C}" } else { "\u{E8FD}" }, p.text, view_tip, window).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.compact = !this.compact;
                            this.list = UniformListScrollHandle::new();
                            this.wheel.stop();
                            cx.notify();
                        }),
                    ))
                    .child(self.command("pause", 1, pause_glyph, p.text, pause.into(), window).on_click(cx.listener(|this, _, _, cx| {
                        this.paused = !this.paused;
                        cx.notify();
                    })))
                    .child(
                        self.command("more", 2, "\u{E712}", p.text, more.into(), window)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.open_menu(Open_::More, cx))),
                    )
                    .when(self.menu == Some(Open_::More), |el| {
                        let panel = self.menu_panel(&Open_::More, window, cx);
                        el.child(div().absolute().top(px(36.0)).right_0().child(
                            deferred(anchored().anchor(Anchor::TopRight).snap_to_window_with_margin(px(8.0)).child(panel)).with_priority(1),
                        ))
                    }),
            )
    }

    fn finder(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (p, lang) = (self.palette, self.lang);
        let focused = self.search.focus_handle(cx).is_focused(window);
        let label: SharedString = match &self.folder {
            Folder::All => say(lang, "Todas las carpetas", "All folders", "Lahat ng folder", "सभी फ़ोल्डर").into(),
            Folder::Named(name) => name.clone(),
            Folder::None => self.strings.no_folder.into(),
        };
        let star_tip = if self.starred {
            say(lang, "Mostrar todas", "Show all", "Ipakita lahat", "सभी दिखाएँ")
        } else {
            say(lang, "Mostrar solo favoritos", "Show favorites only", "Mga paborito lang", "केवल पसंदीदा दिखाएँ")
        };
        let (star, ink) = if self.starred { ("\u{E735}", p.accent) } else { ("\u{E734}", p.text) };
        div()
            .h(px(36.0))
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.0))
            .child(
                boxed(focused, &p)
                    .w(px(340.0))
                    .h(px(36.0))
                    .flex()
                    .items_center()
                    .pl(px(11.0))
                    .pr(px(9.0))
                    .gap(px(8.0))
                    .child(icon(14.0).line(34.0, window).text_color(p.secondary).child("\u{E721}"))
                    .child(div().flex_1().h(px(20.0)).child(self.search.clone())),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("folders")
                            .role(Role::ComboBox)
                            .aria_label(label.clone())
                            .relative()
                            .h(px(32.0))
                            .gap(px(8.0))
                            .cursor_pointer()
                            .map(|el| reachable(el, 10.0, &p))
                            .child(self.bar_glide.target(3))
                            .child(icon(16.0).line(32.0, window).child("\u{E8B7}"))
                            .child(BODY.line(32.0, window).child(label))
                            .child(icon(12.0).line(32.0, window).text_color(p.secondary).child("\u{E70D}"))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.open_menu(Open_::Folders, cx))),
                    )
                    .when(self.menu == Some(Open_::Folders), |el| {
                        let panel = self.menu_panel(&Open_::Folders, window, cx);
                        el.child(div().absolute().top(px(36.0)).left_0().child(
                            deferred(anchored().anchor(Anchor::TopLeft).snap_to_window_with_margin(px(8.0)).child(panel)).with_priority(1),
                        ))
                    }),
            )
            .child(self.command("star", 4, star, ink, star_tip.into(), window).on_click(cx.listener(|this, _, _, cx| {
                this.starred = !this.starred;
                this.sift(cx);
            })))
    }

    fn rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let base = self.list.0.borrow().base_handle.clone();
        self.wheel.step(&base, window);
        self.rows_glide.set_key(None);
        let list = uniform_list(
            if self.compact { "compact" } else { "comfortable" },
            self.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, window: &mut Window, cx| {
                let needle = this.search.read(cx).text().trim().to_lowercase();
                let shown = Shown {
                    needle: &needle,
                    compact: this.compact,
                    width: f32::from(window.viewport_size().width) - GUTTER * 2.0,
                    lang: this.lang,
                };
                range.map(|at| this.row(at, &shown, window, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.list)
        .size_full();

        let look = Look { wash: p.hover, radius: 4.0, hairline: Some(p.hairline), ring: p.ring() };
        let drawn = (base.offset(), base.max_offset(), base.bounds().size);
        let settled = base.clone();
        let top = -f32::from(base.offset().y);
        let left = f32::from(base.max_offset().y) - top;
        // What is cut by the edge of the list fades into the page instead of ending in a line.
        let edge = |more: f32, angle: f32| {
            let full = p.window.opacity((more / 24.0).clamp(0.0, 1.0));
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(20.0))
                .bg(linear_gradient(angle, linear_color_stop(full, 0.0), linear_color_stop(p.window.opacity(0.0), 1.0)))
        };
        div()
            .relative()
            .size_full()
            .child(self.rows_glide.under(look, list))
            // The fades and the thumb are drawn from where the list was. Where laying it out has just
            // moved it, one more frame puts them right.
            .child(
                canvas(
                    move |_, window, _| {
                        if (settled.offset(), settled.max_offset(), settled.bounds().size) != drawn {
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute(),
            )
            .child(self.wheel.listen(&base))
            .when(top > 0.5, |el| el.child(edge(top, 180.0).top_0()))
            .when(left > 0.5, |el| el.child(edge(left, 0.0).bottom_0()))
            .child(self.scroll_bar(&base, window, cx))
    }

    fn row(&self, at: usize, shown: &Shown, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let Some((i, e)) = self.rows.get(at).and_then(|&i| self.all.get(i).map(|e| (i, e))) else {
            return div().id(at);
        };
        let chosen = self.chosen == Some(at);
        let asked = matches!(&self.menu, Some(Open_::Row(which, _)) if *which == i);
        div()
            .id(at)
            .role(Role::ListItem)
            .aria_label(row::said(e, self.lang))
            .when(chosen, |el| el.aria_active_descendant())
            .relative()
            .w_full()
            .child(self.rows_glide.target(at))
            .when(chosen || asked, |el| {
                el.child(div().absolute().inset_0().rounded(px(4.0)).bg(p.selected))
                    .child(
                        div().absolute().left_0().top_0().bottom_0().flex().items_center().child(
                            div().w(px(3.0)).h(px(16.0)).rounded(px(1.5)).bg(p.accent),
                        ),
                    )
            })
            .child(row::row(e, shown, &p, window))
            .on_click(cx.listener(move |this, _, window, cx| this.edit(Some(i), window, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    this.menu = None;
                    this.open_menu(Open_::Row(i, event.position), cx);
                }),
            )
    }

    /// The thumb at the right edge: out of the way until the pointer is over the list.
    fn scroll_bar(&mut self, list: &gpui::ScrollHandle, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view: f32 = list.bounds().size.height.into();
        let over: f32 = list.max_offset().y.into();
        let seen = self.bar_seen.show(window, cx);
        let track = view - 8.0;
        let tall = (track * view / (view + over)).max(32.0);
        let at = if over > 0.0 { -f32::from(list.offset().y) / over * (track - tall) } else { 0.0 };
        let list = list.clone();
        let wheel = self.wheel.clone();
        let p = self.palette;
        div()
            .id("scroll")
            .absolute()
            .top(px(4.0))
            .right(px(-14.0))
            .w(px(14.0))
            .h(px(track.max(0.0)))
            .when(over > 0.5, |el| {
                el.on_hover(cx.listener(|this, over: &bool, _, cx| {
                    let seen = *over || this.held.is_some();
                    this.bar_seen.go(if seen { 1.0 } else { 0.0 }, 0.15, cubic_out);
                    cx.notify();
                }))
                .child(
                    div()
                        .absolute()
                        .right(px(4.0))
                        .top(px(at))
                        .w(px(2.0 + 4.0 * seen))
                        .h(px(tall))
                        .rounded_full()
                        .bg(p.tertiary.opacity(0.55 + 0.35 * seen)),
                )
                .on_mouse_down(MouseButton::Left, cx.listener({
                    let list = list.clone();
                    move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    wheel.stop();
                    this.held = Some(event.position.y - list.offset().y * -((track - tall) / over));
                    cx.notify();
                }}))
                // Held, the thumb follows the pointer wherever it goes.
                .when_some(self.held, |el, from| {
                    let view = cx.weak_entity();
                    el.child(canvas(|_, _, _| {}, move |bounds, _, window, _| {
                        let (moved, dropped) = (view.clone(), view);
                        let let_go = move |this: &mut Self, at: Point<Pixels>, cx: &mut Context<Self>| {
                            this.held = None;
                            if !bounds.contains(&at) {
                                this.bar_seen.go(0.0, 0.15, cubic_out);
                            }
                            cx.notify();
                        };
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, _, cx| {
                            // Let go where the window could not hear it.
                            if !event.dragging() {
                                let _ = moved.update(cx, |this, cx| let_go(this, event.position, cx));
                                return;
                            }
                            let y = -f32::from(event.position.y - from) * over / (track - tall).max(1.0);
                            list.set_offset(point(list.offset().x, px(y.clamp(-over, 0.0))));
                            let _ = moved.update(cx, |_, cx| cx.notify());
                        });
                        window.on_mouse_event(move |event: &gpui::MouseUpEvent, _, _, cx| {
                            let _ = dropped.update(cx, |this, cx| let_go(this, event.position, cx));
                        });
                    }).absolute().inset_0())
                })
            })
    }

    /// The «+»: always on top of the list, in the middle of its foot.
    fn plus(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let rise = self.plus_rise.show(window, cx);
        let press = self.plus_press.show(window, cx);
        let over = self.plus_over.show(window, cx);
        let side = PLUS * (1.0 - 0.08 * press);
        let disc = mix(p.accent, p.window, 0.10 * over + 0.10 * press.max(0.0));
        let ink = mix(p.on_accent, disc, 0.25 * press.max(0.0));
        let dark = if p.light { 1.0 } else { 2.65 };
        let shadow = |y: f32, blur: f32, alpha: f32| BoxShadow {
            color: gpui::black().opacity(alpha * dark),
            offset: point(px(0.0), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.0),
            inset: false,
        };
        let tip = format!("{} (Ctrl+N)", self.strings.new_expansion);
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(12.0 + (rise - 1.0) * (PLUS + 48.0)))
            .h(px(PLUS))
            .flex()
            .justify_center()
            .items_center()
            .child(
                div()
                    .id("new")
                    .role(Role::Button)
                    .aria_label(tip.clone())
                    .block_mouse_except_scroll()
                    .map(|el| reachable(el, 0.0, &p))
                    .size(px(side))
                    .rounded_full()
                    .bg(disc)
                    .cursor_pointer()
                    .when(!p.contrast, |el| el.shadow(vec![shadow(6.0, 6.0, 0.133), shadow(1.0, 1.0, 0.10)]))
                    .when(p.contrast, |el| el.border_1().border_color(p.on_accent))
                    .child(
                        canvas(|_, _, _| {}, move |bounds, _, window, _| {
                            let (long, thin) = (18.0 * side / PLUS, 2.0);
                            for (w, h) in [(long, thin), (thin, long)] {
                                let at = bounds.center() - point(px(w / 2.0), px(h / 2.0));
                                let bar = gpui::Bounds::new(at, size(px(w), px(h)));
                                window.paint_quad(fill(bar, ink).corner_radii(px(1.0)));
                            }
                        })
                        .size_full(),
                    )
                    .tooltip(Tip::on(tip, p))
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        // While it is pressed, GPUI says the pointer left whenever it moves.
                        if *over || !this.plus_held {
                            this.plus_over.go(if *over { 1.0 } else { 0.0 }, 0.12, cubic_out);
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.plus_held = true;
                        this.plus_press.go(1.0, 0.1, cubic_out);
                        cx.notify();
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.plus_held = false;
                        this.plus_press.go(0.0, 0.3, |p| back_out(p, 2.5));
                        cx.notify();
                    }))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if std::mem::take(&mut this.plus_held) {
                            this.plus_press.go(0.0, 0.3, |p| back_out(p, 2.5));
                            this.plus_over.go(0.0, 0.12, cubic_out);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx))),
            )
    }
}

/// A button the Tab key gets to, framed while the keyboard is on it. A click leaves the keyboard
/// where it was. `pad` is what it keeps at its sides, which the frame is drawn in without moving
/// anything.
pub fn reachable(el: gpui::Stateful<gpui::Div>, pad: f32, p: &Palette) -> gpui::Stateful<gpui::Div> {
    let ring = p.text;
    el.flex()
        .items_center()
        .px(px(pad))
        .focusable()
        .tab_stop(true)
        .focus_visible(move |s| s.border_2().border_color(ring).px(px((pad - 2.0).max(0.0))))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// The frame of a text field: a hairline, and the accent under it while it has the keyboard.
pub fn boxed(focused: bool, p: &Palette) -> gpui::Div {
    div()
        .relative()
        .rounded(px(4.0))
        .bg(p.control)
        .border_1()
        .border_color(p.line_strong)
        .overflow_hidden()
        .when(focused, |el| el.child(div().absolute().left_0().right_0().bottom_0().h(px(2.0)).bg(p.accent)))
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let page = div()
            .size_full()
            .bg(p.page())
            .text_color(p.text)
            .on_action(cx.listener(|_, _: &Tab, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &BackTab, window, cx| window.focus_prev(cx)));
        if let Some(editor) = &self.editor {
            return page.child(editor.clone());
        }

        let empty = self.rows.is_empty();
        let bar = Look { wash: p.selected_hover, radius: 4.0, hairline: None, ring: p.ring() };
        let top = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(self.header(window, cx))
            .child(self.finder(window, cx));
        let menu = match self.menu.clone() {
            Some(which @ Open_::Row(_, at)) => {
                let panel = self.menu_panel(&which, window, cx);
                Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.0)).child(panel)).with_priority(1))
            }
            _ => None,
        };
        page.key_context("Khipu")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &New, window, cx| this.edit(None, window, cx)))
            .on_action(cx.listener(|this, _: &Search, window, cx| window.focus(&this.search.focus_handle(cx), cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.walk(1, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.walk(-1, cx)))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.enter(window, cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.travel(true, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.travel(false, cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| {
                let which = match this.menu {
                    Some(Open_::Row(i, _)) => Some(i),
                    _ => this.chosen.and_then(|c| this.rows.get(c).copied()),
                };
                if let Some(i) = which {
                    this.act(Act::Delete(i), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RowMenu, _, cx| {
                let list = this.list.0.borrow().base_handle.clone();
                let tall = if this.compact { row::SHORT } else { row::TALL };
                if let Some((at, &i)) = this.chosen.and_then(|c| this.rows.get(c).map(|i| (c, i))) {
                    let y = list.bounds().top() + list.offset().y + px(tall * (at as f32 + 0.5));
                    this.open_menu(Open_::Row(i, point(list.bounds().left() + px(40.0), y)), cx);
                }
            }))
            .child(
                div()
                    .size_full()
                    .px(px(GUTTER))
                    .pt(px(20.0))
                    .pb(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(self.bar_glide.under(bar, top))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .when(!empty, |el| el.child(self.rows(window, cx)))
                            .when(empty, |el| {
                                el.child(
                                    div().pt(px(48.0)).flex().justify_center().text_color(p.tertiary).child(
                                        BODY.line(24.0, window).child(self.strings.no_matches),
                                    ),
                                )
                            })
                            .child(self.plus(window, cx)),
                    ),
            )
            .children(menu)
    }
}
