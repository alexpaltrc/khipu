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

//! Every shortcut of the window, in one table: what it does, its keys and where it counts.
//!
//! A screen answers the action and never spells a key; menus, tips and Consejos print it from the
//! table with [`khipu_kit::keys::shortcut`], in the names [`speak`] gave the keys. So a tip, a menu
//! and the guide cannot disagree about which keys do what.
//!
//! Nothing here takes a key that Windows or a text field already means something by: no Alt+Tab,
//! Alt+F4, Win+anything, Ctrl+A, Home or End. The bare keys count in the list only, and only while
//! no text field has the keyboard, so a word typed in the search can never delete an expansion.
//!
//! **Not here:** the keys of the kit's own controls, and the shortcut that opens the launcher from
//! any program (`crate::hotkey`).

use gpui::{App, KeyBinding, actions};
use khipu_kit::keys::KeyNames;

use crate::i18n::Lang;

actions!(
    khipu,
    [
        /// A new expansion, in the folder being looked at.
        New,
        /// To the search, with what is in it selected.
        Find,
        /// Rename the folder being looked at.
        Rename,
        /// Delete what is ticked. Nothing asks first: Ctrl+Z takes it back.
        Delete,
        Undo,
        Redo,
        /// Open the chosen expansion.
        Open,
        /// A new expansion from the text that was copied.
        Paste,
        /// Move the choice through the list: in the grid, up and down go a whole line.
        Up,
        Down,
        Left,
        Right,
        Save,
        /// Out of the screen. What is open over it answers Esc first, by itself.
        Back,
    ]
);

/// The list, with the keyboard anywhere but in a text field.
/// `Guide` is a page that only prints them: a key is written as it is bound where it is asked for.
const LIST: Option<&str> = Some("(Library || Guide) && !Field");

pub fn bind(cx: &mut App) {
    khipu_kit::keys::bind(cx);
    cx.bind_keys(table());
}

/// The first binding of an action is the one that is printed. Ctrl+L as in every address bar of
/// Windows; Ctrl+F because it is the one people try first.
fn table() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-n", New, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-l", Find, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("escape", Back, None),
        KeyBinding::new("ctrl-z", Undo, LIST),
        KeyBinding::new("ctrl-y", Redo, LIST),
        KeyBinding::new("ctrl-v", Paste, LIST),
        KeyBinding::new("f2", Rename, LIST),
        KeyBinding::new("delete", Delete, LIST),
        KeyBinding::new("enter", Open, LIST),
        KeyBinding::new("up", Up, LIST),
        KeyBinding::new("down", Down, LIST),
        KeyBinding::new("left", Left, LIST),
        KeyBinding::new("right", Right, LIST),
    ]
}

/// Names the keys as they are printed on a keyboard in this language.
pub fn speak(lang: Lang, cx: &mut App) {
    cx.set_global(match lang {
        Lang::Es => KeyNames { shift: "Mayús".into(), delete: "Supr".into(), enter: "Entrar".into(), space: "Espacio".into() },
        _ => KeyNames::default(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Action, Context, FocusHandle, TestAppContext, Window, div, prelude::*};

    struct Page(FocusHandle);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().key_context("Guide").track_focus(&self.0)
        }
    }

    #[test]
    fn keys_are_written_the_windows_way() {
        let mut cx = TestAppContext::single();
        cx.update(bind);
        let window = cx.add_window(|window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Page(focus)
        });
        let mut written = |lang, action: &dyn Action| {
            window
                .update(&mut cx, |_, window, cx| {
                    speak(lang, cx);
                    khipu_kit::keys::shortcut(action, window, cx).unwrap_or_default().to_string()
                })
                .unwrap_or_default()
        };
        assert_eq!(written(Lang::Es, &New), "Ctrl+N");
        assert_eq!(written(Lang::Es, &Find), "Ctrl+L");
        assert_eq!(written(Lang::Es, &Delete), "Supr");
        assert_eq!(written(Lang::En, &Delete), "Del");
        assert_eq!(written(Lang::Es, &Open), "Entrar");
        assert_eq!(written(Lang::Hi, &Rename), "F2");
    }

    #[test]
    fn no_two_commands_share_keys() {
        let mut seen = std::collections::HashSet::new();
        for binding in table() {
            let keys = format!("{:?}", binding.keystrokes());
            assert!(seen.insert(keys.clone()), "{keys} twice");
        }
    }
}
