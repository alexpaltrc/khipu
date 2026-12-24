//! Sizes and distances, in logical pixels, on a grid of four. A number that two places share lives
//! here; one that only a single control uses stays with it.

use gpui::{Pixels, px};

/// Between things that belong together.
pub const TIGHT: Pixels = px(4.0);
/// Between neighbours.
pub const GAP: Pixels = px(8.0);
pub const ROW_GAP: Pixels = px(10.0);
pub const WIDE: Pixels = px(12.0);
/// Between groups.
pub const SECTION_GAP: Pixels = px(16.0);
pub const STACK_GAP: Pixels = px(18.0);

/// The height of a button, a field or a line of a menu.
pub const CONTROL: Pixels = px(32.0);
pub const CHECKBOX: Pixels = px(18.0);

pub const RADIUS: Pixels = px(4.0);
/// Sections, dialogs, menus and cards.
pub const RADIUS_LARGE: Pixels = px(8.0);

/// Inside a card.
pub const CARD_X: Pixels = px(14.0);
pub const CARD_Y: Pixels = px(13.0);
pub const SECTION_PAD: Pixels = px(18.0);

/// The page's margin, for a window this wide.
pub fn page_margin(width: Pixels) -> Pixels {
    if width < px(480.0) { px(16.0) } else { px(24.0) }
}
