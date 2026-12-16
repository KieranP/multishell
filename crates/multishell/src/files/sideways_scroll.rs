//! How far a file's text scrolls sideways: until its widest line, measured as
//! it is drawn, ends inside its column.

use std::sync::Arc;

use gpui::{SharedString, Window, px};

use super::diff_rows::FileRows;
use super::diff_view::{Column, SPLIT_DIVIDER_WIDTH, columns, row_height};
use super::file_tab_view::measured_width;

const ROOM_AFTER_TEXT: f32 = 24.0;
/// How far apart two advances of one fixed-pitch font round.
const FIXED_PITCH_TOLERANCE: f32 = 0.01;
/// The widest glyph measured, U+FDFD, is 5.3 monospaced advances in one UTF-16 unit.
const WIDEST_UNIT_IN_ASCII_ADVANCES: f32 = 6.0;

/// What a file's columns are built for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ColumnsLook {
    pub(super) font_family: SharedString,
    pub(super) font_size: f32,
    pub(super) is_split: bool,
}

/// A file's columns and how wide the text of each is, kept while its rows and
/// look stay, as both take a pass over every line.
pub(super) struct MeasuredColumns {
    rows: Arc<FileRows>,
    look: ColumnsLook,
    pub(super) columns: Vec<Column>,
    text_widths: Vec<f32>,
}

impl MeasuredColumns {
    pub(super) fn new(rows: &Arc<FileRows>, look: ColumnsLook, window: &Window) -> MeasuredColumns {
        let (family, size) = (&look.font_family, look.font_size);
        let width_of = |text: &str| measured_width(window, family, size, text);
        let columns = columns(rows, look.is_split, width_of("0"), row_height(size));
        let advances = AsciiAdvances::of(family, size, window);
        let text_widths = columns
            .iter()
            .map(|column| {
                let lines = column.rows.iter().map(|row| row.text.as_ref());
                widest_line(lines, advances, width_of)
            })
            .collect();
        MeasuredColumns {
            rows: rows.clone(),
            look,
            columns,
            text_widths,
        }
    }

    pub(super) fn are_of(&self, rows: &Arc<FileRows>, look: &ColumnsLook) -> bool {
        Arc::ptr_eq(&self.rows, rows) && self.look == *look
    }

    /// The furthest the columns scroll, together, with `width` between them.
    pub(super) fn furthest_offset_x(&self, width: f32) -> f32 {
        let column_width = width / self.columns.len().max(1) as f32;
        let last = self.columns.len().saturating_sub(1);
        self.columns
            .iter()
            .zip(&self.text_widths)
            .enumerate()
            .map(|(position, (column, text_width))| {
                let divider = if position < last {
                    SPLIT_DIVIDER_WIDTH
                } else {
                    0.0
                };
                let text_area = column_width - divider - column.gutter_width;
                text_width.ceil() + ROOM_AFTER_TEXT - text_area
            })
            .fold(0.0, f32::max)
    }
}

/// How wide a font's printable ASCII characters are.
#[derive(Clone, Copy)]
struct AsciiAdvances {
    widest: f32,
    is_fixed_pitch: bool,
}

impl AsciiAdvances {
    fn of(family: &SharedString, size: f32, window: &Window) -> AsciiAdvances {
        let text_system = window.text_system();
        let font = text_system.resolve_font(&gpui::font(family.clone()));
        let advances: Option<Vec<f32>> = (' '..='~')
            .map(|character| {
                let advance = text_system.advance(font, px(size), character).ok()?;
                Some(f32::from(advance.width))
            })
            .collect();
        let Some(advances) = advances else {
            return AsciiAdvances {
                widest: size,
                is_fixed_pitch: false,
            };
        };
        let widest = advances.iter().copied().fold(0.0, f32::max);
        let narrowest = advances.iter().copied().fold(f32::INFINITY, f32::min);
        AsciiAdvances {
            widest,
            is_fixed_pitch: widest - narrowest < FIXED_PITCH_TOLERANCE,
        }
    }
}

/// How wide the widest of `lines` is drawn. Measuring is slow, so a plain line
/// in a fixed-pitch font is counted, and one that could not be widest is skipped.
fn widest_line<'a>(
    lines: impl Iterator<Item = &'a str>,
    advances: AsciiAdvances,
    width_of: impl Fn(&str) -> f32,
) -> f32 {
    let mut widest: f32 = 0.0;
    let mut unmeasured: Vec<(f32, &str)> = Vec::new();
    for line in lines {
        let plain_count = line.bytes().filter(|it| matches!(it, b' '..=b'~')).count();
        let is_plain = plain_count == line.len();
        if is_plain && advances.is_fixed_pitch {
            widest = widest.max(plain_count as f32 * advances.widest);
            continue;
        }
        let other_count = if is_plain {
            0
        } else {
            line.encode_utf16().count() - plain_count
        };
        let bound = plain_count as f32 + other_count as f32 * WIDEST_UNIT_IN_ASCII_ADVANCES;
        unmeasured.push((bound * advances.widest, line));
    }
    unmeasured.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    for (bound, line) in unmeasured {
        if bound <= widest {
            break;
        }
        widest = widest.max(width_of(line));
    }
    widest
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{Entity, TestAppContext, VisualTestContext, point};
    use multishell_core::model::review_comment::DiffSide;
    use multishell_daemon::{DiffLine, LineKind};

    use super::super::diff_view::gutter_width;
    use super::super::file_tab::tests::{list_top, shown_tab};
    use super::super::file_tab::{FileTab, Shown};
    use super::super::wheel_axis::tests::swipe;
    use super::*;

    const FONT_SIZE: f32 = 12.0;
    /// What the test platform's text system advances a character by.
    const CHARACTER_WIDTH: f32 = FONT_SIZE * 0.6;
    const TAB_WIDTH: f32 = 450.0;

    fn rows_of(text: &str, count: u32) -> FileRows {
        let lines: Vec<DiffLine> = (1..=count)
            .map(|line| DiffLine::new(LineKind::Context, Some(line), Some(line), text))
            .collect();
        FileRows::build(&lines, false, false, &mut |_, _| Vec::new())
    }

    fn narrow_tab_of<'a>(
        text: &str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<FileTab>, &'a mut VisualTestContext) {
        let (view, cx) = shown_tab(cx);
        let rows = rows_of(text, 200);
        view.update(cx, |view, cx| {
            view.set_width(TAB_WIDTH);
            view.shown = Shown::Text(Arc::new(rows));
            cx.notify();
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn gutter(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> f32 {
        view.read_with(cx, |view, _| {
            let Shown::Text(rows) = &view.shown else {
                return 0.0;
            };
            gutter_width(
                &rows.unified,
                DiffSide::OnDisk,
                CHARACTER_WIDTH,
                row_height(FONT_SIZE),
            )
        })
    }

    fn swipe_rows(moves: &[(f32, f32)], cx: &mut VisualTestContext) {
        swipe(point(px(200.0), px(150.0)), moves, cx);
    }

    fn offset_x(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> f32 {
        view.read_with(cx, |view, _| view.offset_x)
    }

    fn assert_near(found: f32, expected: f32) {
        assert!((found - expected).abs() < 1.5, "{found} for {expected}");
    }

    #[gpui::test]
    fn in_a_narrow_group_a_long_line_scrolls_until_its_end_and_the_room_after_it_show(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = narrow_tab_of(&"x".repeat(100), cx);
        let text_area = TAB_WIDTH - gutter(&view, cx);

        swipe_rows(&[(-5_000.0, 0.0)], cx);

        let text = 100.0 * CHARACTER_WIDTH;
        assert_near(offset_x(&view, cx), text + ROOM_AFTER_TEXT - text_area);
    }

    #[gpui::test]
    fn a_line_of_wide_characters_scrolls_to_its_end_as_drawn(cx: &mut TestAppContext) {
        let (view, cx) = narrow_tab_of(&"\u{1F600}".repeat(100), cx);
        let text_area = TAB_WIDTH - gutter(&view, cx);

        swipe_rows(&[(-5_000.0, 0.0)], cx);

        let text = 200.0 * CHARACTER_WIDTH;
        assert_near(offset_x(&view, cx), text + ROOM_AFTER_TEXT - text_area);
    }

    #[gpui::test]
    fn a_slanted_swipe_down_scrolls_the_rows_and_leaves_the_text_where_it_is(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = narrow_tab_of(&"x".repeat(400), cx);

        swipe_rows(&[(-9.0, -40.0), (-12.0, -8.0)], cx);

        assert_eq!(offset_x(&view, cx), 0.0);
        assert!(list_top(&view, cx) <= -40.0);
    }

    #[gpui::test]
    fn a_slanted_swipe_sideways_moves_the_text_and_leaves_the_rows_where_they_are(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = narrow_tab_of(&"x".repeat(400), cx);

        swipe_rows(&[(-40.0, -9.0), (-8.0, -12.0)], cx);

        assert_eq!(offset_x(&view, cx), 48.0);
        assert_eq!(list_top(&view, cx), 0.0);
    }

    #[gpui::test]
    fn the_columns_are_kept_between_draws_and_let_go_as_the_tab_is_hidden(cx: &mut TestAppContext) {
        let (view, cx) = narrow_tab_of("alpha", cx);
        let drawn_rows = |cx: &mut VisualTestContext| {
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                let measured = view.measured_columns.as_ref().unwrap();
                measured.columns[0].rows.clone()
            })
        };
        let first = drawn_rows(cx);
        assert!(Arc::ptr_eq(&first, &drawn_rows(cx)));

        view.update(cx, |view, cx| {
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
        });

        assert!(view.read_with(cx, |view, _| view.measured_columns.is_none()));
    }

    #[gpui::test]
    fn columns_are_of_one_read_font_and_layout(cx: &mut TestAppContext) {
        let (_view, cx) = narrow_tab_of("alpha", cx);
        let (rows, read_again) = (Arc::new(rows_of("a", 1)), Arc::new(rows_of("a", 1)));
        let look = ColumnsLook {
            font_family: "Menlo".into(),
            font_size: FONT_SIZE,
            is_split: false,
        };
        let measured = cx.update(|window, _| MeasuredColumns::new(&rows, look.clone(), window));

        assert!(measured.are_of(&rows, &look));
        assert!(!measured.are_of(&read_again, &look));
        let (mut family, mut size, mut split) = (look.clone(), look.clone(), look);
        family.font_family = "Monaco".into();
        size.font_size = 14.0;
        split.is_split = true;
        for other in [family, size, split] {
            assert!(!measured.are_of(&rows, &other), "{other:?}");
        }
    }

    const WIDE: &str = "\u{6F22}";

    fn measured(lines: &[&str], advances: AsciiAdvances) -> (f32, Vec<String>) {
        let asked = RefCell::new(Vec::new());
        let widest = widest_line(lines.iter().copied(), advances, |text| {
            asked.borrow_mut().push(text.to_owned());
            (text.chars().count() + text.matches(WIDE).count()) as f32 * 10.0
        });
        (widest, asked.into_inner())
    }

    #[test]
    fn only_a_line_that_could_be_the_widest_is_measured() {
        let fixed = AsciiAdvances {
            widest: 10.0,
            is_fixed_pitch: true,
        };
        let (two_wide, three_wide) = (WIDE.repeat(2), WIDE.repeat(3));

        let (widest, asked) = measured(&["abcdefghijkl", &two_wide, &three_wide], fixed);
        assert_eq!((widest, asked), (120.0, vec![three_wide]));

        let (widest, _) = measured(&["abc", &two_wide], fixed);
        assert_eq!(widest, 40.0);
    }

    #[test]
    fn a_proportional_fonts_plain_lines_are_measured_too() {
        let proportional = AsciiAdvances {
            widest: 15.0,
            is_fixed_pitch: false,
        };

        let (widest, asked) = measured(&["abcd", "ab"], proportional);

        assert_eq!((widest, asked), (40.0, vec!["abcd".to_owned()]));
    }
}
