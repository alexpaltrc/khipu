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
//! A screen answers the action and never spells a key, and gets it wherever in the window the keyboard
//! is ([`super::main_window`]). Menus, tips and Consejos print it from the
//! table with [`khipu_kit::keys::shortcut`], in the names [`speak`] gave the keys. So a tip, a menu
//! and the guide cannot disagree about which keys do what.
//!
//! Nothing here takes a key that Windows or a text field already means something by: no Alt+Tab,
//! Alt+F4, Win+anything, Home or End, nor Ctrl+A from a text field. The bare keys count in the list
//! only, and only while no text field has the keyboard, so a word typed in the search can never delete
//! an expansion.
//!
//! **Not here:** the keys of the kit's own controls, and the shortcut that opens the launcher from
//! any program (`crate::hotkey`).

use gpui::{Action, App, KeyBinding, actions};
use khipu_kit::TooLong;
use khipu_kit::keys::KeyNames;

use crate::i18n::Lang;

actions!(
    khipu,
    [
        /// A new expansion, in the folder being looked at.
        New,
        /// To the search, with what is in it selected.
        Find,
        /// Rename the folder that is lit under the search, or the one being looked at.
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
        /// Tick everything the list shows.
        SelectAll,
        /// What can be done with the chosen expansion.
        Menu,
        Save,
        /// Out of the screen. What is open over it answers Esc first, by itself.
        Back,
        /// Write the answers, from any of them.
        Insert,
        /// On from a choice, as Enter goes on from what is written.
        Next,
        /// Let go of the last thing that narrows the list.
        DropToken,
        /// To what can be done with the folder that is lit under the search.
        Aside,
    ]
);

/// On any page. A dialog or anything else that opens has the keyboard for itself.
const PAGE: Option<&str> = Some("!Dialog && !Popup");
/// Guardar: from a bubble or a menu of the page too.
const SAVE: Option<&str> = Some("!Dialog");
/// Over the list, with the keyboard anywhere but in a text field.
const LIST: Option<&str> = Some("Library && !Field && !Dialog && !Popup");
/// The same, and where Enter is not already the button's.
const LIST_ENTER: Option<&str> = Some("Library && !Field && !Dialog && !Popup && !Button && !Select && !Choices");

/// The same, or in the field that narrows a list: the arrows walk it while the keyboard stays there.
const LIST_WALK: Option<&str> = Some("Filtered || (Library && !Field && !Dialog && !Popup)");

pub fn bind(cx: &mut App) {
    khipu_kit::keys::bind(cx);
    cx.bind_keys(launcher());
    cx.bind_keys(table());
}

/// What the search of the launcher takes, which keeps the keyboard in its field, and that of the list
/// with it; and what questions do wherever they are asked. Not in the table: they are no command of
/// the window.
fn launcher() -> [KeyBinding; 12] {
    [
        KeyBinding::new("tab", Aside, Some("Chips > Field")),
        KeyBinding::new("menu", Aside, Some("Chips > Field")),
        KeyBinding::new("shift-f10", Aside, Some("Chips > Field")),
        KeyBinding::new("delete", Delete, Some("Chips > Field")),
        KeyBinding::new("f2", Rename, Some("Search > Field")),
        KeyBinding::new("left", Left, Some("Chips > Field")),
        KeyBinding::new("right", Right, Some("Chips > Field")),
        KeyBinding::new("backspace", DropToken, Some("Tokens > Field")),
        KeyBinding::new("up", Up, Some("Search")),
        KeyBinding::new("down", Down, Some("Search")),
        KeyBinding::new("ctrl-enter", Insert, Some("Questions")),
        KeyBinding::new("enter", Next, Some("Questions > Choices")),
    ]
}

/// Every action of the table, once.
pub fn actions() -> Vec<Box<dyn Action>> {
    let mut actions: Vec<Box<dyn Action>> = Vec::new();
    for binding in table() {
        if !actions.iter().any(|action| action.partial_eq(binding.action())) {
            actions.push(binding.action().boxed_clone());
        }
    }
    actions
}

/// The last binding of an action is the one that is printed. Ctrl+L as in every address bar of
/// Windows; Ctrl+F because it is the one people try first.
fn table() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-n", New, PAGE),
        KeyBinding::new("ctrl-f", Find, PAGE),
        KeyBinding::new("ctrl-l", Find, PAGE),
        KeyBinding::new("ctrl-s", Save, SAVE),
        KeyBinding::new("escape", Back, PAGE),
        KeyBinding::new("ctrl-z", Undo, LIST),
        KeyBinding::new("ctrl-y", Redo, LIST),
        KeyBinding::new("ctrl-v", Paste, LIST),
        KeyBinding::new("f2", Rename, LIST),
        KeyBinding::new("delete", Delete, LIST),
        KeyBinding::new("ctrl-a", SelectAll, LIST),
        KeyBinding::new("menu", Menu, LIST),
        KeyBinding::new("shift-f10", Menu, LIST),
        KeyBinding::new("space", Open, LIST_ENTER),
        KeyBinding::new("enter", Open, LIST_ENTER),
        KeyBinding::new("up", Up, LIST_WALK),
        KeyBinding::new("down", Down, LIST_WALK),
        KeyBinding::new("left", Left, LIST),
        KeyBinding::new("right", Right, LIST),
    ]
}

/// Names the keys as they are printed on a keyboard in this language, and says in it what a field has
/// to say by itself.
pub fn speak(lang: Lang, cx: &mut App) {
    cx.set_global(match lang {
        Lang::Es => KeyNames { shift: "Mayús".into(), delete: "Supr".into(), enter: "Entrar".into(), space: "Espacio".into() },
        _ => KeyNames::default(),
    });
    cx.set_global(TooLong(lang.strings().text_too_long.into()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn keys_are_written_the_windows_way() {
        let cx = TestAppContext::single();
        cx.update(bind);
        let written = |lang, action: &dyn Action| {
            cx.update(|cx| {
                speak(lang, cx);
                khipu_kit::keys::shortcut(action, cx).unwrap_or_default().to_string()
            })
        };
        assert_eq!(written(Lang::Es, &New), "Ctrl+N");
        assert_eq!(written(Lang::Es, &Find), "Ctrl+L");
        assert_eq!(written(Lang::Es, &Delete), "Supr");
        assert_eq!(written(Lang::En, &Delete), "Del");
        assert_eq!(written(Lang::Es, &Open), "Entrar");
        assert_eq!(written(Lang::Hi, &Rename), "F2");
        assert_eq!(written(Lang::Es, &khipu_kit::keys::NextControl), "Tab");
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
