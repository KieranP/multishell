use std::ops::Range;

use libghostty_vt::error::Error;
use libghostty_vt::grid_ref::GridRef;
use libghostty_vt::point::{Coordinate, Point, Space};
use libghostty_vt::screen::CellWide;

use super::{GridPoint, Screen};
use crate::terminal::links::{LinkCell, LinkTarget, PaneLink, link_range};

/// Most targets fit; a longer one is read again at the size libghostty asks.
const HYPERLINK_LENGTH: usize = 512;
/// A cell's character and its marks; no link holds a longer cluster, so one
/// is read as a character that ends it.
const CLUSTER_LENGTH: usize = 16;
const TOP_LEFT: Coordinate = Coordinate { x: 0, y: 0 };

/// A soft-wrapped line's text, and the cell each piece of it came from.
#[derive(Default)]
struct LineText {
    text: String,
    cells: Vec<(Range<usize>, Coordinate)>,
}

impl Screen {
    /// The link under `point`: an OSC 8 one before one read from the text, as
    /// in Ghostty.
    pub(crate) fn link_at(&self, point: GridPoint) -> Option<PaneLink> {
        self.hyperlink_at(point)
            .or_else(|| self.printed_link_at(point))
    }

    fn hyperlink_at(&self, point: GridPoint) -> Option<PaneLink> {
        let target = hyperlink(self.terminal.grid_ref(point.viewport()).ok()?)?;
        let mut cells = Vec::new();
        for row in 0..self.size.rows {
            let cell_ref = |column| {
                let place = Coordinate {
                    x: column,
                    y: u32::from(row),
                };
                self.terminal.grid_ref(Point::Viewport(place)).ok()
            };
            let has_hyperlink = cell_ref(0)
                .and_then(|first| first.row().ok()?.has_hyperlink().ok())
                .unwrap_or(false);
            if has_hyperlink {
                let columns = 0..self.size.columns;
                cells.extend(
                    columns
                        .filter(|column| {
                            cell_ref(*column).and_then(hyperlink).as_ref() == Some(&target)
                        })
                        .map(|column| LinkCell { column, row }),
                );
            }
        }
        Some(PaneLink {
            target: LinkTarget::Hyperlink(target),
            cells,
        })
    }

    fn printed_link_at(&self, point: GridPoint) -> Option<PaneLink> {
        if !self.settings.link_url {
            return None;
        }
        let pointed = self.terminal.grid_ref(point.viewport()).ok()?;
        let place = self.screen_place(pointed)?;
        let line = self.line_text(pointed)?;
        let (under, _) = line.cells.iter().find(|(_, cell)| *cell == place)?;
        let link = link_range(&line.text, under.start)?;
        let top = self.screen_place(self.terminal.grid_ref(Point::Viewport(TOP_LEFT)).ok()?)?;
        let in_view = |cell: &Coordinate| {
            let row = u16::try_from(cell.y.checked_sub(top.y)?).ok()?;
            let column = cell.x;
            (row < self.size.rows).then_some(LinkCell { column, row })
        };
        let covered = line
            .cells
            .iter()
            .filter(|(text, _)| link.contains(&text.start));
        Some(PaneLink {
            cells: covered.filter_map(|(_, cell)| in_view(cell)).collect(),
            target: LinkTarget::Printed(line.text[link].to_owned()),
        })
    }

    /// The soft-wrapped line through `pointed`, stopping where the shell says
    /// its prompt does, so a prompt joins no text beside it.
    fn line_text(&self, pointed: GridRef<'_>) -> Option<LineText> {
        let line = self
            .terminal
            .select_line(pointed)
            .with_whitespace(&[])
            .with_semantic_prompt_boundary(true)
            .finish()
            .ok()??;
        let (start, end) = (
            self.screen_place(line.start())?,
            self.screen_place(line.end())?,
        );
        let mut read = LineText::default();
        for y in start.y..=end.y {
            let first = if y == start.y { start.x } else { 0 };
            let last = if y == end.y {
                end.x
            } else {
                self.size.columns.saturating_sub(1)
            };
            for x in first..=last {
                let cell = Coordinate { x, y };
                read.push(self.terminal.grid_ref(Point::Screen(cell)).ok()?, cell);
            }
        }
        Some(read)
    }

    /// Counted from the scrollback's top, so rows out of view have a place.
    fn screen_place(&self, cell: GridRef<'_>) -> Option<Coordinate> {
        self.terminal
            .point_from_grid_ref(cell, Space::Screen)
            .ok()
            .flatten()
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

/// The target an OSC 8 sequence gave the cell; one not UTF-8 is none.
fn hyperlink(cell_ref: GridRef<'_>) -> Option<String> {
    if !cell_ref.cell().ok()?.has_hyperlink().ok()? {
        return None;
    }
    let mut target = vec![0; HYPERLINK_LENGTH];
    let length = match cell_ref.hyperlink_uri(&mut target) {
        Err(Error::OutOfSpace { required }) => {
            target.resize(required, 0);
            cell_ref.hyperlink_uri(&mut target)
        }
        read => read,
    }
    .ok()?;
    target.truncate(length);
    String::from_utf8(target).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::links::underline;
    use crate::terminal::screen::tests::screen_of;
    use libghostty_vt::style::Underline;
    use libghostty_vt::terminal::ScrollViewport;

    fn at(column: u16, row: u16) -> GridPoint {
        GridPoint {
            column,
            row,
            x: f64::from(column) * 8.0 + 4.0,
            y: f64::from(row) * 16.0 + 8.0,
        }
    }

    fn printed(text: &str) -> LinkTarget {
        LinkTarget::Printed(text.to_owned())
    }

    fn cells(row: u16, columns: Range<u16>) -> Vec<LinkCell> {
        columns.map(|column| LinkCell { column, row }).collect()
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
        assert_eq!(screen.link_at(at(2, 1)), None);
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
        let mut frame = screen.frame().clone();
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
}
