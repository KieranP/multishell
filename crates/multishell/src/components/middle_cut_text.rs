//! One line of text cut in its middle where it does not fit, its two ends as
//! long as each other: GPUI's own cut gives the front two thirds.

use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, ShapedLine, SharedString, Style, TextAlign, TextRun, TextStyle, Window, px, size,
};

use unicode_segmentation::UnicodeSegmentation;

const ELLIPSIS: &str = "…";
/// A box this much short of its text is a rounding, not a want of room.
const ROUNDING: f32 = 0.5;

pub(crate) fn middle_cut_text(text: impl Into<SharedString>) -> MiddleCutText {
    MiddleCutText { text: text.into() }
}

pub(crate) struct MiddleCutText {
    text: SharedString,
}

/// What to leave out of `text` for the rest to fit `room`, which the ellipsis
/// is already out of. The shorter end grows first, and the other once it cannot.
fn cut_in_middle(text: &str, room: f32, width_of: &dyn Fn(&str) -> f32) -> Range<usize> {
    let graphemes: Vec<(usize, &str)> = text.grapheme_indices(true).collect();
    let widths: Vec<f32> = graphemes.iter().map(|(_, it)| width_of(it)).collect();
    let (mut front, mut back) = (0, graphemes.len());
    let (mut front_width, mut back_width) = (0.0, 0.0);
    while front < back {
        let fits = |width: f32| front_width + back_width + width <= room;
        let next_front = widths.get(front).copied().filter(|it| fits(*it));
        let next_back = widths.get(back - 1).copied().filter(|it| fits(*it));
        let grows_front = next_back.is_none() || front_width < back_width;
        match (next_front, next_back) {
            (Some(width), _) if grows_front => {
                front += 1;
                front_width += width;
            }
            (_, Some(width)) => {
                back -= 1;
                back_width += width;
            }
            _ => break,
        }
    }
    let start_of = |index: usize| graphemes.get(index).map_or(text.len(), |(start, _)| *start);
    start_of(front)..start_of(back)
}

fn shaped(text: SharedString, style: &TextStyle, window: &Window) -> ShapedLine {
    let run: TextRun = style.to_run(text.len());
    let font_size = style.font_size.to_pixels(window.rem_size());
    window
        .text_system()
        .shape_line(text, font_size, &[run], None)
}

impl Element for MiddleCutText {
    type RequestLayoutState = ShapedLine;
    type PrepaintState = ();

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
        _: &mut App,
    ) -> (LayoutId, ShapedLine) {
        let whole = shaped(self.text.clone(), &window.text_style(), window);
        let (width, height) = (whole.width.ceil(), window.line_height());
        let layout =
            window.request_measured_layout(Style::default(), move |known, available, _, _| {
                let room = match available.width {
                    AvailableSpace::Definite(room) => width.min(room),
                    AvailableSpace::MinContent | AvailableSpace::MaxContent => width,
                };
                size(known.width.unwrap_or(room), height)
            });
        (layout, whole)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut ShapedLine,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        whole: &mut ShapedLine,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Shaped again, as a pointer over the row changes the colour since layout.
        let style = window.text_style();
        let width = bounds.size.width;
        let drawn = if whole.width <= width + px(ROUNDING) {
            self.text.clone()
        } else {
            let width_of =
                |text: &str| f32::from(shaped(text.to_owned().into(), &style, window).width);
            let room = f32::from(width) - width_of(ELLIPSIS);
            let cut = cut_in_middle(&self.text, room, &width_of);
            let (front, back) = (self.text.get(..cut.start), self.text.get(cut.end..));
            format!(
                "{}{ELLIPSIS}{}",
                front.unwrap_or_default(),
                back.unwrap_or_default()
            )
            .into()
        };
        let line = shaped(drawn, &style, window);
        let height = window.line_height();
        // A line that cannot be painted is a glyph the system would not draw.
        _ = line.paint(bounds.origin, height, TextAlign::Left, None, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str, room: f32) -> String {
        let width_of = |it: &str| if it == "." { 3.0 } else { 7.0 };
        let cut = cut_in_middle(text, room, &width_of);
        format!("{}…{}", &text[..cut.start], &text[cut.end..])
    }

    #[test]
    fn the_two_ends_are_as_long_as_each_other_to_a_letter() {
        assert_eq!(cut("abcdefghij", 28.0), "ab…ij");
        assert_eq!(cut("abcdefghij", 35.0), "ab…hij");
        assert_eq!(cut("abcdefghij", 42.0), "abc…hij");
    }

    #[test]
    fn an_end_that_cannot_grow_leaves_its_room_to_the_other() {
        assert_eq!(cut("abcdef.gh", 31.0), "ab….gh");
        assert_eq!(cut("ab.cdefgh", 31.0), "ab.…gh");
    }

    #[test]
    fn a_letter_of_several_scalars_is_kept_or_cut_whole() {
        assert_eq!(cut("e\u{301}bcde\u{301}", 14.0), "e\u{301}…e\u{301}");
    }

    #[test]
    fn no_room_leaves_the_ellipsis_alone() {
        assert_eq!(cut("abc", 5.0), "…");
        assert_eq!(cut("abc", -3.0), "…");
    }
}
