//! Creating or editing one expansion: what is typed, what appears, and a name for it. The page is
//! the app's own two questions; what matters here is how it feels to write in.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, Window, accesskit::Role, actions, div,
    prelude::*, px,
};
use khipu_i18n::Lang;

use crate::demo::{Body, Expansion};
use crate::field::{Changed, Field};
use crate::glide::{Glide, Look};
use crate::main_view::{GUTTER, boxed, reachable, say};
use crate::palette::{Palette, mix};
use crate::row;
use crate::type_scale::{BODY, CAPTION, CODE, STRONG, TITLE, icon};

actions!(editor, [Save, Leave]);

pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-s", Save, Some("Editor")),
        KeyBinding::new("escape", Leave, Some("Editor")),
        KeyBinding::new("tab", crate::main_view::Tab, Some("Editor")),
        KeyBinding::new("shift-tab", crate::main_view::BackTab, Some("Editor")),
    ]);
}

pub enum Left {
    Cancelled,
    Saved(Box<Expansion>),
}

pub struct Editor {
    start: Option<Expansion>,
    lang: Lang,
    palette: Palette,
    trigger: Entity<Field>,
    text: Entity<Field>,
    name: Entity<Field>,
    glide: Glide,
}

impl EventEmitter<Left> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.trigger.focus_handle(cx)
    }
}

impl Editor {
    pub fn new(start: Option<Expansion>, lang: Lang, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let trigger_label = say(lang, "Activador", "Trigger", "Trigger", "ट्रिगर");
        let text_label = say(lang, "Texto", "Text", "Teksto", "टेक्स्ट");
        let name_label = say(lang, "Nombre", "Name", "Pangalan", "नाम");
        let trigger = cx.new(|cx| Field::new(trigger_label, ";", false, CODE, palette, window, cx));
        let text = cx.new(|cx| Field::new(text_label, "", true, BODY, palette, window, cx));
        let name = cx.new(|cx| Field::new(name_label, "", false, BODY, palette, window, cx));
        if let Some(e) = &start {
            trigger.update(cx, |f, cx| f.set_text(&e.trigger, cx));
            name.update(cx, |f, cx| f.set_text(e.name.as_deref().unwrap_or_default(), cx));
            if let Body::Text(t) = &e.body {
                text.update(cx, |f, cx| f.set_text(t, cx));
            }
        }
        for field in [&trigger, &text, &name] {
            cx.subscribe(field, |_, _, _: &Changed, cx| cx.notify()).detach();
        }
        // A date has no text to write.
        let first = match &start {
            Some(Expansion { body: Body::Text(_), .. }) => &text,
            _ => &trigger,
        };
        window.focus(&first.focus_handle(cx), cx);
        Self { start, lang, palette, trigger, text, name, glide: Glide::default() }
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        for field in [&self.trigger, &self.text, &self.name] {
            field.update(cx, |f, cx| f.set_palette(palette, cx));
        }
        cx.notify();
    }

    fn date(&self) -> Option<&str> {
        match &self.start.as_ref()?.body {
            Body::Date(format) => Some(format),
            Body::Text(_) => None,
        }
    }

    fn ready(&self, cx: &App) -> bool {
        self.trigger.read(cx).text().chars().any(|c| !c.is_whitespace() && c != ';')
            && (self.date().is_some() || !self.text.read(cx).text().trim().is_empty())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let name = self.name.read(cx).text().trim().to_owned();
        let body = match self.date() {
            Some(format) => Body::Date(format.to_owned()),
            None => Body::Text(self.text.read(cx).text().to_owned()),
        };
        let start = self.start.as_ref();
        cx.emit(Left::Saved(Box::new(Expansion {
            trigger: self.trigger.read(cx).text().trim().to_owned().into(),
            name: (!name.is_empty()).then(|| name.into()),
            body,
            folder: start.and_then(|e| e.folder.clone()),
            favorite: start.is_some_and(|e| e.favorite),
            off: start.is_some_and(|e| e.off),
        })));
    }

    fn question(&self, words: &'static str, window: &Window) -> impl IntoElement + use<> {
        STRONG.line(24.0, window).child(words)
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, lang, s) = (self.palette, self.lang, self.lang.strings());
        let title = if self.start.is_some() { s.edit_title_existing } else { s.edit_title_new };
        let ready = self.ready(cx);
        let on = |field: &Entity<Field>, window: &Window, cx: &App| field.focus_handle(cx).is_focused(window);
        let one_line = |field: &Entity<Field>, wide: f32, window: &Window, cx: &App| {
            boxed(on(field, window, cx), &p)
                .w(px(wide))
                .h(px(36.0))
                .px(px(11.0))
                .flex()
                .items_center()
                .child(div().w_full().h(px(20.0)).child(field.clone()))
        };
        let (fill, ink) = if ready { (p.accent, p.on_accent) } else { (p.hover, p.disabled) };
        let look = Look { wash: p.selected_hover, radius: 4.0, hairline: None, ring: p.ring() };
        let head = div()
            .relative()
            .h(px(34.0))
            .flex()
            .items_center()
            .child(div().absolute().inset_0().flex().justify_center().child(TITLE.line(34.0, window).child(title)))
            .child(
                div()
                    .id("back")
                    .role(Role::Button)
                    .aria_label(s.back)
                    .relative()
                    .size(px(32.0))
                    .flex()
                    .justify_center()
                    .cursor_pointer()
                    .child(self.glide.target(0))
                    .map(|el| reachable(el, 0.0, &p))
                    .child(icon(16.0).line(32.0, window).child("\u{E72B}"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Left::Cancelled))),
            );
        div()
            .key_context("Editor")
            .on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)))
            .on_action(cx.listener(|_, _: &Leave, _, cx| cx.emit(Left::Cancelled)))
            .size_full()
            .px(px(GUTTER))
            .py(px(20.0))
            .flex()
            .flex_col()
            .items_center()
            .child(div().w_full().child(self.glide.under(look, head)))
            .child(
                div()
                    .w_full()
                    .max_w(px(720.0))
                    .flex_1()
                    .min_h_0()
                    .pt(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(self.question(say(lang, "¿Qué vas a escribir?", "What will you type?", "Ano ang ita-type mo?", "आप क्या लिखेंगे?"), window))
                    .child(one_line(&self.trigger, 260.0, window, cx))
                    .child(div().h(px(12.0)))
                    .child(self.question(
                        say(lang, "¿Qué quieres que aparezca?", "What should appear?", "Ano ang dapat lumabas?", "क्या दिखना चाहिए?"),
                        window,
                    ))
                    .map(|el| match self.date() {
                        Some(format) => el.child(
                            div().h(px(28.0)).flex().child(
                                div().rounded_full().bg(p.pill()).px(px(12.0)).text_color(p.accent).child(
                                    BODY.line(28.0, window).child(row::date(format, lang)),
                                ),
                            ),
                        ),
                        None => el.child(
                            boxed(on(&self.text, window, cx), &p)
                                .w_full()
                                .flex_1()
                                .min_h(px(120.0))
                                .max_h(px(260.0))
                                .px(px(11.0))
                                .py(px(8.0))
                                .child(self.text.clone()),
                        ),
                    })
                    .child(div().h(px(12.0)))
                    .child(CAPTION.line(20.0, window).text_color(p.secondary).child(say(lang, "Nombre", "Name", "Pangalan", "नाम")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(one_line(&self.name, 260.0, window, cx))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id("save")
                                    .role(Role::Button)
                                    .aria_label(s.save)
                                    .h(px(32.0))
                                    .px(px(20.0))
                                    .when(ready, |el| reachable(el, 20.0, &p))
                                    .rounded(px(4.0))
                                    .bg(fill)
                                    .text_color(ink)
                                    .child(BODY.line(32.0, window).child(s.save))
                                    .when(ready, |el| {
                                        el.cursor_pointer()
                                            .hover(|el| el.bg(mix(p.accent, p.window, 0.10)))
                                            .active(|el| el.bg(mix(p.accent, p.window, 0.20)))
                                            .on_click(cx.listener(|this, _, _, cx| this.save(cx)))
                                    }),
                            ),
                    ),
            )
    }
}
