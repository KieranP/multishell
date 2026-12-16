//! Finding text in the pane's screen and scrollback with the engine's own
//! search, a slice at a time. See Docs/design/terminals/find.md.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use libghostty_vt::error::Error;
use libghostty_vt::grid_ref::TrackedGridRef;
use libghostty_vt::point::{Coordinate, Point, Space};
use libghostty_vt::search::{MatchBuffer, Search, Status};
use libghostty_vt::selection::Selection;
use multishell_core::shared::cycle_direction::CycleDirection;

use super::Screen;
use crate::terminal::frame::Frame;
use crate::terminal::terminal_colors::SearchColors;

pub(super) struct Find {
    search: Search<'static>,
    matches: MatchBuffer,
    selected: Option<SelectedMatch>,
    /// Dropped by whatever may move a match, as reading them all takes a while.
    count: Option<FindCount>,
}

/// The engine names its selected match only as it selects it, so its start
/// is tracked here.
struct SelectedMatch {
    start: TrackedGridRef<'static>,
    is_on_alternate_screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FindCount {
    pub(crate) total: usize,
    /// From the match nearest the prompt, 0, up the scrollback.
    pub(crate) selected: Option<usize>,
}

/// A match's cells in one row in view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FindHighlight {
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
        })
    }
}

impl Screen {
    /// Text differing only in ASCII case finds the same, so the selected
    /// match stands. An empty one ends the find.
    pub(crate) fn find(&mut self, text: &str) -> Result<(), Error> {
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
        find.search.set_needle(&mut self.terminal, text)?;
        self.find = Some(find);
        Ok(())
    }

    pub(crate) fn end_find(&mut self) {
        self.find = None;
    }

    /// Catches the find up with the terminal for about `budget`; whether
    /// more is left to read.
    pub(crate) fn advance_find(&mut self, budget: Duration) -> Result<bool, Error> {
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
    pub(crate) fn step_find(&mut self, direction: CycleDirection) -> Result<(), Error> {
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
        self.is_frame_stale = true;
        Ok(())
    }

    /// `None` with no find text. The total grows while `advance_find` has
    /// more to read.
    pub(crate) fn find_count(&mut self) -> Option<FindCount> {
        let selected_start = self.selected_match_start();
        let find = self.find.as_mut()?;
        if find.count.is_none() {
            let total = find.search.total_matches().unwrap_or(0);
            let selected = selected_start.and_then(|start| {
                let matches = find.search.matches(&self.terminal, &mut find.matches);
                let matches: Vec<Selection<'_>> = matches.ok()?.collect();
                let place = |found: &Selection<'_>| {
                    let start = self
                        .terminal
                        .point_from_grid_ref(found.start(), Space::Screen);
                    start.ok().flatten().map(|start| (start.y, start.x))
                };
                // Newest first, so places fall as indices rise.
                matches
                    .binary_search_by(|found| Some(start).cmp(&place(found)))
                    .ok()
            });
            find.count = Some(FindCount { total, selected });
        }
        find.count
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
    pub(crate) fn find_highlights(&mut self) -> Vec<FindHighlight> {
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
        let place = |grid_ref| {
            let point = self.terminal.point_from_grid_ref(grid_ref, Space::Screen);
            point.ok().flatten()
        };
        let top_left = Point::Viewport(Coordinate { x: 0, y: 0 });
        let Some(top) = self.terminal.grid_ref(top_left).ok().and_then(place) else {
            return Vec::new();
        };
        let in_view = top.y..top.y.saturating_add(u32::from(self.size.rows));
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
pub(crate) fn show_highlights(
    frame: &mut Frame,
    highlights: &[FindHighlight],
    colors: &SearchColors,
) {
    for highlight in highlights {
        let Some(row) = frame.rows.get_mut(highlight.row) else {
            continue;
        };
        let cells = Arc::make_mut(row).cells.iter_mut();
        let matched = cells
            .skip(highlight.columns.start)
            .take(highlight.columns.len());
        for cell in matched.filter(|cell| !cell.is_selected) {
            let (background, foreground) = if highlight.is_selected {
                (colors.selected_background, colors.selected_foreground)
            } else {
                (colors.background, colors.foreground)
            };
            cell.background = Some(background);
            cell.foreground = foreground;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::config::TerminalSettings;
    use crate::terminal::screen::tests::screen_of;
    use crate::terminal::terminal_colors::TerminalColors;
    use crate::theme::default_theme;

    const NO_LIMIT: Duration = Duration::from_secs(60);

    fn screen_finding(text: &str, output: &str) -> Screen {
        let mut screen = screen_of(20, 4, &TerminalSettings::default());
        screen.write(output.as_bytes());
        screen.find(text).unwrap();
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

    fn top_row(screen: &mut Screen) -> String {
        screen.frame().rows[0].text.trim_end().to_owned()
    }

    fn lines(count: usize) -> String {
        (0..count).map(|line| format!("line {line}\r\n")).collect()
    }

    #[test]
    fn a_find_counts_the_scrollback_whatever_its_ascii_case_and_selects_nothing() {
        let mut screen = screen_finding("LINE", &lines(50));
        assert_eq!(counted(&mut screen), (50, None));
        assert_eq!(top_row(&mut screen), "line 47");
    }

    #[test]
    fn the_first_step_either_way_lands_nearest_the_prompt_and_next_then_wraps_to_the_top() {
        for first in [CycleDirection::Next, CycleDirection::Previous] {
            let mut screen = screen_finding("line", &lines(50));
            assert_eq!(step(&mut screen, first), Some(0));
            assert_eq!(top_row(&mut screen), "line 47");
        }
        let mut screen = screen_finding("line", &lines(50));
        step(&mut screen, CycleDirection::Next);
        assert_eq!(step(&mut screen, CycleDirection::Next), Some(49));
        assert_eq!(top_row(&mut screen), "line 0");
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
        screen.find("Line").unwrap();
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (5, Some(0)));
        screen.find("line 3").unwrap();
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
        let narrower = multishell_daemon::TerminalSize {
            columns: 6,
            ..screen.size()
        };
        screen.resize(narrower).unwrap();
        catch_up(&mut screen);
        assert_eq!(counted(&mut screen), (50, Some(1)));
    }

    #[test]
    fn an_empty_text_ends_the_find() {
        let mut screen = screen_finding("line", &lines(5));
        screen.find("").unwrap();
        assert_eq!(screen.find_count(), None);
        assert!(screen.find_highlights().is_empty());
    }

    #[test]
    fn a_long_scrollback_is_read_in_slices_and_ends_at_the_same_count() {
        let mut screen = screen_of(20, 4, &TerminalSettings::default());
        screen.write(lines(5_000).as_bytes());
        screen.find("line").unwrap();
        assert!(screen.advance_find(Duration::ZERO).unwrap());
        let mut slices = 1;
        while screen.advance_find(Duration::ZERO).unwrap() {
            slices += 1;
            assert!(slices < 100_000);
        }
        assert_eq!(counted(&mut screen), (5_000, None));
    }

    #[test]
    fn matches_in_view_are_lit_the_selected_one_apart_and_the_users_selection_over_both() {
        let mut screen = screen_finding("hit", "hit miss hit");
        step(&mut screen, CycleDirection::Next);
        catch_up(&mut screen);
        let colors = TerminalColors::new(default_theme(), &TerminalSettings::default());
        let lit = |screen: &mut Screen| {
            let highlights = screen.find_highlights();
            let mut frame = screen.frame().clone();
            show_highlights(&mut frame, &highlights, &colors.search);
            let cells = &frame.rows[0].cells;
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
    fn a_match_over_a_soft_wrap_is_lit_on_both_rows() {
        let mut screen = screen_finding("needle", &format!("{}needle", "x".repeat(17)));
        let highlights = screen.find_highlights();
        let lit: Vec<(usize, Range<usize>)> = highlights
            .into_iter()
            .map(|it| (it.row, it.columns))
            .collect();
        assert_eq!(lit, [(0, 17..20), (1, 0..3)]);
    }

    #[test]
    fn a_match_that_starts_above_the_view_is_lit_where_it_shows() {
        let wrapped = format!("{}needle\r\n1\r\n2\r\n3", "x".repeat(17));
        let mut screen = screen_finding("needle", &wrapped);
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
