//! Finding text in the pane's screen and scrollback with the engine's own
//! search, a slice at a time. See docs/design/terminals/find.md.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use libghostty_vt::Terminal;
use libghostty_vt::error::Error;
use libghostty_vt::grid_ref::TrackedGridRef;
use libghostty_vt::point::{Point, Space};
use libghostty_vt::search::{MatchBuffer, Search, Status};
use libghostty_vt::selection::Selection;
use multishell_core::shared::cycle_direction::CycleDirection;

use super::Screen;
use super::places::{screen_place, top_row_in_view};
use crate::frame::{CellWidth, Frame};
use crate::terminal_colors::SearchColors;

pub(super) struct Find {
    search: Search<'static>,
    matches: MatchBuffer,
    selected: Option<SelectedMatch>,
    /// Dropped by whatever may move a match.
    count: Option<FindCount>,
    above_selected: Option<MatchesAbove>,
}

/// How many matches are above the selected one, in rows that have left the
/// screen. No output changes those, so the engine's whole list is read once.
struct MatchesAbove {
    selected_start: (u32, u16),
    columns: u16,
    count: usize,
}

/// The engine names its selected match only as it selects it, so its start
/// is tracked here.
struct SelectedMatch {
    start: TrackedGridRef<'static>,
    is_on_alternate_screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindCount {
    pub total: usize,
    /// From the match nearest the prompt, 0, up the scrollback.
    pub selected: Option<usize>,
}

/// A match's cells in one row in view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindHighlight {
    row: usize,
    columns: Range<usize>,
    is_selected: bool,
}

impl Find {
    fn new(screen: &Screen) -> Result<Find, Error> {
        Ok(Find {
            search: Search::new(&screen.terminal)?,
            matches: MatchBuffer::new(),
            selected: None,
            count: None,
            above_selected: None,
        })
    }

    /// The index of the match that starts at `start`, the newest being 0.
    fn place_from_the_prompt(
        &mut self,
        start: (u32, u16),
        terminal: &Terminal<'_>,
    ) -> Option<usize> {
        let matches = self.search.matches(terminal, &mut self.matches);
        let matches: Vec<Selection<'_>> = matches.ok()?.collect();
        let place = |found: &Selection<'_>| {
            screen_place(terminal, found.start()).map(|start| (start.y, start.x))
        };
        // Newest first, so places fall as indices rise.
        matches
            .binary_search_by(|found| Some(start).cmp(&place(found)))
            .ok()
    }
}

impl Screen {
    /// Text differing only in ASCII case finds the same, so the selected
    /// match stands. An empty one ends the find.
    pub fn set_find_text(&mut self, text: &str) -> Result<(), Error> {
        if text.is_empty() {
            self.end_find();
            return Ok(());
        }
        let mut find = match self.find.take() {
            Some(find) => find,
            None => Find::new(self)?,
        };
        let is_same = find
            .search
            .needle()?
            .is_some_and(|current| current.eq_ignore_ascii_case(text.as_bytes()));
        if !is_same {
            find.selected = None;
        }
        find.count = None;
        find.above_selected = None;
        find.search.set_needle(&mut self.terminal, text)?;
        self.find = Some(find);
        Ok(())
    }

    pub fn end_find(&mut self) {
        self.find = None;
    }

    /// Catches the find up with the terminal for about `budget`; whether
    /// more is left to read.
    pub fn advance_find(&mut self, budget: Duration) -> Result<bool, Error> {
        let Some(find) = &mut self.find else {
            return Ok(false);
        };
        let started = Instant::now();
        find.count = None;
        find.search.feed(&self.terminal)?;
        loop {
            match find.search.tick()? {
                Status::Complete => return Ok(false),
                Status::FeedRequired => find.search.feed(&self.terminal)?,
                _ => {}
            }
            if started.elapsed() >= budget {
                return Ok(true);
            }
        }
    }

    /// Next walks towards the prompt, which the engine calls previous. With
    /// nothing selected either way lands on the match nearest the prompt.
    pub fn step_find(&mut self, direction: CycleDirection) -> Result<(), Error> {
        let has_selected = self.find_count().is_some_and(|it| it.selected.is_some());
        let is_on_alternate_screen = self.is_alternate_screen();
        let Some(find) = &mut self.find else {
            return Ok(());
        };
        let found = match direction {
            CycleDirection::Next if has_selected => find.search.select_prev(&self.terminal)?,
            _ => find.search.select_next(&self.terminal)?,
        };
        let start = match &found {
            Some(found) => self
                .terminal
                .point_from_grid_ref(found.selection()?.start(), Space::Screen)?,
            None => None,
        };
        find.selected = match start {
            Some(start) => Some(SelectedMatch {
                start: self.terminal.track_grid_ref(Point::Screen(start))?,
                is_on_alternate_screen,
            }),
            None => None,
        };
        find.count = None;
        self.mark_frame_stale();
        Ok(())
    }

    /// `None` with no find text. The total grows while `advance_find` has
    /// more to read.
    pub fn find_count(&mut self) -> Option<FindCount> {
        let selected_start = self.selected_match_start();
        let is_settled = selected_start.is_some_and(|start| self.is_settled_above(start));
        let find = self.find.as_mut()?;
        if find.count.is_none() {
            let total = find.search.total_matches().unwrap_or(0);
            let columns = self.size.columns;
            let known = find.above_selected.take().filter(|it| {
                is_settled && Some(it.selected_start) == selected_start && it.columns == columns
            });
            let selected = match (&known, selected_start) {
                (Some(above), _) => total.checked_sub(above.count + 1),
                (None, Some(start)) => find.place_from_the_prompt(start, &self.terminal),
                (None, None) => None,
            };
            find.above_selected = selected_start.filter(|_| is_settled).zip(selected).map(
                |(selected_start, selected)| MatchesAbove {
                    selected_start,
                    columns,
                    count: total.saturating_sub(selected + 1),
                },
            );
            find.count = Some(FindCount { total, selected });
        }
        find.count
    }

    /// Whether the match at `start` and all above it are off the screen, where
    /// no output reaches them, and the engine has read them all.
    fn is_settled_above(&self, (row, _): (u32, u16)) -> bool {
        let Some(find) = &self.find else {
            return false;
        };
        let find_text = find.search.needle().ok().flatten().unwrap_or_default();
        let most_rows = find_text.len() / usize::from(self.size.columns).max(1) + 2;
        let rows_off_screen = self.terminal.scrollback_rows().unwrap_or(0);
        matches!(find.search.status(), Ok(Status::Complete))
            && (row as usize).saturating_add(most_rows) <= rows_off_screen
    }

    /// Its row and column in the scrollback; `None` where it was pruned or
    /// is on the other screen.
    fn selected_match_start(&self) -> Option<(u32, u16)> {
        let selected = self.find.as_ref()?.selected.as_ref()?;
        if selected.is_on_alternate_screen != self.is_alternate_screen() {
            return None;
        }
        let start = selected.start.point(Space::Screen).ok()??;
        Some((start.y, start.x))
    }

    /// The matches in view, the engine reading only what is there now.
    pub fn find_highlights(&mut self) -> Vec<FindHighlight> {
        let selected_start = self.selected_match_start();
        let Some(find) = &mut self.find else {
            return Vec::new();
        };
        if find.search.feed(&self.terminal).is_err() {
            return Vec::new();
        }
        let Ok(matches) = find
            .search
            .viewport_matches(&self.terminal, &mut find.matches)
        else {
            return Vec::new();
        };
        let place = |grid_ref| screen_place(&self.terminal, grid_ref);
        let Some(top) = top_row_in_view(&self.terminal) else {
            return Vec::new();
        };
        let in_view = top..top.saturating_add(u32::from(self.size.rows));
        let columns = usize::from(self.size.columns);
        let mut highlights = Vec::new();
        for found in matches {
            let (Some(start), Some(end)) = (place(found.start()), place(found.end())) else {
                continue;
            };
            let is_selected = selected_start == Some((start.y, start.x));
            for row in start.y.max(in_view.start)..=end.y.min(in_view.end.saturating_sub(1)) {
                let from = if row == start.y { start.x.into() } else { 0 };
                let to = if row == end.y {
                    usize::from(end.x) + 1
                } else {
                    columns
                };
                highlights.push(FindHighlight {
                    row: (row - in_view.start) as usize,
                    columns: from..to,
                    is_selected,
                });
            }
        }
        highlights
    }
}

/// Over a cell's own colours but under the user's selection, as Ghostty does.
pub fn show_highlights(frame: &mut Frame, highlights: &[FindHighlight], colors: &SearchColors) {
    for highlight in highlights {
        let Some(row) = frame.rows.get_mut(highlight.row) else {
            continue;
        };
        let last = highlight.columns.end.checked_sub(1);
        let ends_in_wide = last
            .and_then(|column| row.cells.get(column))
            .is_some_and(|cell| cell.width == CellWidth::Wide);
        let cells = Arc::make_mut(row).cells.iter_mut();
        let matched = cells
            .skip(highlight.columns.start)
            .take(highlight.columns.len() + usize::from(ends_in_wide));
        for cell in matched.filter(|cell| !cell.is_selected) {
            let (background, foreground) = if highlight.is_selected {
                (colors.selected_background, colors.selected_foreground)
            } else {
                (colors.background, colors.foreground)
            };
            cell.background = Some(background);
            cell.foreground = foreground;
            cell.background_stays_solid = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use multishell_core::shared::terminal::TerminalSize;
    use multishell_ui::theme::default_theme;

    use super::*;
    use crate::config::TerminalSettings;
    use crate::frame::FrameRow;
    use crate::screen::tests::{screen_of, top_row_text};
    use crate::terminal_colors::TerminalColors;

    const NO_LIMIT: Duration = Duration::from_secs(60);

    fn screen_finding(text: &str, output: &str) -> Screen {
        let mut screen = screen_of(20, 4, &TerminalSettings::default());
        screen.write(output.as_bytes());
        screen.set_find_text(text).unwrap();
        catch_up(&mut screen);
        screen
    }

    fn catch_up(screen: &mut Screen) {
        assert!(!screen.advance_find(NO_LIMIT).unwrap());
    }

    fn counted(screen: &mut Screen) -> (usize, Option<usize>) {
        let count = screen.find_count().unwrap();
        (count.total, count.selected)
    }

    fn step(screen: &mut Screen, direction: CycleDirection) -> Option<usize> {
        screen.step_find(direction).unwrap();
        counted(screen).1
    }

    fn lines(count: usize) -> String {
        (0..count).map(|line| format!("line {line}\r\n")).collect()
    }

    #[test]
    fn a_find_counts_the_scrollback_whatever_its_ascii_case_and_selects_nothing() {
        let mut screen = screen_finding("LINE", &lines(50));
        assert_eq!(counted(&mut screen), (50, None));
        assert_eq!(top_row_text(&mut screen), "line 47");
    }

    #[test]
    fn the_first_step_either_way_lands_nearest_the_prompt_and_next_then_wraps_to_the_top() {
        for first in [CycleDirection::Next, CycleDirection::Previous] {
            let mut screen = screen_finding("line", &lines(50));
            assert_eq!(step(&mut screen, first), Some(0));
            assert_eq!(top_row_text(&mut screen), "line 47");
        }
        let mut screen = screen_finding("line", &lines(50));
        step(&mut screen, CycleDirection::Next);
        assert_eq!(step(&mut screen, CycleDirection::Next), Some(49));
        assert_eq!(top_row_text(&mut screen), "line 0");
        assert_eq!(step(&mut screen, CycleDirection::Next), Some(48));
        assert_eq!(step(&mut screen, CycleDirection::Previous), Some(49));
    }

    #[test]
    fn output_after_a_step_is_counted_and_keeps_the_selected_match() {
        let mut screen = screen_finding("line", &lines(50));
        step(&mut screen, CycleDirection::Next);
        step(&mut screen, CycleDirection::Previous);
        assert_eq!(counted(&mut screen), (50, Some(1)));

        screen.write(lines(3).as_bytes());
        catch_up(&mut screen);

        assert_eq!(counted(&mut screen), (53, Some(4)));
    }

    #[test]
    fn text_differing_in_case_keeps_the_selected_match_and_other_text_drops_it() {
        let mut screen = screen_finding("line", &lines(5));
        step(&mut screen, CycleDirection::Next);
        screen.set_find_text("Line").unwrap();
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (5, Some(0)));
        screen.set_find_text("line 3").unwrap();
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (1, None));
    }

    #[test]
    fn the_other_screen_has_its_own_matches_and_the_first_selection_comes_back() {
        let mut screen = screen_finding("line", &lines(5));
        step(&mut screen, CycleDirection::Next);

        screen.write(b"\x1b[?1049h\x1b[Hline line");
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (2, None));

        screen.write(b"\x1b[?1049l");
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (5, Some(0)));
    }

    #[test]
    fn a_selected_match_written_over_is_selected_no_longer() {
        let mut screen = screen_finding("hit", "hit\r\nhit");
        step(&mut screen, CycleDirection::Next);
        screen.write(b"\r\x1b[K");
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (1, None));
    }

    #[test]
    fn a_selected_match_stays_selected_as_the_pane_narrows_and_rewraps() {
        let mut screen = screen_finding("line", &lines(50));
        step(&mut screen, CycleDirection::Next);
        step(&mut screen, CycleDirection::Previous);
        let narrower = TerminalSize {
            columns: 6,
            ..screen.size()
        };
        screen.resize(narrower).unwrap();
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (50, Some(1)));
    }

    fn count_read_anew(screen: &mut Screen) -> (usize, Option<usize>) {
        let find = screen.find.as_mut().unwrap();
        find.count = None;
        find.above_selected = None;
        counted(screen)
    }

    fn reads_every_match(screen: &mut Screen) -> bool {
        let find = screen.find.as_mut().unwrap();
        find.count = None;
        find.matches = MatchBuffer::new();
        screen.find_count();
        let unread = format!("{:?}", MatchBuffer::new());
        format!("{:?}", screen.find.as_ref().unwrap().matches) != unread
    }

    fn step_up(screen: &mut Screen, steps: usize) {
        for _ in 0..steps {
            step(screen, CycleDirection::Previous);
        }
    }

    #[test]
    fn output_after_a_match_off_the_screen_is_selected_has_no_earlier_match_read_again() {
        let mut screen = screen_finding("line", &lines(50));
        step_up(&mut screen, 2);
        assert!(reads_every_match(&mut screen));
        step_up(&mut screen, 19);

        screen.write(lines(3).as_bytes());
        catch_up(&mut screen);

        assert!(!reads_every_match(&mut screen));
        assert_eq!(counted(&mut screen), (53, Some(23)));
    }

    #[test]
    fn a_match_off_the_screen_keeps_its_place_whatever_is_printed_erased_or_resized() {
        let settings = TerminalSettings {
            scrollback_lines: Some(400),
            ..TerminalSettings::default()
        };
        let mut screen = screen_of(20, 4, &settings);
        screen.write(lines(300).as_bytes());
        screen.set_find_text("line").unwrap();
        catch_up(&mut screen);
        step_up(&mut screen, 101);
        let many = lines(200);
        let outputs = [
            "line line\r\n",
            "\x1b[Hline\x1b[K",
            "\x1b[2J",
            "\x1b[H\x1b[2Kline line",
            many.as_str(),
            "\x1b[2;3r\x1bM\x1bMline\x1b[r",
            "\x1b[?1049hline",
            "\x1b[?1049l",
        ];
        let mut placed = 0;
        for turn in 0..60 {
            screen.write(outputs[turn % outputs.len()].as_bytes());
            if turn % 13 == 12 {
                let size = TerminalSize {
                    columns: [6, 20, 33][turn % 3],
                    rows: [4, 9][turn % 2],
                    ..screen.size()
                };
                screen.resize(size).unwrap();
            }
            catch_up(&mut screen);
            let count = counted(&mut screen);
            assert_eq!(count, count_read_anew(&mut screen), "turn {turn}");
            assert_eq!(count, counted(&mut screen), "turn {turn}");
            placed += usize::from(count.1.is_some());
        }
        assert!(placed > 10, "{placed}");
        assert_eq!(counted(&mut screen).1, None);
    }

    #[test]
    fn an_empty_text_ends_the_find() {
        let mut screen = screen_finding("line", &lines(5));
        screen.set_find_text("").unwrap();
        assert_eq!(screen.find_count(), None);
        assert!(screen.find_highlights().is_empty());
    }

    #[test]
    fn a_long_scrollback_is_read_in_slices_and_ends_at_the_same_count() {
        let mut screen = screen_of(20, 4, &TerminalSettings::default());
        screen.write(lines(5_000).as_bytes());
        screen.set_find_text("line").unwrap();
        assert!(screen.advance_find(Duration::ZERO).unwrap());
        let mut slices = 1;
        while screen.advance_find(Duration::ZERO).unwrap() {
            slices += 1;
            assert!(slices < 100_000);
        }
        assert_eq!(counted(&mut screen), (5_000, None));
    }

    fn first_row_highlighted(screen: &mut Screen, colors: &TerminalColors) -> Arc<FrameRow> {
        let highlights = screen.find_highlights();
        let mut frame = screen.frame();
        show_highlights(&mut frame, &highlights, &colors.search);
        frame.rows.remove(0)
    }

    #[test]
    fn matches_in_view_are_lit_the_selected_one_apart_and_the_users_selection_over_both() {
        let mut screen = screen_finding("hit", "hit miss hit");
        step(&mut screen, CycleDirection::Next);
        catch_up(&mut screen);
        let colors = TerminalColors::new(default_theme(), &TerminalSettings::default());
        let lit = |screen: &mut Screen| {
            let cells = &first_row_highlighted(screen, &colors).cells;
            [0, 4, 9, 11, 12].map(|column: usize| cells[column].background)
        };
        let matched = Some(colors.search.background);
        let selected = Some(colors.search.selected_background);
        assert_eq!(lit(&mut screen), [matched, None, selected, selected, None]);

        screen.select_all();

        let chosen = Some(colors.selection_background);
        assert_eq!(lit(&mut screen)[..4], [chosen; 4]);
    }

    #[test]
    fn a_match_ending_in_a_wide_character_lights_both_its_halves() {
        let mut screen = screen_finding("中", "b中文ab");
        let colors = TerminalColors::new(default_theme(), &TerminalSettings::default());
        let cells = &first_row_highlighted(&mut screen, &colors).cells;

        assert_eq!(
            [0, 1, 2, 3].map(|column: usize| cells[column].background.is_some()),
            [false, true, true, false]
        );
    }

    #[test]
    fn a_match_keeps_its_background_solid() {
        let mut screen = screen_finding("marker", "a marker");
        let colors = TerminalColors::new(default_theme(), &TerminalSettings::default());
        let cells = &first_row_highlighted(&mut screen, &colors).cells;

        assert_eq!(
            [0, 2].map(|column: usize| cells[column].background_stays_solid),
            [false, true]
        );
    }

    #[test]
    fn a_match_over_a_soft_wrap_is_lit_on_both_rows() {
        let mut screen = screen_finding("marker", &format!("{}marker", "x".repeat(17)));
        let highlights = screen.find_highlights();
        let lit: Vec<(usize, Range<usize>)> = highlights
            .into_iter()
            .map(|it| (it.row, it.columns))
            .collect();
        assert_eq!(lit, [(0, 17..20), (1, 0..3)]);
    }

    #[test]
    fn a_match_that_starts_above_the_view_is_lit_where_it_shows() {
        let wrapped = format!("{}marker\r\n1\r\n2\r\n3", "x".repeat(17));
        let mut screen = screen_finding("marker", &wrapped);
        let highlights = screen.find_highlights();
        assert_eq!(
            highlights,
            [FindHighlight {
                row: 0,
                columns: 0..3,
                is_selected: false,
            }]
        );
    }
}
