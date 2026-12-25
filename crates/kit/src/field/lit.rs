//! What Narrator is told of a list whose keyboard is in the field over it.
//!
//! Assistive tools follow a line only from inside of what has the keyboard, and here the list is
//! beside it. So the field holds a line that nobody sees, which says what the one that is lit says.

use gpui::{App, IntoElement, RenderOnce, Role, SharedString, Window, div, prelude::*};

/// The line that is lit: its name, and which it is of how many.
#[derive(Clone, PartialEq, IntoElement)]
pub struct Lit {
    name: SharedString,
    about: Option<SharedString>,
    place: usize,
    count: usize,
}

impl Lit {
    /// `place` is counted from 0.
    pub fn new(name: impl Into<SharedString>, place: usize, count: usize) -> Self {
        Self { name: name.into(), about: None, place, count }
    }

    /// What else the line says: its trigger, its folder.
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }
}

impl RenderOnce for Lit {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            // Another line is another thing, or it would not be said again.
            .id((self.name.clone(), self.place))
            .role(Role::ListBoxOption)
            .aria_label(self.name)
            .when_some(self.about, |el, about| el.aria_description(about))
            .aria_position_in_set(self.place + 1)
            .aria_size_of_set(self.count)
            .aria_selected(true)
            .aria_active_descendant()
    }
}
