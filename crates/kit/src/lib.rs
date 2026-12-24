//! Khipu's kit: everything the interface is made of, and nothing about expansions.
//!
//! - [`Theme`] and [`Palette`]: every colour, by role. No colour is written anywhere else.
//! - [`Label`] and [`Icon`]: letters and icons, placed by the font's own measurements.
//! - [`motion`]: springs that change their mind without a jump, and things that leave.
//! - [`Glide`]: the one highlight that travels between the controls of a group.
//! - [`Button`]: everything that is pressed, with its tooltip, its shortcut and its focus ring.
//! - [`field`]: where text is written, a line or several, with pills in it.
//! - [`WindowFrame`]: the window's surface and title bar.
//! - [`keys`]: Tab, the focus trap of a dialog, and how a shortcut is written.
//!
//! At rest nothing here asks for a frame or holds a timer.

mod button;
pub mod field;
mod frame;
mod glide;
pub mod glyph;
mod icon;
pub mod keys;
mod label;
mod letters;
pub mod metrics;
pub mod motion;
mod theme;
mod tip;

#[cfg(test)]
mod shots;

pub use button::Button;
pub use field::{Editor, FieldEvent, Pill, TextField};
pub use frame::{CaptionWords, WindowFrame};
pub use glide::{Glide, Look};
pub use icon::Icon;
pub use keys::{Trap, focus_ring};
pub use label::{Face, Ink, Label};
pub use letters::Letters;
pub use theme::{Contrast, Palette, Theme, ink_on, mix};
