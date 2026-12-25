use std::ops::Range;

use libghostty_vt::error::Error;
use libghostty_vt::grid_ref::GridRef;
use libghostty_vt::point::{Coordinate, Point};
use libghostty_vt::screen::CellWide;

use super::Screen;
use crate::grid_geometry::{GridCell, GridPoint};
use crate::links::{LinkTarget, PaneLink, UnreadEnds, link_range, may_be_cut_short, word_link};

/// Most targets fit; a longer one is read again at the size libghostty asks.
const HYPERLINK_LENGTH: usize = 512;
/// A cell's character and its marks; no link holds a longer cluster, so one
/// is read as a character that ends it.
const CLUSTER_LENGTH: usize = 16;
/// How far each side of the pointer a wrapped line is read. Whole, one of a
/// million cells takes 24 ms, and it is read at every repaint under Cmd.
const LINE_REACH: usize = 4096;

/// A soft-wrapped line's text around the pointer, and the cell each piece of
/// it came from.
#[derive(Default)]
struct LineText {
    text: String,
    cells: Vec<(Range<usize>, Coordinate)>,
    unread: UnreadEnds,
}

impl Screen {
    /// The link under `point`: an OSC 8 one before one read from the text, as
    /// in Ghostty.
    pub fn link_at(&self, point: GridPoint) -> Option<PaneLink> {
        self.hyperlink_at(point)
            .or_else(|| self.printed_link_at(point))
    }

    pub(super) fn printed_link_at(&self, point: GridPoint) -> Option<PaneLink> {
        self.text_link_at(point, |line, at| {
            let range = link_range(line, at)?;
            let target = LinkTarget::Printed(line[range.clone()].to_owned());
            Some((range, target))
        })
    }

    /// As `link_at`, with the words that read as links over a program holding
    /// the mouse: `names_a_file` judges those with no slash.
    pub fn link_over_program_at(
        &self,
        point: GridPoint,
        names_a_file: impl Fn(&str) -> bool,
    ) -> Option<PaneLink> {
        self.link_at(point)
            .or_else(|| self.text_link_at(point, |line, at| word_link(line, at, &names_a_file)))
    }

    fn hyperlink_at(&self, point: GridPoint) -> Option<PaneLink> {
        if !self.settings.link_osc8 {
            return None;
        }
        let mut buffer = vec![0; HYPERLINK_LENGTH];
        let pointed = self.terminal.grid_ref(point.cell.viewport()).ok()?;
        let target = str::from_utf8(hyperlink(pointed, &mut buffer)?).ok()?;
        let target = target.to_owned();
        let mut cells = Vec::new();
        for row in 0..self.size.rows {
            let cell_ref = |column| {
                let cell = GridCell { column, row };
                self.terminal.grid_ref(cell.viewport()).ok()
            };
            let has_hyperlink = cell_ref(0)
                .and_then(|first| first.row().ok()?.has_hyperlink().ok())
                .unwrap_or(false);
            if has_hyperlink {
                let columns = 0..self.size.columns;
                cells.extend(
                    columns
                        .filter(|column| {
                            let read =
                                cell_ref(*column).and_then(|cell| hyperlink(cell, &mut buffer));
                            read == Some(target.as_bytes())
                        })
                        .map(|column| GridCell { column, row }),
                );
            }
        }
        Some(PaneLink {
            target: LinkTarget::Hyperlink(target),
            cells,
        })
    }

    fn text_link_at(
        &self,
        point: GridPoint,
        find: impl Fn(&str, usize) -> Option<(Range<usize>, LinkTarget)>,
    ) -> Option<PaneLink> {
        if !self.settings.link_url {
            return None;
        }
        let pointed = self.terminal.grid_ref(point.cell.viewport()).ok()?;
        let place = self.screen_place(pointed)?;
        let line = self.line_text(place)?;
        let (under, _) = line.cells.iter().find(|(_, cell)| *cell == place)?;
        let (link, target) = find(&line.text, under.start)
            .filter(|(link, _)| !may_be_cut_short(&line.text, link, line.unread))?;
        let top_row = self.top_row_in_view()?;
        let in_view = |cell: &Coordinate| {
            let row = u16::try_from(cell.y.checked_sub(top_row)?).ok()?;
            let column = cell.x;
            (row < self.size.rows).then_some(GridCell { column, row })
        };
        let covered = line
            .cells
            .iter()
            .filter(|(text, _)| link.contains(&text.start));
        Some(PaneLink {
            cells: covered.filter_map(|(_, cell)| in_view(cell)).collect(),
            target,
        })
    }

    /// The soft-wrapped line through `pointed`, stopping where the shell says
    /// its prompt does, so a prompt joins no text beside it.
    fn line_text(&self, pointed: Coordinate) -> Option<LineText> {
        let cell_at = |place| self.terminal.grid_ref(Point::Screen(place)).ok();
        let content_at = |place| cell_at(place)?.cell().ok()?.semantic_content().ok();
        let goes_on_below = |y| {
            let row = cell_at(Coordinate { x: 0, y }).and_then(|first| first.row().ok());
            row.and_then(|row| row.is_wrapped().ok()).unwrap_or(false)
        };
        let content = content_at(pointed)?;
        let is_same_text = |place: &Coordinate| content_at(*place) == Some(content);
        let last_column = self.size.columns.saturating_sub(1);
        let before = |Coordinate { x, y }| {
            let place = match x.checked_sub(1) {
                Some(x) => Coordinate { x, y },
                None => Coordinate {
                    x: last_column,
                    y: y.checked_sub(1).filter(|above| goes_on_below(*above))?,
                },
            };
            Some(place).filter(is_same_text)
        };
        let after = |Coordinate { x, y }| {
            let place = if x < last_column {
                Coordinate { x: x + 1, y }
            } else if goes_on_below(y) {
                Coordinate { x: 0, y: y + 1 }
            } else {
                return None;
            };
            Some(place).filter(is_same_text)
        };
        let (start, is_start_unread) = furthest(pointed, before);
        let (end, is_end_unread) = furthest(pointed, after);
        let mut read = LineText {
            unread: UnreadEnds {
                start: is_start_unread,
                end: is_end_unread,
            },
            ..LineText::default()
        };
        let mut next = Some(start);
        while let Some(place) = next {
            read.push(cell_at(place)?, place);
            next = if place == end { None } else { after(place) };
        }
        Some(read)
    }
}

impl LineText {
    /// A wide character's second cell stands for the same text as its first.
    fn push(&mut self, cell_ref: GridRef<'_>, place: Coordinate) {
        let width = cell_ref.cell().and_then(|cell| cell.wide());
        if matches!(width, Ok(CellWide::SpacerTail | CellWide::SpacerHead)) {
            if let Some((text, _)) = self.cells.last().cloned() {
                self.cells.push((text, place));
            }
            return;
        }
        let start = self.text.len();
        let mut cluster = ['\0'; CLUSTER_LENGTH];
        match cell_ref.graphemes(&mut cluster) {
            Ok(0) => self.text.push(' '),
            Ok(length) => self.text.extend(&cluster[..length]),
            Err(_) => self.text.push(char::REPLACEMENT_CHARACTER),
        }
        self.cells.push((start..self.text.len(), place));
    }
}

/// The last place `next` leads to from `start` within `LINE_REACH` steps, and
/// whether it leads on past there.
fn furthest(
    start: Coordinate,
    next: impl Fn(Coordinate) -> Option<Coordinate>,
) -> (Coordinate, bool) {
    let mut place = start;
    for _ in 0..LINE_REACH {
        match next(place) {
            Some(further) => place = further,
            None => return (place, false),
        }
    }
    (place, next(place).is_some())
}

/// The target an OSC 8 sequence gave the cell, read into `buffer`, which grows
/// to hold it.
fn hyperlink<'a>(cell_ref: GridRef<'_>, buffer: &'a mut Vec<u8>) -> Option<&'a [u8]> {
    if !cell_ref.cell().ok()?.has_hyperlink().ok()? {
        return None;
    }
    let length = match cell_ref.hyperlink_uri(buffer) {
        Err(Error::OutOfSpace { required }) => {
            buffer.resize(required, 0);
            cell_ref.hyperlink_uri(buffer)
        }
        read => read,
    }
    .ok()?;
    buffer.get(..length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Setting, TerminalSettings};
    use crate::links::underline;
    use crate::screen::tests::screen_of;
    use libghostty_vt::style::Underline;
    use libghostty_vt::terminal::ScrollViewport;

    fn at(column: u16, row: u16) -> GridPoint {
        GridPoint {
            cell: GridCell { column, row },
            x: f64::from(column) * 8.0 + 4.0,
            y: f64::from(row) * 16.0 + 8.0,
        }
    }

    fn printed(text: &str) -> LinkTarget {
        LinkTarget::Printed(text.to_owned())
    }

    fn cells(row: u16, columns: Range<u16>) -> Vec<GridCell> {
        columns.map(|column| GridCell { column, row }).collect()
    }

    #[test]
    fn a_link_in_the_text_covers_its_own_cells_and_none_beside_it() {
        let mut screen = screen_of(40, 3, &TerminalSettings::default());
        screen.write(b"see https://example.com.");
        let link = screen.link_at(at(10, 0)).unwrap();
        assert_eq!(link.target, printed("https://example.com"));
        assert_eq!(link.cells, cells(0, 4..23));
        assert_eq!(screen.link_at(at(3, 0)), None);
        assert_eq!(screen.link_at(at(23, 0)), None);
        assert_eq!(screen.link_at(at(5, 2)), None);
    }

    #[test]
    fn a_link_wrapped_over_two_rows_is_one_link_from_either() {
        let mut screen = screen_of(12, 3, &TerminalSettings::default());
        screen.write(b"a https://example.com b");
        let link = screen.link_at(at(5, 0)).unwrap();
        assert_eq!(link.target, printed("https://example.com"));
        assert_eq!(link.cells, [cells(0, 2..12), cells(1, 0..9)].concat());
        assert_eq!(screen.link_at(at(5, 1)), Some(link));
    }

    #[test]
    fn a_wrapped_link_half_scrolled_out_of_view_keeps_its_whole_target() {
        let mut screen = screen_of(12, 2, &TerminalSettings::default());
        screen.write(b"a https://example.com b\r\nc");
        let link = screen.link_at(at(5, 0)).unwrap();
        assert_eq!(link.target, printed("https://example.com"));
        assert_eq!(link.cells, cells(0, 0..9));
        screen.scroll(ScrollViewport::Top);
        assert_eq!(screen.link_at(at(5, 0)).unwrap().cells.len(), 19);
    }

    #[test]
    fn a_line_ended_by_the_program_does_not_join_the_next_to_a_link() {
        let mut screen = screen_of(30, 3, &TerminalSettings::default());
        screen.write(b"https://example.com\r\n/path");
        let link = screen.link_at(at(5, 0)).unwrap();
        assert_eq!(link.target, printed("https://example.com"));
        assert_eq!(screen.link_at(at(2, 1)).unwrap().target, printed("/path"));
    }

    #[test]
    fn a_path_in_the_text_is_a_link_with_its_line_and_column() {
        let mut screen = screen_of(40, 2, &TerminalSettings::default());
        screen.write(b"error: src/main.rs:12:5, oh");
        let link = screen.link_at(at(10, 0)).unwrap();
        assert_eq!(link.target, printed("src/main.rs:12:5"));
        assert_eq!(link.cells, cells(0, 7..23));
        assert_eq!(screen.link_at(at(26, 0)), None);
    }

    #[test]
    fn a_link_within_a_line_longer_than_is_read_is_found_whole() {
        let mut screen = screen_of(200, 20, &TerminalSettings::default());
        screen.write("x ".repeat(LINE_REACH).as_bytes());
        screen.write(b"https://example.com/a");
        screen.write(" x".repeat(LINE_REACH).as_bytes());
        screen.scroll(ScrollViewport::Top);
        let (row, column) = (2 * LINE_REACH / 200, 2 * LINE_REACH % 200);
        screen.scroll(ScrollViewport::Delta(row as isize));
        let link = screen.link_at(at(column as u16 + 5, 0)).unwrap();
        assert_eq!(link.target, printed("https://example.com/a"));
    }

    #[test]
    fn a_link_that_may_go_on_past_what_is_read_of_its_line_is_not_shown() {
        let screen_with_link_of = |length| {
            let mut screen = screen_of(200, 50, &TerminalSettings::default());
            screen.write(b"https://example.com/");
            screen.write("a".repeat(length).as_bytes());
            screen
        };
        let long = screen_with_link_of(2 * LINE_REACH);
        assert_eq!(long.link_at(at(100, 10)), None);
        assert_eq!(long.link_at(at(100, 39)), None);
        let short = screen_with_link_of(LINE_REACH);
        assert!(short.link_at(at(100, 10)).is_some());
    }

    #[test]
    fn a_link_in_the_shells_prompt_takes_in_nothing_typed_after_it() {
        let mut screen = screen_of(40, 3, &TerminalSettings::default());
        screen.write(b"\x1b]133;A\x1b\\https://a.example/\x1b]133;B\x1b\\typed");
        let link = screen.link_at(at(5, 0)).unwrap();
        assert_eq!(link.target, printed("https://a.example/"));
    }

    #[test]
    fn a_wide_character_in_a_link_is_under_the_pointer_in_both_its_cells() {
        let mut screen = screen_of(40, 2, &TerminalSettings::default());
        screen.write("漢 http://a.jp/漢/b".as_bytes());
        let link = screen.link_at(at(17, 0)).unwrap();
        assert_eq!(link.target, printed("http://a.jp/漢/b"));
        assert_eq!(link.cells, cells(0, 3..19));
        assert_eq!(screen.link_at(at(16, 0)), Some(link));
    }

    #[test]
    fn a_hyperlink_is_found_by_its_target_and_covers_every_cell_naming_it() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        screen.write(b"\x1b]8;;file:///tmp/a\x1b\\one two\x1b]8;;\x1b\\ x\r\n");
        screen.write(b"\x1b]8;;file:///tmp/b\x1b\\other\x1b]8;;\x1b\\");
        let link = screen.link_at(at(3, 0)).unwrap();
        assert_eq!(link.target, LinkTarget::Hyperlink("file:///tmp/a".into()));
        assert_eq!(link.cells, cells(0, 0..7));
        assert_eq!(screen.link_at(at(7, 0)), None);
    }

    #[test]
    fn a_hyperlink_goes_over_a_link_its_text_reads_as() {
        let mut screen = screen_of(40, 3, &TerminalSettings::default());
        screen.write(b"\x1b]8;;https://evil.example\x1b\\https://example.com\x1b]8;;\x1b\\");
        assert_eq!(
            screen.link_at(at(3, 0)).unwrap().target,
            LinkTarget::Hyperlink("https://evil.example".into())
        );
    }

    #[test]
    fn a_hyperlinks_long_target_is_read_whole() {
        let mut screen = screen_of(20, 3, &TerminalSettings::default());
        let target = format!("file:///tmp/{}", "a".repeat(1500));
        screen.write(format!("\x1b]8;;{target}\x1b\\long\x1b]8;;\x1b\\").as_bytes());
        assert_eq!(
            screen.link_at(at(1, 0)).unwrap().target,
            LinkTarget::Hyperlink(target)
        );
    }

    #[test]
    fn a_hovered_link_is_underlined_and_twice_where_the_program_underlined_it() {
        let mut screen = screen_of(40, 2, &TerminalSettings::default());
        screen.write(b"a http\x1b[4m://b.jp\x1b[0m c");
        let link = screen.link_at(at(5, 0)).unwrap();
        let mut frame = screen.frame();
        underline(&mut frame, &link.cells);
        let lines: Vec<_> = frame.rows[0].cells[..14]
            .iter()
            .map(|cell| cell.underline)
            .collect();
        let expected = [
            vec![Underline::None; 2],
            vec![Underline::Single; 4],
            vec![Underline::Double; 7],
            vec![Underline::None],
        ];
        assert_eq!(lines, expected.concat());
        assert_eq!(screen.frame().rows[0].cells[2].underline, Underline::None);
    }

    #[test]
    fn link_url_off_finds_hyperlinks_alone() {
        let settings = TerminalSettings {
            link_url: false,
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(40, 3, &settings);
        screen.write(b"https://example.com \x1b]8;;file:///tmp/a\x1b\\a\x1b]8;;\x1b\\");
        assert_eq!(screen.link_at(at(3, 0)), None);
        assert!(screen.link_at(at(20, 0)).is_some());
    }

    #[test]
    fn link_osc8_off_in_the_users_file_finds_links_in_the_text_alone() {
        let read = TerminalSettings::from_settings(&[Setting::new("link-osc8", "false")]);
        let mut screen = screen_of(40, 3, &read.settings);
        screen.write(b"\x1b]8;;file:///tmp/a\x1b\\a https://example.com\x1b]8;;\x1b\\");
        assert_eq!(screen.link_at(at(0, 0)), None);
        assert_eq!(screen.link_over_program_at(at(0, 0), |_| false), None);
        let link = screen.link_at(at(5, 0)).unwrap();
        assert_eq!(link.target, printed("https://example.com"));
    }
}
