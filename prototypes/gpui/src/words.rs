//! One line of an expansion: words in more than one colour, cut with an ellipsis where the room
//! ends, with a pill behind each question. Shaped as a single line, so kerning and the spaces
//! around a pill come out as they would in plain text.

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels,
    ShapedLine, SharedString, Style, TextAlign, TextRun, Window, fill, point, px, relative, size,
};

use crate::type_scale::Face;

pub struct Words {
    text: String,
    face: Face,
    height: Pixels,
    inks: Vec<(Range<usize>, Hsla)>,
    ink: Hsla,
    pills: Vec<Range<usize>>,
    pill: Hsla,
    /// As wide as the words, up to this; the whole of its parent without.
    hug: Option<Pixels>,
    beside: Option<Face>,
}

/// Where each `[[question]]` of a text is, brackets and all.
pub fn questions(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find("[[").map(|i| at + i) {
        let Some(close) = text[open..].find("]]").map(|i| open + i + 2) else { break };
        // A question is a few words on one line; brackets further apart are only brackets.
        if text[open..close].contains('\n') || close - open == 4 {
            at = open + 2;
        } else {
            found.push(open..close);
            at = close;
        }
    }
    found
}

impl Words {
    pub fn new(text: impl Into<String>, face: Face, height: f32, ink: Hsla) -> Self {
        Self {
            text: text.into(),
            face,
            height: px(height),
            inks: Vec::new(),
            ink,
            pills: Vec::new(),
            pill: ink,
            hug: None,
            beside: None,
        }
    }

    /// Every `[[question]]` as a pill. The brackets stay in the text, unseen, as its padding.
    pub fn questions(mut self, ink: Hsla, pill: Hsla) -> Self {
        self.pills = questions(&self.text);
        for q in &self.pills {
            self.inks.push((q.start..q.start + 2, gpui::transparent_black()));
            self.inks.push((q.start + 2..q.end - 2, ink));
            self.inks.push((q.end - 2..q.end, gpui::transparent_black()));
        }
        self.pill = pill;
        self
    }

    /// What was searched for, wherever it is, in `ink`.
    pub fn found(mut self, needle: &str, ink: Hsla) -> Self {
        if needle.is_empty() || !self.pills.is_empty() {
            return self;
        }
        let lower = self.text.to_lowercase();
        // Lower case can be another length for a few letters; those are left as they are.
        if lower.len() == self.text.len() {
            self.inks.extend(lower.match_indices(needle).map(|(i, m)| (i..i + m.len(), ink)));
        }
        self
    }

    /// On the baseline `other` has in a box as tall: a trigger beside a name.
    pub fn on_baseline_of(mut self, other: Face) -> Self {
        self.beside = Some(other);
        self
    }

    pub fn hug(mut self, most: Pixels, window: &Window) -> Self {
        let width = self.shape(self.text.clone().into(), window).width();
        self.hug = Some(width.ceil().min(most));
        self
    }

    fn shape(&self, text: SharedString, window: &Window) -> ShapedLine {
        let run = |len, color| TextRun {
            len,
            font: self.face.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::new();
        let mut at = 0;
        for (range, color) in &self.inks {
            let (start, end) = (range.start.min(text.len()), range.end.min(text.len()));
            if start > at {
                runs.push(run(start - at, self.ink));
            }
            if end > start {
                runs.push(run(end - start, *color));
            }
            at = at.max(end);
        }
        if at < text.len() {
            runs.push(run(text.len() - at, self.ink));
        }
        window.text_system().shape_line(text, self.face.size(), &runs, None)
    }

    /// The line, cut to `room`.
    fn fitted(&self, room: Pixels, window: &Window) -> ShapedLine {
        let whole = self.shape(self.text.clone().into(), window);
        if whole.width() <= room + px(0.5) {
            return whole;
        }
        let dots = self.shape("…".into(), window).width();
        let mut cut = whole.index_for_x((room - dots).max(px(0.0))).unwrap_or(0);
        // A pill is shown whole or not at all, and a space before the ellipsis is not shown either.
        if let Some(pill) = self.pills.iter().find(|p| p.contains(&cut)) {
            cut = pill.start;
        }
        self.shape(format!("{}…", self.text[..cut].trim_end()).into(), window)
    }
}

impl Element for Words {
    type RequestLayoutState = ();
    type PrepaintState = Option<ShapedLine>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = self.hug.map_or(relative(1.0).into(), Into::into);
        style.size.height = self.height.into();
        style.flex_shrink = if self.hug.is_some() { 0.0 } else { 1.0 };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Option<ShapedLine> {
        Some(self.fitted(bounds.size.width, window))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        line: &mut Option<ShapedLine>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(line) = line.take() else { return };
        for pill in &self.pills {
            if pill.end > line.len() {
                continue;
            }
            let (left, right) = (line.x_for_index(pill.start), line.x_for_index(pill.end));
            let tall = px(18.0);
            let area = Bounds::new(
                bounds.origin + point(left, (bounds.size.height - tall) / 2.0),
                size(right - left, tall),
            );
            window.paint_quad(fill(window.pixel_snap_bounds(area), self.pill).corner_radii(tall / 2.0));
        }
        let lift = self.face.lift_beside(self.beside.unwrap_or(self.face), self.height, window);
        let _ = line.paint(bounds.origin + point(px(0.0), lift), self.height, TextAlign::Left, None, window, cx);
    }
}
