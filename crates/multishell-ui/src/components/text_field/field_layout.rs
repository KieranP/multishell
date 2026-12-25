//! A field's text as laid out: one wrapped line a paragraph, stacked, with where an offset is drawn
//! and which offset a point is over. Positions are from the text's top left, before any scroll.

use std::ops::Range;

use gpui::{
    App, Bounds, Pixels, Point, SharedString, TextAlign, TextRun, Window, WrappedLine,
    WrappedLineLayout, point, px, size,
};
use unicode_segmentation::UnicodeSegmentation;

/// An offset into a line by a place in it, `Err` where the place is off its text.
type IndexAt = fn(&WrappedLineLayout, Point<Pixels>, Pixels) -> Result<usize, usize>;

pub(crate) struct FieldLayout {
    paragraphs: Vec<Paragraph>,
    line_height: Pixels,
    /// Where a selection running over a line break reaches, `None` on one line.
    wrap_width: Option<Pixels>,
    /// Each line ends at the wrap width, where there is one.
    is_aligned_right: bool,
}

struct Paragraph {
    /// Its first byte in the whole text.
    start: usize,
    top: Pixels,
    line: WrappedLine,
}

impl Paragraph {
    fn end(&self) -> usize {
        self.start + self.line.len()
    }

    fn height(&self, line_height: Pixels) -> Pixels {
        line_height * self.visual_line_count() as f32
    }

    fn visual_line_count(&self) -> usize {
        self.line.wrap_boundaries().len() + 1
    }

    /// Each visual line's offsets within the paragraph, first to last.
    fn visual_lines(&self) -> Vec<Range<usize>> {
        let runs = self.line.runs();
        let breaks = self.line.wrap_boundaries().iter().filter_map(|boundary| {
            let glyph = runs.get(boundary.run_ix)?.glyphs.get(boundary.glyph_ix)?;
            Some(glyph.index)
        });
        let mut starts: Vec<usize> = std::iter::once(0).chain(breaks).collect();
        starts.push(self.line.len());
        starts.windows(2).map(|pair| pair[0]..pair[1]).collect()
    }

    fn x_for(&self, local: usize) -> Pixels {
        self.line.unwrapped_layout.x_for_index(local)
    }

    fn width_of(&self, line: &Range<usize>) -> Pixels {
        self.x_for(line.end) - self.x_for(line.start)
    }

    /// `local` as reached on the visual line `line_index`. Where the line wraps, its
    /// end is drawn at the next one's start, so it is held before its last character.
    fn held_to_line(&self, local: usize, line_index: usize) -> usize {
        let lines = self.visual_lines();
        let Some(line) = lines.get(line_index) else {
            return local;
        };
        if line_index + 1 == lines.len() || local < line.end {
            return local;
        }
        let text = self.line.text.get(line.clone()).unwrap_or_default();
        let last_character = text.grapheme_indices(true).next_back();
        line.start + last_character.map_or(0, |(index, _)| index)
    }
}

impl FieldLayout {
    /// Shapes `text` in `runs`, wrapped at `wrap_width` where it is given.
    pub(crate) fn shape(
        text: SharedString,
        runs: &[TextRun],
        font_size: Pixels,
        line_height: Pixels,
        wrap_width: Option<Pixels>,
        window: &Window,
    ) -> FieldLayout {
        let starts = paragraph_starts(&text);
        let lines = window
            .text_system()
            .shape_text(text, font_size, runs, wrap_width, None)
            .map(|lines| lines.into_vec())
            .unwrap_or_default();
        let mut top = px(0.0);
        let paragraphs = lines
            .into_iter()
            .zip(starts)
            .map(|(line, start)| {
                let paragraph = Paragraph { start, top, line };
                top += paragraph.height(line_height);
                paragraph
            })
            .collect();
        FieldLayout {
            paragraphs,
            line_height,
            wrap_width,
            is_aligned_right: false,
        }
    }

    pub(crate) fn aligned_right(mut self, is_aligned_right: bool) -> FieldLayout {
        self.is_aligned_right = is_aligned_right;
        self
    }

    /// How far in from the left a visual line is drawn.
    fn indent_of(&self, paragraph: &Paragraph, line: &Range<usize>) -> Pixels {
        match self.wrap_width {
            Some(width) if self.is_aligned_right => (width - paragraph.width_of(line)).max(px(0.0)),
            _ => px(0.0),
        }
    }

    /// The indent of the visual line `y` down from its paragraph's top.
    fn indent_at(&self, paragraph: &Paragraph, y: Pixels) -> Pixels {
        if !self.is_aligned_right {
            return px(0.0);
        }
        let lines = paragraph.visual_lines();
        let line = lines.get((y / self.line_height) as usize);
        line.map_or(px(0.0), |line| self.indent_of(paragraph, line))
    }

    pub(crate) fn line_height(&self) -> Pixels {
        self.line_height
    }

    pub(crate) fn visual_line_count(&self) -> usize {
        self.paragraphs
            .iter()
            .map(Paragraph::visual_line_count)
            .sum::<usize>()
            .max(1)
    }

    pub(crate) fn height(&self) -> Pixels {
        self.line_height * self.visual_line_count() as f32
    }

    /// The widest paragraph unwrapped, what a one-line field scrolls across.
    pub(crate) fn width(&self) -> Pixels {
        self.paragraphs
            .iter()
            .map(|paragraph| paragraph.line.width())
            .fold(px(0.0), Pixels::max)
    }

    /// The top left of a caret at `offset`, which where a line wraps is on the
    /// line after, as in AppKit. GPUI's own lookup has it on the line before.
    pub(crate) fn position_of(&self, offset: usize) -> Point<Pixels> {
        let Some(paragraph) = self.paragraph_holding(offset) else {
            return point(px(0.0), px(0.0));
        };
        let local = offset - paragraph.start;
        let lines = paragraph.visual_lines();
        let mut numbered = lines.iter().enumerate();
        let Some((index, line)) = numbered.rfind(|(_, line)| line.start <= local) else {
            return point(px(0.0), paragraph.top);
        };
        point(
            self.indent_of(paragraph, line) + paragraph.x_for(local) - paragraph.x_for(line.start),
            paragraph.top + self.line_height * index as f32,
        )
    }

    /// The offset nearest `position`; above the text is its start's line,
    /// below it its last line.
    pub(crate) fn offset_at(&self, position: Point<Pixels>) -> usize {
        let nearest = self.offset_by(WrappedLineLayout::closest_index_for_position, position);
        // GPUI answers a line's end for either half of its last character.
        let pressed = self.character_at(position);
        let is_before_its_middle = self
            .range_boxes(pressed..nearest)
            .first()
            .is_some_and(|character| position.x < character.center().x);
        match is_before_its_middle {
            true => pressed,
            false => nearest,
        }
    }

    /// The start of the character under `position`, even at its right half.
    pub(crate) fn character_at(&self, position: Point<Pixels>) -> usize {
        self.offset_by(WrappedLineLayout::index_for_position, position)
    }

    fn offset_by(&self, index_at: IndexAt, position: Point<Pixels>) -> usize {
        let y = position.y.max(px(0.0));
        let Some(paragraph) = self
            .paragraphs
            .iter()
            .rev()
            .find(|paragraph| paragraph.top <= y)
        else {
            return 0;
        };
        let last_line_middle = paragraph.height(self.line_height) - self.line_height / 2.0;
        let y = (y - paragraph.top).min(last_line_middle);
        let within = point(position.x - self.indent_at(paragraph, y), y);
        let (Ok(local) | Err(local)) = index_at(&paragraph.line, within, self.line_height);
        let local = local.min(paragraph.line.len());
        paragraph.start + paragraph.held_to_line(local, (y / self.line_height) as usize)
    }

    /// The offset `lines` up from `offset` at `x`, or the text's start past its
    /// first line, as AppKit moves.
    pub(crate) fn offset_above(&self, offset: usize, x: Pixels, lines: usize) -> usize {
        let y = self.position_of(offset).y - self.line_height * lines as f32;
        if y < px(0.0) {
            return 0;
        }
        self.offset_at(point(x, y + self.line_height / 2.0))
    }

    /// The offset `lines` down from `offset` at `x`, held to the last line, or
    /// `end` from that line.
    pub(crate) fn offset_below(&self, offset: usize, x: Pixels, lines: usize, end: usize) -> usize {
        let y = self.position_of(offset).y;
        if y + self.line_height >= self.height() {
            return end;
        }
        self.offset_at(point(x, y + self.line_height * (lines as f32 + 0.5)))
    }

    /// One box a visual line `range` covers, top to bottom; a line whose break
    /// is selected reaches the wrap width.
    pub(crate) fn range_boxes(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut boxes = Vec::new();
        for paragraph in &self.paragraphs {
            if paragraph.end() < range.start || paragraph.start > range.end {
                continue;
            }
            let start = range.start.saturating_sub(paragraph.start);
            let end = range.end.min(paragraph.end()) - paragraph.start;
            let runs_past_break = range.end > paragraph.end();
            let lines = paragraph.visual_lines();
            let last = lines.len().saturating_sub(1);
            for (index, line) in lines.iter().enumerate() {
                let from = start.max(line.start);
                let to = end.min(line.end);
                let reaches_end = index == last && runs_past_break;
                if from > to || (from == to && !reaches_end) {
                    continue;
                }
                let line_left = paragraph.x_for(line.start) - self.indent_of(paragraph, line);
                let left = paragraph.x_for(from) - line_left;
                let right = match (reaches_end, self.wrap_width) {
                    (true, Some(width)) => width.max(left),
                    _ => paragraph.x_for(to) - line_left,
                };
                let top = paragraph.top + self.line_height * index as f32;
                boxes.push(Bounds::from_corners(
                    point(left, top),
                    point(right, top + self.line_height),
                ));
            }
        }
        boxes
    }

    pub(crate) fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        for paragraph in &self.paragraphs {
            let at = point(origin.x, origin.y + paragraph.top);
            let (align, within) = match self.wrap_width {
                Some(width) if self.is_aligned_right => (
                    TextAlign::Right,
                    Some(Bounds::new(at, size(width, self.line_height))),
                ),
                _ => (TextAlign::Left, None),
            };
            let line = &paragraph.line;
            if let Err(error) = line.paint(at, self.line_height, align, within, window, cx) {
                multishell_core::process_log::log_error("drawing a text field", &error);
            }
        }
    }

    fn paragraph_holding(&self, offset: usize) -> Option<&Paragraph> {
        self.paragraphs
            .iter()
            .find(|paragraph| offset <= paragraph.end())
            .or_else(|| self.paragraphs.last())
    }
}

/// Where each paragraph starts, as GPUI splits the text at each `\n`.
fn paragraph_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(index, _)| index + 1))
        .collect()
}

/// The scroll along one axis that keeps `shown` in a view `view` long over
/// content `content` long, moving no further than it must.
pub(crate) fn scroll_revealing(scroll: f32, shown: Range<f32>, view: f32, content: f32) -> f32 {
    let mut scroll = scroll;
    if shown.end - scroll > view {
        scroll = shown.end - view;
    }
    if shown.start < scroll {
        scroll = shown.start;
    }
    scroll_within(scroll, view, content)
}

/// Held so the content never leaves a gap at the view's far end.
pub(crate) fn scroll_within(scroll: f32, view: f32, content: f32) -> f32 {
    scroll.min(content - view).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caret_past_the_view_scrolls_it_just_into_sight() {
        assert_eq!(scroll_revealing(0.0, 140.0..141.0, 100.0, 141.0), 41.0);
    }

    #[test]
    fn a_caret_before_the_view_scrolls_back_to_it() {
        assert_eq!(scroll_revealing(41.0, 10.0..11.0, 100.0, 141.0), 10.0);
    }

    #[test]
    fn a_caret_in_sight_leaves_the_scroll_alone() {
        assert_eq!(scroll_revealing(20.0, 50.0..51.0, 100.0, 141.0), 20.0);
    }

    #[test]
    fn content_shorter_than_the_view_never_scrolls() {
        assert_eq!(scroll_within(30.0, 100.0, 60.0), 0.0);
    }

    #[test]
    fn each_paragraph_starts_after_a_line_break() {
        assert_eq!(paragraph_starts("ab\n\ncd"), [0, 3, 4]);
    }
}
