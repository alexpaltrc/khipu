//! The sizes and faces of letters, and how a line of them stands in its box.
//!
//! GPUI centres a line by the ascent and descent its font declares. Segoe UI declares more room
//! above its capitals than below its baseline, so words centred that way sit low beside an icon.
//! Every line here is placed by its capitals instead, from the font's own measurements: no number
//! is tuned by eye, and it holds at every size and screen scale. Two faces on one line share the
//! baseline of the first ([`Face::beside`]).
//!
//! Each size takes the cut of Segoe UI Variable drawn for it: Small, Text or Display.

use gpui::{Div, Font, FontWeight, Pixels, Styled, Window, div, px};

#[derive(Clone, Copy)]
pub struct Face {
    family: &'static str,
    size: f32,
    weight: FontWeight,
}

pub const CAPTION: Face = Face::new("Segoe UI Variable Small", 12.0, FontWeight::NORMAL);
pub const BODY: Face = Face::new("Segoe UI Variable Text", 14.0, FontWeight::NORMAL);
pub const STRONG: Face = Face::new("Segoe UI Variable Text", 14.0, FontWeight::SEMIBOLD);
pub const TITLE: Face = Face::new("Segoe UI Variable Display", 24.0, FontWeight::SEMIBOLD);
pub const CODE: Face = Face::new("Cascadia Mono", 13.0, FontWeight::NORMAL);

/// An icon from Segoe Fluent Icons. They are drawn for 16; other sizes are for marks beside words.
pub const fn icon(size: f32) -> Face {
    Face::new("Segoe Fluent Icons", size, FontWeight::NORMAL)
}

impl Face {
    const fn new(family: &'static str, size: f32, weight: FontWeight) -> Self {
        Self { family, size, weight }
    }

    pub fn size(self) -> Pixels {
        px(self.size)
    }

    pub fn font(self) -> Font {
        Font { weight: self.weight, ..gpui::font(self.family) }
    }

    /// Where the baseline goes, from the top of a box `height` tall, for the capitals to stand in
    /// its middle.
    fn baseline(self, height: Pixels, window: &Window) -> Pixels {
        let text = window.text_system();
        let id = text.resolve_font(&self.font());
        (height + text.cap_height(id, self.size())) / 2.0
    }

    /// How far GPUI's own placing of this face is from `baseline`.
    fn nudge(self, baseline: Pixels, height: Pixels, window: &Window) -> Pixels {
        let text = window.text_system();
        let id = text.resolve_font(&self.font());
        window.pixel_snap(baseline) - window.pixel_snap(text.baseline_offset(id, self.size(), height))
    }

    fn placed(self, height: Pixels, nudge: Pixels) -> Div {
        div()
            .font(self.font())
            .text_size(self.size())
            .line_height(height)
            .h(height)
            .whitespace_nowrap()
            .relative()
            .top(nudge)
    }

    /// A line of this face in a box `height` tall, its capitals in the middle.
    pub fn line(self, height: f32, window: &Window) -> Div {
        let height = px(height);
        // An icon fills its square, and the square is what goes in the middle.
        if self.family == "Segoe Fluent Icons" {
            return self.placed(height, px(0.0));
        }
        self.placed(height, self.nudge(self.baseline(height, window), height, window))
    }

    /// A line of this face on the same baseline as `other` in a box just as tall.
    pub fn beside(self, other: Face, height: f32, window: &Window) -> Div {
        let height = px(height);
        self.placed(height, self.nudge(other.baseline(height, window), height, window))
    }

    /// The nudge [`Face::beside`] uses, for text painted by hand. `other` is the face itself when
    /// it is alone on its line.
    pub fn lift_beside(self, other: Face, height: Pixels, window: &Window) -> Pixels {
        self.nudge(other.baseline(height, window), height, window)
    }
}
