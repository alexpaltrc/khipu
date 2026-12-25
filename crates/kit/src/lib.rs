//! Khipu's kit: everything the interface is made of, and nothing about expansions.
//!
//! - [`Theme`] and [`Palette`]: every colour, by role. No colour is written anywhere else.
//! - [`Label`] and [`Icon`]: letters and icons, placed by the font's own measurements.
//! - [`motion`]: springs that change their mind without a jump, things that leave, and several that
//!   come one after another. [`Count`] is a number that rolls to the next.
//! - [`Glide`]: the one highlight that travels between the controls of a group.
//! - [`Button`]: everything that is pressed, with its tooltip, its shortcut and its focus ring.
//! - [`Popup`] and [`Flyout`]: what opens over the page, with a [`Menu`] or anything else in it.
//! - [`Select`], [`Segmented`], [`Switch`] and [`Tick`]: choosing, and turning on and off.
//! - [`Dialog`]: a card over the dimmed window, open while its [`Modal`] is.
//! - [`Scrolling`]: every area and list that scrolls, with its bar and its wheel.
//! - [`Card`], [`Expander`], [`InfoBar`], [`Notice`] and [`Badge`]: what a page is laid out with.
//! - [`field`]: where text is written, a line or several, with pills in it.
//! - [`stretches`] and [`paint_pill`]: parts of any other text that answer the pointer, as pills do.
//! - [`WindowFrame`]: the window's surface and title bar.
//! - [`keys`]: Tab, the focus trap of a dialog, and how a shortcut is written.
//! - `studio`, with the feature of that name: all of it drawn and used without a window, for tests.
//!
//! What a control tells, it tells by reference and with the window: `cx.listener(..)` goes straight
//! into any `on_…`. What is on, chosen or open is the view's, and a control draws what it is told.
//!
//! At rest nothing here asks for a frame or holds a timer.

mod button;
mod card;
mod chips;
mod choice;
mod count;
mod dialog;
pub mod field;
mod frame;
mod glide;
pub mod glyph;
mod icon;
pub mod keys;
mod label;
mod letters;
mod menu;
pub mod metrics;
pub mod motion;
mod notice;
mod popover;
mod scroll;
#[cfg(any(test, feature = "studio"))]
pub mod studio;
mod theme;
mod tip;
mod toggle;
mod unfold;
mod voice;

#[cfg(test)]
mod shots;

pub use button::Button;
pub use card::{Badge, Card, CardRow, heading, inset, section, tag};
pub use chips::{paint_pill, stretches};
pub use choice::{Segmented, Select};
pub use count::Count;
pub use dialog::{Dialog, Modal, Stage};
pub use field::{Editor, FieldEvent, Lit, Pill, TextField};
pub use frame::{CaptionWords, WindowFrame};
pub use glide::{Glide, Look};
pub use icon::Icon;
pub use keys::{Trap, focus_ring};
pub use label::{Face, Ink, Label};
pub use letters::Letters;
pub use menu::{Item, Line, Menu};
pub use notice::{InfoBar, Notice, Tone};
pub use popover::{Flyout, Place, Popup};
pub use scroll::Scrolling;
pub use theme::{Contrast, Palette, Theme, ink_on, mix};
pub use tip::Tipped;
pub use toggle::{Switch, Tick};
pub use unfold::{Expander, Unfold};
