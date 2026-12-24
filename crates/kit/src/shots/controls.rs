//! The same for what opens, chooses, scrolls and speaks: a page with all of it, its pictures, and
//! what each control promises to the pointer, to the keyboard and to Narrator.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::accesskit::TreeUpdate;
use gpui::{ListAlignment, ListState, Role, ScrollDelta, ScrollEvent, ScrollHandle, Toggled, UniformListScrollHandle, VisualTestContext, actions, uniform_list};

use super::*;
use crate::{
    Badge, Card, CardRow, Dialog, Expander, Flyout, InfoBar, Item, Line, Menu, Modal, Notice, Place, Popup, Scrolling, Segmented, Select, Switch, Tick, Tipped, Tone,
    inset, section, tag,
};

actions!(controls, [Rename]);

const LANGUAGES: [&str; 4] = ["Español", "English", "Filipino", "हिन्दी"];
const PREFIXES: [&str; 5] = [";", ":", "/", ".", "Otro"];
const TOPICS: [(&str, &str); 3] = [
    ("Encontrar y editar", "Escribe parte del activador, del nombre o del texto. Un clic en una expansión la abre para cambiarla."),
    ("Organizar en carpetas", "Las carpetas guardan juntas las expansiones que se usan juntas. Borrar una carpeta no borra lo que tiene dentro."),
    ("Usar fechas", "Una expansión puede escribir la fecha de hoy con la forma que elijas."),
];

struct Controls {
    language: usize,
    prefix: Option<usize>,
    on: [bool; 2],
    picked: [bool; 2],
    open: [bool; 3],
    topics: Glide,
    news: Presence<(Tone, &'static str)>,
    context: Popup,
    question: Modal<&'static str>,
    long: bool,
    rows: UniformListScrollHandle,
    done: Rc<RefCell<Vec<&'static str>>>,
}

impl Controls {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            language: 0,
            prefix: Some(0),
            on: [true, false],
            picked: [true, false],
            open: [true, false, false],
            topics: Glide::default(),
            news: Presence::default(),
            context: Popup::new(cx),
            question: Modal::default(),
            long: false,
            rows: UniformListScrollHandle::new(),
            done: Rc::default(),
        }
    }

    fn settings(&self, cx: &mut Context<Self>) -> Div {
        let switch = |i: usize, name: &'static str, cx: &mut Context<Self>| {
            Switch::new(name, name, self.on[i]).on_change(cx.listener(move |page, on: &bool, _, cx| {
                page.on[i] = *on;
                cx.notify();
            }))
        };
        let language = cx.listener(|page, to: &usize, _, cx| {
            page.language = *to;
            cx.notify();
        });
        let prefix = cx.listener(|page, to: &usize, _, cx| {
            page.prefix = Some(*to);
            cx.notify();
        });
        let first = Card::new("Escribir")
            .child(
                CardRow::new("Idioma")
                    .about("El de la aplicación, no el de lo que escribes.")
                    .control(Select::new("language", "Idioma", LANGUAGES, Some(self.language)).width(px(160.0)).on_change(language)),
            )
            .child(
                CardRow::new("Prefijo").about("Lo que se escribe delante de cada activador.").below(
                    Segmented::new("prefix", "Prefijo", PREFIXES, self.prefix).codes(4).on_change(prefix),
                ),
            )
            .child(CardRow::new("Solo en esta carpeta").control(switch(0, "folder", cx)))
            .child(CardRow::new("Avisar al terminar").control(switch(1, "tell", cx)));
        let ticks = div().flex().gap(WIDE).children((0..2).map(|i| Tick::new(i, self.picked[i])));
        let badges = div()
            .flex()
            .items_center()
            .gap(WIDE)
            .child(ticks)
            .children([3, 27, 140].map(Badge::count))
            .child(Badge::dot(Ink::Success))
            .child(Badge::dot(Ink::Tertiary).hollow())
            .child(Tipped::new("path", "Dónde está").child(tag(cx).gap(px(6.0)).child(Icon::new(glyph::SETTINGS).size(px(14.0))).child(Label::new("Ajustes"))));
        column().gap(SECTION_GAP).child(first).child(badges).child(
            Notice::new(Tone::Error).child(Label::strong("Se borrarán 12 expansiones")).child(Label::new("No se pueden recuperar después de cerrar la aplicación.").wrap()),
        )
    }

    fn topics(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let topics = TOPICS.iter().enumerate().map(|(i, (title, text))| {
            Expander::new(*title, *title, self.open[i], &self.topics, i)
                .on_toggle(cx.listener(move |page, open: &bool, _, cx| {
                    page.open[i] = *open;
                    cx.notify();
                }))
                .child(Label::new(*text).wrap())
        });
        div().child(self.topics.under(Look::controls(p), div().flex().flex_col().children(topics)))
    }

    fn bar(&self) -> Div {
        let done = self.done.clone();
        let more = Flyout::new(Button::icon("more", glyph::MORE, "Más")).place(Place::below().end().width(px(240.0))).menu(move |menu, _, _| lines(menu, &done));
        let card = Flyout::new(Button::new("card", "Ayuda").subtle().trailing(Icon::new(glyph::CHEVRON_DOWN).size(px(12.0)).ink(Ink::Secondary)))
            .place(Place::below().width(px(260.0)))
            .card(|_, _, _| Label::new("Una burbuja con lo que haga falta dentro, que da la vuelta.").wrap());
        div().flex().justify_between().child(card).child(more)
    }

    fn list(&self, cx: &App) -> impl IntoElement + use<> {
        let rows = uniform_list("rows", 60, |range, _, _| {
            range.map(|i| div().h(CONTROL).w_full().flex().items_center().px(CARD_X).child(Label::new(format!("Línea {}", i + 1)))).collect::<Vec<_>>()
        });
        section(cx).p(px(1.0)).h(px(150.0)).child(Scrolling::rows("list", &self.rows, rows).flex_1())
    }
}

fn lines(menu: Menu, done: &Rc<RefCell<Vec<&'static str>>>) -> Menu {
    let item = |name: &'static str| {
        let done = done.clone();
        Item::new(name).on_pick(move |_, _, _| done.borrow_mut().push(name))
    };
    menu.pair(item("Copiar").icon(glyph::COPY), item("Pegar").icon(glyph::PASTE))
        .separator()
        .item(item("Cambiar nombre").icon(glyph::RENAME).action(Rename))
        .item(item("Mover a otra carpeta").icon(glyph::MOVE_TO_FOLDER).disabled(true))
        .item(item("Favorita").checked(true).stays())
        .item(item("Trabajo").icon(glyph::FOLDER).detail("12"))
        .separator()
        .item(item("Borrar").icon(glyph::DELETE).danger().action(Erase))
}

impl Render for Controls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let news = self.news.frame(window, cx).map(|(&(tone, text), phase)| {
            InfoBar::new("news", tone, text, phase).on_close(
                "Cerrar",
                cx.listener(|page, _, _, cx| {
                    page.news.hide();
                    cx.notify();
                })
                ,
            )
        });
        let close = || {
            cx.listener(|page, _, window, cx| {
                page.question.close(window, cx);
                cx.notify();
            })
            
        };
        let (dismiss, cancel, accept, long) = (close(), close(), close(), self.long);
        let done = self.done.clone();
        let accept = Rc::new(move |window: &mut Window, cx: &mut App| {
            done.borrow_mut().push("accepted");
            accept(&(), window, cx);
        });
        let erase = accept.clone();
        let question = self.question.frame(window, cx).map(|(name, stage)| {
            Dialog::new("question", format!("¿Borrar «{name}»?"), stage)
                .on_dismiss(dismiss)
                .on_accept(move |_, window, cx| accept(window, cx))
                .child(Label::new("Sus expansiones se quedan, sin carpeta.").ink(Ink::Secondary).wrap())
                .when(long, |el| el.child(column().pt(WIDE).children((0..40).map(|i| Label::new(format!("Línea {}", i + 1))))))
                .action(Button::new("erase", "Borrar").accent().on_click(move |_, window, cx| erase(window, cx)))
                .action(Button::new("cancel", "Cancelar").on_click(move |_, window, cx| cancel(&(), window, cx)))
        });
        let done = self.done.clone();
        let context = self.context.menu(Place::below().width(px(240.0)), window, cx, move |menu, _, _| lines(menu, &done));
        let open = self.context.clone();
        let half = || column().flex_1().min_w_0().gap(SECTION_GAP);
        WindowFrame::new("Khipu", words()).children(news).child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(px(24.0))
                .p(px(24.0))
                .on_mouse_down(MouseButton::Right, move |event, window, cx| open.open_at(event.position, window, cx))
                .child(half().child(self.settings(cx)))
                .child(half().child(self.bar()).child(self.topics(&p, cx)).child(self.list(cx)).child(inset(cx).child(Label::code(";hola").ink(Ink::Accent)))),
        )
        .children(context)
        .children(question)
    }
}

fn open(cx: &mut TestAppContext, scale: f32) -> Stage<Controls> {
    cx.update(|cx| cx.bind_keys([gpui::KeyBinding::new("f2", Rename, None)]));
    Stage::open(cx, (1000.0, 640.0), scale, |_, cx| Controls::new(cx))
}

impl Stage<Controls> {
    fn change(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Controls, &mut Window, &mut Context<Controls>)) {
        self.with(cx, |window, cx| self.view.update(cx, |page, cx| {
            f(page, window, cx);
            cx.notify();
        }));
        cx.run_until_parked();
    }
}

/// The page at rest, with its menu, with its message and with its dialog.
#[test]
fn the_controls_draw_in_every_theme() {
    let mut cx = studio();
    for (name, palette) in themes() {
        cx.update(|cx| put_on(palette, cx));
        for scale in [1.0, 1.5] {
            let percent = (scale * 100.0) as u32;
            let stage = open(&mut cx, scale);
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("controls-{name}-{percent}"));
            stage.press(&mut cx, 960.0, 72.0);
            stage.let_go(&mut cx, 960.0, 72.0);
            stage.settle(&mut cx);
            stage.point_at(&mut cx, 850.0, 180.0);
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("controls-{name}-{percent}-menu"));
            stage.keys(&mut cx, "escape");
            stage.change(&mut cx, |page, window, cx| {
                page.news.show((Tone::Error, "No se pudo guardar. Revisa que quede espacio en el disco."));
                page.question.open("Trabajo", window, cx);
            });
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("controls-{name}-{percent}-dialog"));
        }
    }
}

// ---- What opens ----

/// Where the rows of `Controls` are, in logical pixels.
const MORE: (f32, f32) = (960.0, 72.0);
const EMPTY: (f32, f32) = (600.0, 610.0);

impl Stage<Controls> {
    fn click(&self, cx: &mut TestAppContext, (x, y): (f32, f32)) {
        self.point_at(cx, x, y);
        self.press(cx, x, y);
        self.let_go(cx, x, y);
        self.settle(cx);
    }

    /// What Narrator is told: every control with its role, its name and its state.
    fn told(&self, cx: &mut TestAppContext) -> TreeUpdate {
        VisualTestContext::from_window(self.window, cx).simulate_accessibility_activation();
        self.draw(cx);
        self.with(cx, |window, _| window.last_a11y_tree_update().cloned()).unwrap_or_else(|| panic!("nothing told"))
    }

    /// The name of what Narrator says the keyboard is on.
    fn focused_name(&self, cx: &mut TestAppContext) -> String {
        let told = self.told(cx);
        told.nodes.iter().find(|(id, _)| *id == told.focus).and_then(|(_, node)| node.label()).unwrap_or_default().to_string()
    }

    fn tab_to(&self, cx: &mut TestAppContext, name: &str) {
        for _ in 0..30 {
            if self.focused_name(cx) == name {
                return;
            }
            self.keys(cx, "tab");
        }
        panic!("Tab never gets to {name}");
    }

    fn done(&self, cx: &TestAppContext) -> Vec<&'static str> {
        self.view.read_with(cx, |page, _| page.done.borrow().clone())
    }

    /// Whether the menu of the page is open, and the line that is lit.
    fn context(&self, cx: &TestAppContext) -> (bool, Option<usize>) {
        self.view.read_with(cx, |page, cx| (page.context.is_open(cx), page.context.0.read(cx).lines.lit()))
    }
}

/// A card goes on the side asked for if it fits there and on the other if it does not, never leaves
/// the window, and scrolls nothing away: its content is where the card is.
#[test]
fn a_popup_finds_its_place() {
    let mut cx = studio();
    // The anchor, the place, and where the content of 100 by 60 must start.
    let cases: [([f32; 4], Place, (f32, f32)); 6] = [
        ([50.0, 40.0, 80.0, 32.0], Place::below(), (50.0, 76.0)),
        ([50.0, 260.0, 80.0, 32.0], Place::below(), (50.0, 172.0)),
        ([50.0, 40.0, 80.0, 32.0], Place::above(), (50.0, 76.0)),
        ([350.0, 40.0, 40.0, 32.0], Place::below(), (268.0, 76.0)),
        ([200.0, 100.0, 80.0, 32.0], Place::below().end(), (156.0, 136.0)),
        ([200.0, 100.0, 80.0, 32.0], Place::above().center(), (178.0, 12.0)),
    ];
    for ([x, y, w, h], place, wanted) in cases {
        let popup: Rc<RefCell<Option<Popup>>> = Rc::default();
        let at = Rc::new(Cell::new(None));
        let (kept, seen) = (popup.clone(), at.clone());
        struct One(Popup, [f32; 4], Place, Rc<Cell<Option<Point<Pixels>>>>);
        impl Render for One {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let seen = self.3.clone();
                let [x, y, w, h] = self.1;
                let card = self.0.card(self.2, window, cx, |_, _| {
                    div().w(px(100.0)).h(px(60.0)).child(gpui::canvas(move |at, _, _| seen.set(Some(at.origin)), |_, _, _, _| {}).size_full())
                });
                let anchor = div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).child(self.0.anchor(cx));
                div().size_full().relative().child(anchor).children(card)
            }
        }
        let stage = Stage::open(&mut cx, (400.0, 300.0), 1.0, move |_, cx| {
            let popup = Popup::new(cx);
            *kept.borrow_mut() = Some(popup.clone());
            One(popup, [x, y, w, h], place, seen)
        });
        let Some(popup) = popup.borrow().clone() else { panic!("no popup") };
        stage.with(&mut cx, |window, cx| popup.open(window, cx));
        stage.settle(&mut cx);
        let Some(origin) = at.get() else { panic!("nothing drawn") };
        // The card keeps 12 round what it holds.
        assert_eq!((f32::from(origin.x) - 12.0, f32::from(origin.y) - 12.0), wanted, "from {x}, {y}");
    }
}

/// Without room on either side, a menu takes the side with more and scrolls in it.
#[test]
fn a_menu_taller_than_the_window_scrolls() {
    let mut cx = studio();
    let stage = Stage::open(&mut cx, (560.0, 160.0), 1.0, |_, cx| Long(Popup::new(cx), Glide::default()));
    let popup = stage.view.read_with(&cx, |long, _| long.0.clone());
    stage.with(&mut cx, |window, cx| popup.open_at(at(16.0, 100.0), window, cx));
    stage.settle(&mut cx);
    let image = stage.shoot(&mut cx);
    save(&image, "menu-short-window");
    let card = Theme::default().palette.card.to_rgb();
    let inside = |y: u32| (f32::from(image.get_pixel(30, y).0[0]) - card.r * 255.0).abs() < 1.5;
    assert!(!inside(5) && inside(12) && inside(96) && !inside(103), "it is not between the edge and the pointer");
    stage.keys(&mut cx, "end up");
    assert_eq!(popup.0.read_with(&cx, |state, _| state.lines.lit()), Some(19));
    let scrolled = popup.0.read_with(&cx, |state, _| state.lines.scroll.offset().y);
    assert!(scrolled < px(-400.0), "the last folder is out of sight at {scrolled:?}");
}

/// The arrows pass over what cannot be chosen and come round, a letter goes to the next name that
/// starts with it, the pointer and the keys move the same light, and choosing closes the menu,
/// gives the keyboard back and does it once.
#[test]
fn a_menu_goes_by_keyboard() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    stage.keys(&mut cx, "tab");
    let before = stage.with(&mut cx, |window, cx| window.focused(cx));
    assert!(before.is_some());
    stage.change(&mut cx, |page, window, cx| page.context.open_at(at(500.0, 100.0), window, cx));
    stage.settle(&mut cx);
    assert_eq!(stage.context(&cx), (true, Some(0)), "opened by keyboard, it starts on the first");
    let mut lit = Vec::new();
    for key in ["right", "right", "left", "down", "down", "down", "down", "end", "up", "home", "up", "c", "c", "b", "shift-tab"] {
        stage.keys(&mut cx, key);
        lit.push(stage.context(&cx).1.unwrap_or(99));
    }
    assert_eq!(lit, [1, 1, 0, 1, 2, 4, 5, 6, 5, 0, 6, 0, 2, 6, 5]);

    // One that stays, and one that closes.
    stage.keys(&mut cx, "f space");
    assert_eq!((stage.done(&cx), stage.context(&cx).0), (vec!["Favorita"], true));
    // «Pegar», in the second half of the first line.
    stage.point_at(&mut cx, 700.0, 120.0);
    stage.settle(&mut cx);
    assert_eq!(stage.context(&cx).1, Some(1));
    stage.keys(&mut cx, "down enter");
    stage.settle(&mut cx);
    assert_eq!((stage.done(&cx), stage.context(&cx).0), (vec!["Favorita", "Cambiar nombre"], false));
    assert!(stage.with(&mut cx, |window, cx| window.focused(cx)) == before, "the keyboard did not come back");
}

/// A press outside closes it and does nothing else; a right click opens it again there, unlit.
/// On its way out it takes no second click.
#[test]
fn a_menu_closes_on_a_press_outside() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    let right = |cx: &mut TestAppContext, x: f32, y: f32| {
        let event = MouseDownEvent { button: MouseButton::Right, position: at(x, y), modifiers: Modifiers::default(), click_count: 1, first_mouse: false };
        stage.send(cx, PlatformInput::MouseDown(event));
    };
    stage.point_at(&mut cx, 500.0, 500.0);
    right(&mut cx, 500.0, 500.0);
    stage.settle(&mut cx);
    assert_eq!(stage.context(&cx), (true, None));
    // The switch under the press does not turn.
    stage.click(&mut cx, (453.0, 283.0));
    assert!(!stage.context(&cx).0);
    assert!(stage.view.read_with(&cx, |page, _| page.on[0]), "the press went through");
    stage.click(&mut cx, (453.0, 283.0));
    assert!(!stage.view.read_with(&cx, |page, _| page.on[0]));

    right(&mut cx, 500.0, 200.0);
    stage.settle(&mut cx);
    right(&mut cx, 300.0, 300.0);
    stage.settle(&mut cx);
    assert!(stage.context(&cx).0, "it did not open again");
    // «Trabajo», at its new place, twice.
    let line = (400.0, 300.0 + 4.0 + 32.0 * 4.0 + 9.0 + 16.0);
    stage.point_at(&mut cx, line.0, line.1);
    for _ in 0..2 {
        stage.press(&mut cx, line.0, line.1);
        stage.let_go(&mut cx, line.0, line.1);
        stage.play(&mut cx, FRAME * 2);
    }
    assert_eq!(stage.done(&cx), ["Trabajo"]);
    // Behind another window it does not stay.
    right(&mut cx, 500.0, 200.0);
    stage.settle(&mut cx);
    assert!(stage.context(&cx).0);
    VisualTestContext::from_window(stage.window, &cx).deactivate_window();
    stage.draw(&mut cx);
    assert!(!stage.context(&cx).0, "it stayed behind another window");
}

/// A button opens its menu and closes it again, and has the keyboard when it does.
#[test]
fn a_button_opens_and_closes_its_menu() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    let blank = stage.shoot(&mut cx);
    stage.tab_to(&mut cx, "Más");
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!(stage.focused_name(&mut cx), "Copiar");
    stage.keys(&mut cx, "escape");
    stage.settle(&mut cx);
    assert_eq!(stage.focused_name(&mut cx), "Más");
    stage.click(&mut cx, MORE);
    let opened = stage.shoot(&mut cx);
    stage.click(&mut cx, MORE);
    let again = stage.shoot(&mut cx);
    assert!(opened != again && opened != blank);
    stage.click(&mut cx, MORE);
    assert!(stage.shoot(&mut cx) == opened);
}

// ---- What is chosen ----

/// The arrows change a closed drop-down and a segmented control, Tab stops once at each, and an
/// open drop-down starts on what is chosen.
#[test]
fn choices_go_by_keyboard() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    let chosen = |cx: &TestAppContext| stage.view.read_with(cx, |page, _| (page.language, page.prefix));
    stage.tab_to(&mut cx, "Idioma");
    stage.keys(&mut cx, "down down up up up");
    assert_eq!(chosen(&cx), (0, Some(0)), "it does not come round");
    stage.keys(&mut cx, "down down enter");
    stage.settle(&mut cx);
    assert_eq!(stage.focused_name(&mut cx), "Filipino");
    stage.keys(&mut cx, "up enter");
    stage.settle(&mut cx);
    assert_eq!((chosen(&cx).0, stage.focused_name(&mut cx).as_str()), (1, "Idioma"));

    stage.keys(&mut cx, "tab");
    assert_eq!(stage.focused_name(&mut cx), "Prefijo");
    stage.keys(&mut cx, "left");
    assert_eq!(chosen(&cx).1, Some(4), "it comes round");
    stage.keys(&mut cx, "right right down");
    assert_eq!(chosen(&cx).1, Some(2));
    stage.keys(&mut cx, "end home");
    assert_eq!(chosen(&cx).1, Some(0));
    stage.keys(&mut cx, "tab space");
    assert_eq!(stage.focused_name(&mut cx), "folder");
    assert!(!stage.view.read_with(&cx, |page, _| page.on[0]));
}

/// The mark of a segmented control ends exactly on what is chosen, at every scale.
#[test]
fn the_mark_ends_on_what_is_chosen() {
    let mut cx = studio();
    for scale in SCALES {
        let stage = page(&mut cx, (300.0, 40.0), scale, |_, _| div().flex().child(Segmented::new("size", "Tamaño", ["HH", "HHHH", "H"], Some(1))));
        let still = stage.shoot(&mut cx);
        let chosen = Rc::new(Cell::new(0));
        let shown = chosen.clone();
        let stage = page(&mut cx, (300.0, 40.0), scale, move |_, _| {
            div().flex().child(Segmented::new("size", "Tamaño", ["HH", "HHHH", "H"], Some(shown.get())))
        });
        chosen.set(2);
        stage.draw(&mut cx);
        stage.play(&mut cx, FRAME * 5);
        chosen.set(1);
        stage.draw(&mut cx);
        assert!(stage.settle(&mut cx) < Duration::from_millis(700));
        assert!(stage.shoot(&mut cx) == still, "at {scale}");
    }
}

/// Something to type stands on the line of the words beside it.
#[test]
fn codes_and_words_share_the_line_of_a_choice() {
    let mut cx = studio();
    for scale in SCALES {
        let stage = page(&mut cx, (200.0, 40.0), scale, |_, _| div().text_color(black()).child(Segmented::new("codes", "Prefijo", ["H", "H"], None).codes(1)));
        let image = stage.shoot(&mut cx);
        let feet = [[4.0, 4.0, 32.0, 28.0], [38.0, 4.0, 66.0, 28.0]].map(|area| extent(&image, area, scale, 200)[3]);
        assert_eq!(feet[0], feet[1], "at {scale}");
    }
}

// ---- The dialog ----

/// Tab stays in it, Enter does the main thing or the button it is on, Esc and a press outside close
/// it, and each time the keyboard goes back to what opened it.
#[test]
fn a_dialog_answers_the_keyboard() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    let ask = |cx: &mut TestAppContext| {
        stage.change(cx, |page, window, cx| page.question.open("Trabajo", window, cx));
        stage.settle(cx);
    };
    let is_open = |cx: &TestAppContext| stage.view.read_with(cx, |page, _| page.question.is_open());
    stage.tab_to(&mut cx, "Ayuda");
    ask(&mut cx);
    let mut order = Vec::new();
    for key in ["tab", "tab", "tab", "shift-tab"] {
        stage.keys(&mut cx, key);
        order.push(stage.focused_name(&mut cx));
    }
    assert_eq!(order, ["Borrar", "Cancelar", "Borrar", "Cancelar"]);
    // On «Cancelar», Enter cancels.
    stage.keys(&mut cx, "enter");
    stage.settle(&mut cx);
    assert_eq!((is_open(&cx), stage.done(&cx).len(), stage.focused_name(&mut cx).as_str()), (false, 0, "Ayuda"));

    ask(&mut cx);
    stage.keys(&mut cx, "enter");
    assert_eq!((is_open(&cx), stage.done(&cx)), (false, vec!["accepted"]));
    ask(&mut cx);
    stage.keys(&mut cx, "escape");
    assert!(!is_open(&cx));
    ask(&mut cx);
    stage.press(&mut cx, 500.0, 300.0);
    assert!(is_open(&cx), "a press on it closed it");
    stage.press(&mut cx, 40.0, 600.0);
    assert!(!is_open(&cx));
    assert_eq!((stage.done(&cx).len(), stage.focused_name(&mut cx).as_str()), (1, "Ayuda"));
}

/// Taller than the window, its title and its buttons stay and the rest scrolls.
#[test]
fn a_tall_dialog_scrolls_inside() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    stage.change(&mut cx, |page, window, cx| {
        page.long = true;
        page.question.open("Trabajo", window, cx);
    });
    stage.settle(&mut cx);
    let before = stage.shoot(&mut cx);
    save(&before, "controls-tall-dialog");
    let shade = |image: &RgbaImage, y: u32| image.get_pixel(500, y).0[0];
    // 36 from the edges of the window.
    assert!(shade(&before, 34) < 200 && shade(&before, 38) > 200 && shade(&before, 601) > 200 && shade(&before, 606) < 200);
    stage.wheel(&mut cx, (500.0, 300.0), ScrollDelta::Lines(point(0.0, -9.0)));
    stage.settle(&mut cx);
    let after = stage.shoot(&mut cx);
    let same = |[x, y, w, h]: [u32; 4]| image::imageops::crop_imm(&before, x, y, w, h).to_image() == image::imageops::crop_imm(&after, x, y, w, h).to_image();
    assert!(same([300, 38, 400, 50]) && same([300, 550, 400, 50]), "the title or the buttons moved");
    assert!(!same([300, 120, 400, 300]), "nothing scrolled");
}

// ---- What scrolls ----

impl<V: Render> Stage<V> {
    fn wheel(&self, cx: &mut TestAppContext, (x, y): (f32, f32), delta: ScrollDelta) {
        self.send(cx, PlatformInput::Scroll(ScrollEvent { position: at(x, y), delta, ..Default::default() }));
    }
}

const TURN: ScrollDelta = ScrollDelta::Lines(Point { x: 0.0, y: -3.0 });

/// An area with another one inside, at its top.
fn nested(cx: &mut TestAppContext) -> (Stage<super::Page>, ScrollHandle, ScrollHandle) {
    let (outer, inner) = (ScrollHandle::new(), ScrollHandle::new());
    let handles = (outer.clone(), inner.clone());
    let stage = page(cx, (300.0, 200.0), 1.0, move |_, _| {
        let inside = Scrolling::new("inner", &handles.1).h(px(100.0)).child(div().h(px(150.0)));
        div().flex().flex_col().child(Scrolling::new("outer", &handles.0).flex_1().child(inside).child(div().h(px(900.0))))
    });
    (stage, outer, inner)
}

fn top(handle: &ScrollHandle) -> f32 {
    -f32::from(handle.offset().y)
}

/// A wheel that counts lines glides to where GPUI would have jumped, turns add up, turning back is
/// felt at once, and the innermost area that can move is the only one that does.
#[test]
fn a_wheel_glides() {
    let mut cx = studio();
    let (stage, outer, inner) = nested(&mut cx);
    let low = (150.0, 150.0);
    stage.wheel(&mut cx, low, TURN);
    assert_eq!(top(&outer), 0.0, "it jumped");
    stage.play(&mut cx, FRAME * 4);
    let halfway = top(&outer);
    stage.settle(&mut cx);
    let one = top(&outer);
    assert!(0.0 < halfway && halfway < one, "{halfway} of {one}");
    // Two turns at once go twice as far, and one back undoes one.
    for _ in 0..2 {
        stage.wheel(&mut cx, low, TURN);
        stage.play(&mut cx, FRAME * 2);
    }
    stage.settle(&mut cx);
    assert!((top(&outer) - one * 3.0).abs() < 0.6);
    stage.wheel(&mut cx, low, TURN);
    stage.play(&mut cx, FRAME * 6);
    let before = top(&outer);
    stage.wheel(&mut cx, low, ScrollDelta::Lines(point(0.0, 3.0)));
    stage.play(&mut cx, FRAME * 12);
    assert!(top(&outer) < before);

    outer.set_offset(point(px(0.0), px(0.0)));
    stage.draw(&mut cx);
    stage.settle(&mut cx);
    assert_eq!(top(&outer), 0.0, "what the wheel wanted came back");
    // Over the inner one: it goes first, alone, and at its end the outer one follows.
    let high = (150.0, 50.0);
    stage.wheel(&mut cx, high, TURN);
    stage.settle(&mut cx);
    assert!(top(&inner) > 0.0 && top(&outer) == 0.0, "{} and {}", top(&inner), top(&outer));
    stage.wheel(&mut cx, high, TURN);
    stage.settle(&mut cx);
    stage.wheel(&mut cx, high, TURN);
    stage.settle(&mut cx);
    assert!(top(&inner) == 50.0 && top(&outer) > 0.0, "{} and {}", top(&inner), top(&outer));
}

/// A touchpad says every pixel, and every pixel is there at once.
#[test]
fn a_touchpad_is_left_as_it_is() {
    let mut cx = studio();
    let (stage, outer, _) = nested(&mut cx);
    stage.wheel(&mut cx, (150.0, 150.0), ScrollDelta::Pixels(at(0.0, -37.0)));
    assert_eq!(top(&outer), 37.0);
    stage.settle(&mut cx);
    assert_eq!(top(&outer), 37.0);
    // Without animations, neither does a wheel.
    cx.update(|cx| cx.set_reduce_motion(true));
    stage.wheel(&mut cx, (150.0, 150.0), TURN);
    assert!(top(&outer) > 37.0);
}

/// The bar comes with the first movement, is taken by its thumb, goes a page at a press beside it,
/// and goes away a moment later without leaving a timer.
#[test]
fn the_bar_scrolls_and_goes_away() {
    let mut cx = studio();
    let (stage, outer, _) = nested(&mut cx);
    cx.advance_clock(Duration::from_secs(3));
    stage.settle(&mut cx);
    let hidden = stage.shoot(&mut cx);
    let bar = |image: &RgbaImage| (150..200).any(|y| image.get_pixel(296, y).0[0] < 200) || (3..50).any(|y| image.get_pixel(296, y).0[0] < 200);
    assert!(!bar(&hidden), "it did not go away");
    stage.point_at(&mut cx, 100.0, 150.0);
    stage.settle(&mut cx);
    assert!(bar(&stage.shoot(&mut cx)));
    // By its thumb: to the end and beyond, however far the pointer goes sideways.
    stage.point_at(&mut cx, 294.0, 10.0);
    stage.settle(&mut cx);
    save(&stage.shoot(&mut cx), "bar-taken");
    stage.press(&mut cx, 294.0, 10.0);
    stage.point_at(&mut cx, 40.0, 500.0);
    assert_eq!(top(&outer), 800.0);
    stage.point_at(&mut cx, 294.0, 10.0);
    assert_eq!(top(&outer), 0.0);
    stage.let_go(&mut cx, 294.0, 10.0);
    stage.press(&mut cx, 294.0, 190.0);
    stage.let_go(&mut cx, 294.0, 190.0);
    stage.settle(&mut cx);
    assert!((top(&outer) - 160.0).abs() < 0.6, "a page is {}", top(&outer));
    stage.point_at(&mut cx, 100.0, 150.0);
    cx.advance_clock(Duration::from_secs(3));
    stage.settle(&mut cx);
    assert!(!bar(&stage.shoot(&mut cx)));
    cx.advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(!cx.run_frame(), "a frame at rest");
}

/// The two kinds of list glide with the wheel and follow their thumb like any area.
#[test]
fn lists_scroll_like_areas() {
    let mut cx = studio();
    let (rows, state) = (UniformListScrollHandle::new(), ListState::new(60, ListAlignment::Top, px(2000.0)));
    let (kept, held) = (rows.clone(), state.clone());
    let stage = page(&mut cx, (400.0, 200.0), 1.0, move |_, _| {
        let line = || div().h(px(20.0)).w_full();
        let even = uniform_list("even", 60, move |range, _, _| range.map(|_| line()).collect::<Vec<_>>());
        let uneven = gpui::list(state.clone(), move |_, _, _| line().into_any_element());
        let side = || div().w(px(200.0)).h_full().flex().flex_col();
        div()
            .flex()
            .child(side().child(Scrolling::rows("rows", &rows, even).flex_1()))
            .child(side().child(Scrolling::list("list", &state, uneven).flex_1()))
    });
    let tops = || {
        let even = kept.0.borrow().base_handle.offset().y;
        [even, held.scroll_px_offset_for_scrollbar().y].map(|y| -f32::from(y))
    };
    for (i, x) in [100.0, 300.0].into_iter().enumerate() {
        stage.wheel(&mut cx, (x, 100.0), TURN);
        assert_eq!(tops()[i], 0.0, "list {i} jumped");
        stage.play(&mut cx, FRAME * 4);
        let halfway = tops()[i];
        stage.settle(&mut cx);
        assert!(0.0 < halfway && halfway < tops()[i], "list {i}: {halfway} of {}", tops()[i]);
        let thumb = x + 94.0;
        stage.point_at(&mut cx, thumb, 30.0);
        stage.settle(&mut cx);
        stage.press(&mut cx, thumb, 30.0);
        stage.point_at(&mut cx, thumb, 600.0);
        stage.draw(&mut cx);
        assert_eq!(tops()[i], 1000.0, "list {i} did not follow its thumb");
        stage.let_go(&mut cx, thumb, 600.0);
        stage.settle(&mut cx);
        assert_eq!(tops()[i], 1000.0, "list {i} went back");
    }
}

// ---- What a page is laid out with ----

/// A message pushes the page down as it opens and gives the room back as it leaves. Long, it wraps.
#[test]
fn a_message_pushes_the_page() {
    let mut cx = studio();
    let shown = Rc::new(Cell::new(1.0));
    let (phase, long) = (shown.clone(), Rc::new(Cell::new(false)));
    let wraps = long.clone();
    let stage = page(&mut cx, (300.0, 200.0), 1.0, move |_, _| {
        let text = if wraps.get() { "Un mensaje que no cabe en una sola línea de esta ventana tan estrecha." } else { "Guardado" };
        div().child(InfoBar::new("news", Tone::Info, text, phase.get())).child(div().h(px(10.0)).bg(black()))
    });
    let edge = |cx: &mut TestAppContext, phase: f32, wrap: bool| {
        shown.set(phase);
        long.set(wrap);
        stage.draw(cx);
        stage.draw(cx);
        let image = stage.shoot(cx);
        (0..200).find(|y| image.get_pixel(299, *y).0 == [0, 0, 0, 255])
    };
    assert_eq!([0.0, 0.5, 1.0].map(|phase| edge(&mut cx, phase, false)), [Some(0), Some(24), Some(49)]);
    assert_eq!(edge(&mut cx, 1.0, true), Some(69));
}

/// Everything here arrives soon and then asks for nothing more.
#[test]
fn at_rest_no_control_asks_for_anything() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    let rests = |cx: &mut TestAppContext, what: &str| {
        assert!(stage.settle(cx) < Duration::from_millis(900), "{what} takes too long");
        cx.advance_clock(Duration::from_secs(5));
        stage.settle(cx);
        cx.advance_clock(Duration::from_secs(5));
        cx.run_until_parked();
        assert!(!cx.run_frame(), "{what}: a frame at rest");
    };
    rests(&mut cx, "the page");
    stage.point_at(&mut cx, MORE.0, MORE.1);
    stage.press(&mut cx, MORE.0, MORE.1);
    stage.let_go(&mut cx, MORE.0, MORE.1);
    rests(&mut cx, "its menu");
    stage.keys(&mut cx, "escape");
    rests(&mut cx, "a menu that left");
    stage.change(&mut cx, |page, window, cx| {
        page.news.show((Tone::Info, "Guardado"));
        page.question.open("Trabajo", window, cx);
        page.open = [false, true, true];
        page.on = [false, true];
        page.picked = [false, true];
        page.prefix = None;
        page.language = 2;
    });
    rests(&mut cx, "everything changing at once");
    stage.keys(&mut cx, "escape");
    rests(&mut cx, "a dialog that left");
    stage.point_at(&mut cx, EMPTY.0, EMPTY.1);
    rests(&mut cx, "the pointer away");
}

/// Without animations the first picture is the last.
#[test]
fn without_animations_controls_are_there_at_once() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    cx.advance_clock(Duration::from_secs(3));
    stage.settle(&mut cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    stage.change(&mut cx, |page, window, cx| {
        page.question.open("Trabajo", window, cx);
        page.open = [false, true, false];
        page.on = [false, true];
        page.prefix = Some(3);
    });
    // Its height is known once it has been drawn, and a page of its own size follows.
    stage.draw(&mut cx);
    let first = stage.shoot(&mut cx);
    stage.draw(&mut cx);
    stage.settle(&mut cx);
    assert!(stage.shoot(&mut cx) == first);
}

/// Narrator hears what each control is and how it stands.
#[test]
fn narrator_hears_every_control() {
    let mut cx = studio();
    let stage = open(&mut cx, 1.0);
    let heard = |cx: &mut TestAppContext, name: &str| {
        let told = stage.told(cx);
        let node = told.nodes.iter().map(|(_, node)| node).find(|node| node.label() == Some(name)).cloned();
        node.unwrap_or_else(|| panic!("«{name}» is not told"))
    };
    let node = heard(&mut cx, "Idioma");
    assert_eq!((node.role(), node.value(), node.is_expanded()), (Role::ComboBox, Some("Español"), Some(false)));
    assert_eq!(heard(&mut cx, "Prefijo").role(), Role::RadioGroup);
    let node = heard(&mut cx, ";");
    assert_eq!((node.role(), node.toggled(), node.position_in_set(), node.size_of_set()), (Role::RadioButton, Some(Toggled::True), Some(0), Some(5)));
    let node = heard(&mut cx, "tell");
    assert_eq!((node.role(), node.toggled()), (Role::Switch, Some(Toggled::False)));
    let node = heard(&mut cx, "Usar fechas");
    assert_eq!((node.role(), node.is_expanded()), (Role::Button, Some(false)));
    assert_eq!(heard(&mut cx, "Escribir").role(), Role::Heading);

    stage.change(&mut cx, |page, window, cx| {
        page.news.show((Tone::Error, "No se pudo guardar"));
        page.context.open_at(at(500.0, 100.0), window, cx);
    });
    stage.settle(&mut cx);
    assert_eq!(heard(&mut cx, "No se pudo guardar").role(), Role::Alert);
    let node = heard(&mut cx, "Favorita");
    assert_eq!((node.role(), node.toggled()), (Role::MenuItemCheckBox, Some(Toggled::True)));
    let node = heard(&mut cx, "Mover a otra carpeta");
    assert_eq!((node.role(), node.is_disabled()), (Role::MenuItem, true));
    stage.keys(&mut cx, "escape");
    stage.change(&mut cx, |page, window, cx| page.question.open("Trabajo", window, cx));
    stage.settle(&mut cx);
    assert_eq!(heard(&mut cx, "¿Borrar «Trabajo»?").role(), Role::Dialog);
}

// ---- Frame by frame ----

/// Every entrance and every exit, a frame every 24 ms, side by side. With `SHOTS`, to be looked at.
#[test]
fn films_of_the_controls() {
    let mut cx = studio();
    for (name, palette) in themes().into_iter().filter(|(name, _)| ["light", "dark", "contrast"].contains(name)) {
        cx.update(|cx| put_on(palette, cx));
        let stage = open(&mut cx, 1.5);
        cx.advance_clock(Duration::from_secs(3));
        stage.settle(&mut cx);
        let film = |cx: &mut TestAppContext, what: &str, [x, y, w, h]: [u32; 4], frames: u32, columns: u32| {
            let mut strip = RgbaImage::new((w + 4) * columns, (h + 4) * frames.div_ceil(columns));
            for i in 0..frames {
                let image = image::imageops::crop_imm(&stage.shoot(cx), x, y, w, h).to_image();
                image::imageops::replace(&mut strip, &image, i64::from(i % columns * (w + 4)), i64::from(i / columns * (h + 4)));
                stage.play(cx, FRAME * 3);
            }
            save(&strip, &format!("film-{name}-{what}"));
            stage.settle(cx);
        };
        let menu = [1090, 80, 390, 400];
        stage.change(&mut cx, |page, window, cx| page.context.open_at(at(740.0, 72.0), window, cx));
        film(&mut cx, "menu-in", menu, 8, 4);
        stage.keys(&mut cx, "escape");
        film(&mut cx, "menu-out", menu, 4, 4);
        let dialog = [350, 300, 800, 380];
        stage.change(&mut cx, |page, window, cx| page.question.open("Trabajo", window, cx));
        film(&mut cx, "dialog-in", dialog, 8, 2);
        stage.keys(&mut cx, "escape");
        film(&mut cx, "dialog-out", dialog, 4, 2);
        let card = [30, 300, 710, 320];
        stage.change(&mut cx, |page, _, _| {
            page.prefix = Some(4);
            page.on = [false, true];
            page.picked = [false, true];
        });
        film(&mut cx, "choices", card, 10, 2);
        let topics = [760, 150, 720, 330];
        stage.change(&mut cx, |page, _, _| page.open = [false, true, false]);
        film(&mut cx, "topics", topics, 10, 2);
        let head = [0, 0, 800, 220];
        stage.change(&mut cx, |page, _, _| page.news.show((Tone::Info, "Se importaron 12 expansiones")));
        film(&mut cx, "message-in", head, 8, 2);
        stage.change(&mut cx, |page, _, _| page.news.hide());
        film(&mut cx, "message-out", head, 6, 2);
    }
}

/// What is open from the keyboard: the drop-down on its choice, the ring round a segment, a card,
/// a menu longer than its room with what stays under it, and the list of a dialog.
#[test]
fn what_the_keyboard_opens() {
    let mut cx = studio();
    for (name, palette) in themes().into_iter().filter(|(name, _)| ["light", "dark", "contrast"].contains(name)) {
        cx.update(|cx| put_on(palette, cx));
        let stage = open(&mut cx, 1.5);
        for control in ["Idioma", "Prefijo", "Ayuda"] {
            stage.tab_to(&mut cx, control);
            if control != "Prefijo" {
                stage.keys(&mut cx, "enter");
            }
            stage.settle(&mut cx);
            save(&stage.shoot(&mut cx), &format!("keyboard-{name}-{control}"));
            stage.keys(&mut cx, "escape");
            stage.settle(&mut cx);
        }
        let glide = Glide::default();
        let stage = Stage::open(&mut cx, (560.0, 320.0), 1.5, move |_, cx| Long(Popup::new(cx), glide));
        let popup = stage.view.read_with(&cx, |long, _| long.0.clone());
        stage.keys(&mut cx, "tab");
        stage.with(&mut cx, |window, cx| popup.open_at(at(16.0, 16.0), window, cx));
        stage.draw(&mut cx);
        stage.keys(&mut cx, "down down down down down down down");
        stage.settle(&mut cx);
        let lit = |cx: &TestAppContext| popup.0.read_with(cx, |state, _| state.lines.lit());
        assert_eq!(lit(&cx), Some(7));
        let image = stage.shoot(&mut cx);
        save(&image, &format!("keyboard-{name}-long"));
        stage.keys(&mut cx, "end");
        stage.settle(&mut cx);
        assert_eq!(lit(&cx), Some(20), "the pinned line is the last");
    }
}

/// A menu of twenty folders with one more thing to do, beside the lines of a list.
struct Long(Popup, Glide);

impl Render for Long {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let menu = self.0.menu(Place::below().width(px(240.0)), window, cx, |menu, _, _| {
            let folders = (0..20).map(|i| Item::new(format!("Carpeta {}", i + 1)).icon(glyph::FOLDER).detail(format!("{i}")));
            menu.items(folders).scrolling(px(200.0)).separator().item(Item::new("Nueva carpeta").icon(glyph::ADD))
        });
        self.1.set_keyed(Some(1));
        let lines = ["Trabajo", "Clientes de siempre, con un nombre que no cabe", "Sin carpeta"].into_iter().enumerate().map(|(i, name)| {
            let item = Item::new(name).checked(i != 2).detail(format!("{}", i * 7)).disabled(i == 2);
            Line::new(name, item, &self.1, i).tabbed().lit(i == 1)
        });
        let list = self.1.under(Look::controls(&p), div().flex().flex_col().children(lines));
        let narrow = Segmented::new("narrow", "Forma", ["Una palabra", "Unas cuantas palabras", "Otra"], Some(1));
        let page = column().absolute().top(px(16.0)).left(px(290.0)).w(px(240.0)).gap(SECTION_GAP).child(list).child(narrow).child(
            Select::new("off", "Idioma", LANGUAGES, Some(1)).disabled(true),
        );
        Face::BODY.on(div().size_full().relative().bg(p.window).text_color(p.text).child(page).children(menu), cx)
    }
}
