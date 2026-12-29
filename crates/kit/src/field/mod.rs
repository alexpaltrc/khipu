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

//! Where text is written: a line or several, with pills in it.
//!
//! - [`Editor`]: what is written and everything done to it. The view keeps one for each field and
//!   listens to its [`FieldEvent`]s.
//! - [`TextField`]: the box it is drawn in, of one line or of several, made anew with every frame.
//! - [`Pill`]: a stretch of the text that is one thing, shown as a chip: a question, a date.
//!
//! A text too long to be put in is turned away whole, and the field says so ([`LONGEST_TEXT`]).
//!
//! `draft` is the text and its undo, `lines` where each letter is, `editor` what the keys and the
//! pointer do, `element` how it is painted. Nothing that is written, copied or pasted here is ever
//! printed or logged.

mod caret;
mod draft;
mod editor;
mod element;
mod ime;
mod lines;
mod lit;
mod refusal;

#[cfg(test)]
mod tests;

use gpui::{
    AccessibleAction, AnyElement, App, CursorStyle, Entity, EntityId, IntoElement, MouseButton, Role, ScrollHandle, SharedString, View, Window, deferred,
    div, prelude::*, px,
};

pub use draft::Pill;
pub(crate) use editor::bind;
pub use editor::{Copy, Cut, Editor, FieldEvent, Paste, Redo, SelectAll, Undo};
pub use lit::Lit;
pub use refusal::{LONGEST_TEXT, TooLong};

use crate::ground::on;
use crate::icon::Icon;
use crate::label::{Face, Ink, Label};
use crate::metrics::{GAP, RADIUS, WIDE, control_height};
use crate::scroll::{Scroll, rail};
use crate::theme::{Theme, faint, mix};
use crate::voice;
use element::Letters;
pub(crate) use element::paint_chip;
pub(crate) use lines::CHIP_GAP;
use lines::CHIP_PAD;

/// The box of a field. Its accent line says where the keyboard is, so it has no ring.
#[derive(IntoElement)]
pub struct TextField {
    editor: Entity<Editor>,
    name: SharedString,
    placeholder: SharedString,
    error: Option<SharedString>,
    face: Face,
    quiet: bool,
    bare: bool,
    rows: (usize, usize),
    page: Option<ScrollHandle>,
    leading: Option<Icon>,
    before: Vec<AnyElement>,
    trailing: Option<AnyElement>,
    lit: Option<Lit>,
}

impl TextField {
    /// `name` is what Narrator calls it.
    pub fn new(editor: &Entity<Editor>, name: impl Into<SharedString>) -> Self {
        Self {
            editor: editor.clone(),
            name: name.into(),
            placeholder: SharedString::default(),
            error: None,
            face: Face::BODY,
            quiet: false,
            bare: false,
            rows: (1, usize::MAX),
            page: None,
            leading: None,
            before: Vec::new(),
            trailing: None,
            lit: None,
        }
    }

    /// What it says while it is empty.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn face(mut self, face: Face) -> Self {
        self.face = face;
        self
    }

    /// For a trigger, or any text where every sign counts.
    pub fn code(self) -> Self {
        self.face(Face::CODE)
    }

    /// Something is wrong with what is written. The box turns red and Narrator reads what; showing it
    /// is up to the owner.
    pub fn error(mut self, error: Option<SharedString>) -> Self {
        self.error = error;
        self
    }

    /// No box until the pointer or the keyboard is on it.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// Never a box, nor the room of one: only the words, on something that is their box. For one line.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// How tall one of several lines is: as many rows as it has, but no fewer than `least`, and past
    /// `most` it scrolls.
    pub fn rows(mut self, least: usize, most: usize) -> Self {
        self.rows = (least.max(1), most.max(least).max(1));
        self
    }

    /// The page it is on, which scrolls for the caret to stay in sight while the field grows.
    pub fn on_page(mut self, page: &ScrollHandle) -> Self {
        self.page = Some(page.clone());
        self
    }

    /// The line that is lit in the list this field filters, for Narrator to follow the arrows while
    /// the keyboard stays here.
    pub fn lit(mut self, line: Option<Lit>) -> Self {
        self.lit = line;
        self
    }

    pub fn leading(mut self, icon: Icon) -> Self {
        self.leading = Some(icon);
        self
    }

    /// Inside the box and ahead of what is written, such as what already narrows a search.
    pub fn before<E: IntoElement>(mut self, elements: impl IntoIterator<Item = E>) -> Self {
        self.before.extend(elements.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// At the end of the box, such as a button that empties it.
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }
}

impl View for TextField {
    fn entity_id(&self) -> Option<EntityId> {
        Some(self.editor.entity_id())
    }

    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = Theme::of(cx).palette;
        let face = self.face;
        let editor = self.editor;
        let (hover, lit, flying, told, refusal) = editor.update(cx, |field, cx| {
            field.wear(face, self.page);
            let (hover, lit) = field.melt(window, cx);
            (hover, lit, field.flying(window, cx), self.lit.filter(|line| field.leads(line)), field.refusal.layer(window, cx))
        });
        let field = editor.read(cx);
        let (several, focus, reel) = (field.several, field.focus.clone().tab_stop(true), field.reel.clone());
        let context = format!("Field{}{}", if several { " lines" } else { "" }, if field.is_carrying() { " carrying" } else { "" });
        let cursor = if field.over.is_shown() { CursorStyle::PointingHand } else { CursorStyle::IBeam };
        let invalid = self.error.is_some();
        // A line nobody is writing in says that it goes on.
        let resting = (!several && !field.is_held(window) && field.pills().is_empty()).then(|| SharedString::from(field.text()));
        let words = match resting.clone().filter(|text| !text.is_empty()) {
            Some(text) => Some(Label::new(text).silent().ink(Ink::Text)),
            None if field.text().is_empty() => Some(Label::new(self.placeholder.clone()).silent().ink(Ink::Tertiary)),
            None => None,
        };
        // Put together only while something is there to read it.
        let spoken = window.is_a11y_active().then(|| field.draft.spoken());

        // In a contrast theme all of it changes under the pointer, and not while it is written in.
        let over = p.contrast && !self.bare && hover >= 0.5 && lit < 0.5;
        let focused = p.accent_fill;
        on(over, || {
            let p = Theme::of(cx).palette;
            let shown = match () {
                () if self.bare => 0.0,
                () if self.quiet && p.contrast => hover.max(lit).round(),
                () if self.quiet => hover.max(lit),
                () => 1.0,
            };
            let fill = if p.contrast { p.paper } else { mix(p.paper, p.control_hover, hover * (1.0 - lit)) };
            let edge = match () {
                () if invalid => p.danger,
                () if p.contrast => p.text,
                () => p.line_strong,
            };
            let line = if invalid { p.danger } else { p.accent_fill };
            let layer = || div().absolute().inset_0().rounded(RADIUS);
            let surface = layer().bg(fill.opacity(shown)).border_1().border_color(edge.opacity(shown));
            // Whole rows are seen, and nothing else would say that there are more.
            let bar = several.then(|| rail(("bar", editor.entity_id()), Scroll::Text(reel), true, window, cx));
            let (wheel, bar) = bar.unzip();
            // In a contrast theme focus is the whole edge, and so is an error. There or not, and never halfway.
            let outline = (p.contrast && !self.bare && (invalid || lit >= 0.5)).then(|| layer().border_2().border_color(if lit >= 0.5 { focused } else { p.text }));
            // Its foot is what says that it can be written in.
            let foot = (!p.contrast && !invalid && shown > 0.0).then(|| layer().border_b_1().border_color(p.stroke.opacity(shown)));
            let underline = (!self.bare && !p.contrast && lit > 0.0).then(|| layer().border_b_2().border_color(line.opacity(lit)));

            let room = div()
                .relative()
                .flex_1()
                .min_w_0()
                .children(words.map(|words| div().absolute().inset_0().child(words.face(face).truncate())))
                .child(Letters {
                    editor: editor.clone(),
                    rows: if several { self.rows } else { (1, 1) },
                    letters: resting.is_none(),
                    behind: (!several && !p.contrast && resting.is_none()).then(|| fill.opacity(shown)),
                })
                .children(flying.map(|(words, chip, lift)| {
                    let wash = if p.contrast { p.paper } else { mix(p.paper, p.accent, p.pill().a) };
                    deferred(
                        div()
                            .absolute()
                            .left(chip.left())
                            .top(chip.top())
                            .w(chip.size.width)
                            .h(chip.size.height)
                            .flex()
                            .items_center()
                            .px(CHIP_PAD)
                            .rounded_full()
                            .bg(wash)
                            .when(p.contrast, |el| el.border_2().px(CHIP_PAD - px(2.0)).border_color(p.accent))
                            .shadow(faint(p.popup_shadow(), lift))
                            .child(Label::new(words).silent().face(face).ink(Ink::Accent)),
                    )
                    .with_priority(1)
                }));

            let pad = (control_height(cx) - window.pixel_snap(face.line_height(cx))) / 2.0;
            div()
                .id("field")
                .relative()
                .w_full()
                .flex()
                .gap(GAP)
                .pl(if self.bare { px(0.0) } else { WIDE })
                // A button at the end is the end of the box.
                .pr(if self.bare || self.trailing.is_some() { px(0.0) } else { WIDE })
                .map(|el| if several { el.py(pad) } else { el.items_center().h(control_height(cx)) })
                .children(wheel)
                .child(surface.on_scroll(window.listener_for(&editor, Editor::scroll_by)))
                .children(self.leading.map(|icon| icon.ink(Ink::Secondary)))
                .children(self.before)
                .child(room)
                .children(self.trailing)
                .children(outline)
                .children(foot)
                .children(underline)
                .children(bar)
                .children(told)
                .child(refusal)
                .cursor(cursor)
                .role(if several { Role::MultilineTextInput } else { Role::TextInput })
                .aria_label(self.name)
                .when_some(spoken, |el, spoken| el.aria_value(spoken))
                .when(!self.placeholder.is_empty(), |el| el.aria_placeholder(self.placeholder))
                .when_some(self.error.or(voice::explained(cx)), |el, about| el.aria_description(about))
                .a11y_synthetic_children(move |node| {
                    let node = node.parent_node();
                    if invalid {
                        node.set_invalid(gpui::accesskit::Invalid::True);
                    }
                })
                .track_focus(&focus)
                    .key_context(context.as_str())
                    .on_hover(window.listener_for(&editor, |field, over: &bool, _, cx| field.point_at(*over, cx)))
                    .on_mouse_down(MouseButton::Left, window.listener_for(&editor, Editor::press))
                    .on_mouse_down(MouseButton::Right, window.listener_for(&editor, Editor::press_right))
                    .on_mouse_up(MouseButton::Right, window.listener_for(&editor, |field, event, _, cx| field.let_go_right(event, cx)))
                    .on_mouse_move(window.listener_for(&editor, Editor::pass_over))
                    .on_action(window.listener_for(&editor, Editor::go))
                    .on_action(window.listener_for(&editor, Editor::erase))
                    .on_action(window.listener_for(&editor, Editor::enter))
                    .on_action(window.listener_for(&editor, |field, _: &Cut, window, cx| field.cut(window, cx)))
                    .on_action(window.listener_for(&editor, |field, _: &Copy, _, cx| field.copy(cx)))
                    .on_action(window.listener_for(&editor, |field, _: &Paste, window, cx| field.paste(window, cx)))
                    .on_action(window.listener_for(&editor, |field, _: &Undo, window, cx| field.undo(window, cx)))
                    .on_action(window.listener_for(&editor, |field, _: &Redo, window, cx| field.redo(window, cx)))
                    .on_action(window.listener_for(&editor, |field, _: &SelectAll, window, cx| field.select_all(window, cx)))
                    .on_action(window.listener_for(&editor, |field, _: &editor::OpenMenu, window, cx| field.open_menu(window, cx)))
                    .on_action(window.listener_for(&editor, |field, _: &editor::PutBack, _, cx| field.put_back(cx)))
                    .on_a11y_action(AccessibleAction::SetValue, {
                        let editor = editor.clone();
                        move |data, window, cx| {
                            if let Some(gpui::accesskit::ActionData::Value(text)) = data {
                                editor.update(cx, |field, cx| field.dictate(text, window, cx));
                            }
                        }
                    })
        })
    }
}
