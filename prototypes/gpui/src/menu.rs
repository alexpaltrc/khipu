//! The menus: what is in them and how they are drawn. Which one is open, and what choosing from it
//! does, is the window's business (`main_view.rs`).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, BoxShadow, SharedString, Window, accesskit::Role, div, point, prelude::*, px,
};

use crate::glide::{Glide, Look};
use crate::palette::Palette;
use crate::type_scale::{BODY, CAPTION, icon};

#[derive(Clone)]
pub struct Item<A> {
    pub glyph: &'static str,
    pub label: SharedString,
    pub tail: SharedString,
    pub act: A,
    pub enabled: bool,
    pub danger: bool,
    pub checked: bool,
    /// The glyph in the accent: a favourite that is one.
    pub lit: bool,
}

impl<A> Item<A> {
    pub fn new(glyph: &'static str, label: impl Into<SharedString>, act: A) -> Self {
        Self {
            glyph,
            label: label.into(),
            tail: SharedString::default(),
            act,
            enabled: true,
            danger: false,
            checked: false,
            lit: false,
        }
    }

    pub fn tail(mut self, tail: impl Into<SharedString>) -> Self {
        self.tail = tail.into();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }
}

pub enum Entry<A> {
    Item(Item<A>),
    /// Two side by side.
    Pair(Item<A>, Item<A>),
    Rule,
}

pub type Choose<A> = Rc<dyn Fn(A, &mut Window, &mut App)>;

/// Everything that can be chosen, in the order the keyboard goes through it.
pub fn choices<A: Clone>(entries: &[Entry<A>]) -> Vec<Item<A>> {
    entries
        .iter()
        .flat_map(|entry| match entry {
            Entry::Item(item) => vec![item.clone()],
            Entry::Pair(a, b) => vec![a.clone(), b.clone()],
            Entry::Rule => vec![],
        })
        .collect()
}

fn arrival() -> Animation {
    Animation::new(Duration::from_millis(160)).with_easing(gpui::ease_out_quint())
}

/// The menu as a panel. `glide` is its own highlight; `key` in it is a place in [`choices`].
pub fn panel<A: Clone + 'static>(
    entries: &[Entry<A>],
    glide: &Glide,
    choose: Choose<A>,
    p: &Palette,
    window: &Window,
) -> impl IntoElement + use<A> {
    let mut next = 0;
    let mut key = || {
        next += 1;
        next - 1
    };
    let rows: Vec<AnyElement> = entries
        .iter()
        .map(|entry| match entry {
            Entry::Item(item) => line(item, key(), glide, &choose, p, window).into_any_element(),
            Entry::Pair(a, b) => div()
                .flex()
                .gap(px(4.0))
                .child(half(a, key(), glide, &choose, p, window))
                .child(half(b, key(), glide, &choose, p, window))
                .into_any_element(),
            Entry::Rule => div().h(px(9.0)).px(px(2.0)).pt(px(4.0)).child(div().h(px(1.0)).bg(p.hairline)).into_any_element(),
        })
        .collect();
    let look = Look { wash: p.selected_hover, radius: 4.0, hairline: None, ring: p.ring() };
    let shadow = BoxShadow {
        color: gpui::black().opacity(if p.light { 0.16 } else { 0.40 }),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(8.0),
        spread_radius: px(0.0),
        inset: false,
    };
    div()
        .id("menu")
        .role(Role::Menu)
        .occlude()
        .w(px(240.0))
        .p(px(4.0))
        .rounded(px(8.0))
        .bg(p.card)
        .border_1()
        .border_color(p.hairline)
        .when(!p.contrast, |el| el.shadow(vec![shadow]))
        .child(
            div().child(glide.under(look, div().flex().flex_col().children(rows))).with_animation("fill", arrival(), |el, t| {
                el.opacity(((t - 0.4) / 0.6).max(0.0))
            }),
        )
        // The panel is solid before its words arrive: nothing of the page is read through it.
        .with_animation("arrive", arrival(), |el, t| el.opacity((t * 2.0).min(1.0)).mt(px(-6.0 * (1.0 - t))))
}

fn line<A: Clone + 'static>(
    item: &Item<A>,
    key: usize,
    glide: &Glide,
    choose: &Choose<A>,
    p: &Palette,
    window: &Window,
) -> impl IntoElement + use<A> {
    let ink = if !item.enabled { p.disabled } else if item.danger { p.danger } else { p.text };
    let tail = if item.enabled { p.tertiary } else { p.disabled };
    div()
        .id(key)
        .role(Role::MenuItem)
        .aria_label(item.label.clone())
        .relative()
        .h(px(32.0))
        .px(px(10.0))
        .flex()
        .text_color(ink)
        .when(item.enabled, |el| el.child(glide.target(key)))
        .child(icon(16.0).line(32.0, window).w(px(28.0)).when(item.lit, |el| el.text_color(p.accent)).child(item.glyph))
        .child(BODY.line(32.0, window).flex_1().min_w_0().overflow_hidden().text_ellipsis().child(item.label.clone()))
        .when(!item.tail.is_empty(), |el| {
            el.child(CAPTION.beside(BODY, 32.0, window).pl(px(12.0)).text_color(tail).child(item.tail.clone()))
        })
        .when(item.checked, |el| el.child(icon(14.0).line(32.0, window).pl(px(10.0)).text_color(p.accent).child("\u{E73E}")))
        .when(item.enabled, |el| {
            let (choose, act) = (choose.clone(), item.act.clone());
            el.cursor_pointer().on_click(move |_, window, cx| choose(act.clone(), window, cx))
        })
}

fn half<A: Clone + 'static>(
    item: &Item<A>,
    key: usize,
    glide: &Glide,
    choose: &Choose<A>,
    p: &Palette,
    window: &Window,
) -> impl IntoElement + use<A> {
    let (choose, act) = (choose.clone(), item.act.clone());
    div()
        .id(key)
        .role(Role::MenuItem)
        .aria_label(item.label.clone())
        .relative()
        .flex_1()
        .h(px(32.0))
        .flex()
        .justify_center()
        .gap(px(8.0))
        .text_color(p.text)
        .cursor_pointer()
        .child(glide.target(key))
        .child(icon(16.0).line(32.0, window).when(item.lit, |el| el.text_color(p.accent)).child(item.glyph))
        .child(BODY.line(32.0, window).child(item.label.clone()))
        .on_click(move |_, window, cx| choose(act.clone(), window, cx))
}

/// The words that appear beside something the pointer rests on.
pub struct Tip {
    text: SharedString,
    palette: Palette,
}

impl Tip {
    pub fn on(text: impl Into<SharedString>, palette: Palette) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
        let text = text.into();
        move |_, cx| cx.new(|_| Tip { text: text.clone(), palette }).into()
    }
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let p = &self.palette;
        let shadow = BoxShadow {
            color: gpui::black().opacity(if p.light { 0.14 } else { 0.36 }),
            offset: point(px(0.0), px(3.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            inset: false,
        };
        div()
            .px(px(9.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(p.card)
            .border_1()
            .border_color(p.hairline)
            .when(!p.contrast, |el| el.shadow(vec![shadow]))
            .text_color(p.text)
            .child(CAPTION.line(20.0, window).child(self.text.clone()))
    }
}
