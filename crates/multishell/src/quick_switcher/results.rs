//! The switcher while it is up, and what it shows: its sections and the row the keyboard is on,
//! where the list scrolls as that moves, and why it may list nothing.

use multishell_core::shared::cycle_direction::CycleDirection;

use super::rows::SwitcherTarget;
use super::scope::SwitcherScope;
use super::sections::{SectionKind, SwitcherSection};

/// Why the switcher lists nothing, which its view words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EmptyReason {
    NoMatch,
    NothingToList,
    /// The selected worktree's files are still being read.
    ReadingFiles,
}

impl EmptyReason {
    /// As `ui switcher` prints it.
    pub(super) fn word(self) -> &'static str {
        match self {
            EmptyReason::NoMatch => "no-match",
            EmptyReason::NothingToList => "nothing-to-list",
            EmptyReason::ReadingFiles => "reading-files",
        }
    }
}

/// Where the list scrolls as its selection moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ScrollTarget {
    Row(SwitcherTarget),
    /// A section's title, with the first row under it.
    SectionTitle(SectionKind),
    /// The top of the list, its first title in view.
    Top,
}

/// The switcher's scope, text and selection. Runtime state, gone when it closes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SwitcherState {
    pub(super) scope: SwitcherScope,
    pub(super) text: String,
    /// The row the keyboard is on; `None`, or a row no longer listed, is the first.
    selected: Option<SwitcherTarget>,
    /// The pointer chose `selected`, which does not scroll.
    is_selected_by_pointer: bool,
    /// Each arrow press, so one at either end still brings its row into view.
    arrow_presses: usize,
}

impl SwitcherState {
    pub(super) fn new(scope: SwitcherScope) -> SwitcherState {
        SwitcherState {
            scope,
            text: String::new(),
            selected: None,
            is_selected_by_pointer: false,
            arrow_presses: 0,
        }
    }

    /// The Files scope, or text in All: what lists the selected worktree's files.
    pub(super) fn lists_files(&self, is_query_empty: bool) -> bool {
        self.scope == SwitcherScope::Files || (self.scope == SwitcherScope::All && !is_query_empty)
    }

    /// A `>` typed into All's empty field turns it to Commands, as an editor's palette takes it;
    /// one carried into All by Tab stays text. `true` where the field must drop the `>`.
    pub(super) fn set_text(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        let rest = text.strip_prefix('>');
        let takes_prompt =
            self.scope == SwitcherScope::All && self.text.is_empty() && rest.is_some();
        match rest {
            Some(rest) if takes_prompt => {
                self.scope = SwitcherScope::Commands;
                self.text = rest.to_owned();
            }
            _ => self.text = text.to_owned(),
        }
        self.selected = None;
        takes_prompt
    }

    pub(super) fn set_scope(&mut self, scope: SwitcherScope) {
        if self.scope == scope {
            return;
        }
        self.scope = scope;
        self.selected = None;
    }

    /// The arrow keys, stopping at either end.
    pub(super) fn step_selection(&mut self, direction: CycleDirection, results: &SwitcherResults) {
        let rows = results.targets();
        if rows.is_empty() {
            return;
        }
        let current = results
            .selection
            .as_ref()
            .and_then(|selection| rows.iter().position(|row| *row == selection))
            .unwrap_or(0);
        let next = match direction {
            CycleDirection::Next => (current + 1).min(rows.len() - 1),
            CycleDirection::Previous => current.saturating_sub(1),
        };
        self.selected = rows.get(next).map(|row| (*row).clone());
        self.is_selected_by_pointer = false;
        self.arrow_presses += 1;
    }

    /// The pointer moving over a row selects it, so only one row is lit; whether another was.
    pub(super) fn point_at(&mut self, target: &SwitcherTarget) -> bool {
        if self.selected.as_ref() == Some(target) {
            return false;
        }
        self.selected = Some(target.clone());
        self.is_selected_by_pointer = true;
        true
    }

    /// The row selected is no longer listed: the first takes its place for
    /// good, so a report listing it again does not move the highlight.
    pub(super) fn forget_lost_selection(&mut self, results: &SwitcherResults) {
        if results.is_selection_lost {
            self.selected = None;
            self.is_selected_by_pointer = false;
        }
    }

    /// The results for `sections`, listed for this state.
    pub(super) fn results(
        &self,
        sections: Vec<SwitcherSection>,
        empty_reason: EmptyReason,
    ) -> SwitcherResults {
        let targets: Vec<&SwitcherTarget> = sections
            .iter()
            .flat_map(|section| section.rows.iter().map(|row| &row.target))
            .collect();
        let moved = self
            .selected
            .as_ref()
            .filter(|selected| targets.contains(selected))
            .cloned();
        let is_listing_empty = targets.is_empty();
        let selection = moved
            .clone()
            .or_else(|| targets.first().map(|it| (*it).clone()));
        SwitcherResults {
            is_selection_lost: self.selected.is_some() && moved.is_none(),
            is_reached_by_arrow: moved.is_some() && !self.is_selected_by_pointer,
            selection,
            empty_reason: is_listing_empty.then_some(empty_reason),
            sections,
            basis: (self.scope, self.text.clone()),
            arrow_presses: self.arrow_presses,
            is_selected_by_pointer: self.is_selected_by_pointer,
        }
    }
}

/// What the switcher shows, built once a render.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SwitcherResults {
    pub(crate) sections: Vec<SwitcherSection>,
    /// The row last moved to while it is still listed, else the first.
    pub(crate) selection: Option<SwitcherTarget>,
    /// Why nothing is listed; `None` where something is.
    pub(super) empty_reason: Option<EmptyReason>,
    /// The row last moved to is no longer listed, so the selection is the first.
    is_selection_lost: bool,
    /// An arrow moved to the selection, not the pointer, new text or a new scope.
    is_reached_by_arrow: bool,
    basis: (SwitcherScope, String),
    arrow_presses: usize,
    is_selected_by_pointer: bool,
}

impl SwitcherResults {
    /// Which arrow press reached the selection, so one at either end counts again.
    pub(super) fn press_that_reached_selection(&self) -> Option<usize> {
        self.is_reached_by_arrow.then_some(self.arrow_presses)
    }

    /// Every row's target, top to bottom.
    fn targets(&self) -> Vec<&SwitcherTarget> {
        self.sections
            .iter()
            .flat_map(|section| section.rows.iter().map(|row| &row.target))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn listed_titles(&self) -> Vec<String> {
        let rows = self.sections.iter().flat_map(|section| &section.rows);
        rows.map(|row| row.title.clone()).collect()
    }

    /// New text or scope, or the row moved to gone, goes to the top; otherwise only an arrow
    /// scrolls. Up onto a section's first row shows its title too.
    pub(super) fn scroll_target(&self, previous: &SwitcherResults) -> Option<ScrollTarget> {
        if self.basis != previous.basis {
            return Some(ScrollTarget::Top);
        }
        let selection = self.selection.as_ref()?;
        if self.is_selection_lost && !previous.is_selection_lost && !self.is_selected_by_pointer {
            return Some(ScrollTarget::Top);
        }
        if self.arrow_presses == previous.arrow_presses {
            return None;
        }
        let rows = self.targets();
        if rows.first() == Some(&selection) {
            return Some(ScrollTarget::Top);
        }
        let index = rows.iter().position(|row| *row == selection);
        let previous_index = previous
            .selection
            .as_ref()
            .and_then(|previous| rows.iter().position(|row| *row == previous));
        let heads_a_section = self
            .sections
            .iter()
            .find(|section| section.rows.first().map(|row| &row.target) == Some(selection));
        match (index, previous_index, heads_a_section) {
            (Some(index), Some(previous_index), Some(section)) if index < previous_index => {
                Some(ScrollTarget::SectionTitle(section.kind.clone()))
            }
            _ => Some(ScrollTarget::Row(selection.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::worktree::WorktreeId;

    use super::*;
    use crate::quick_switcher::rows::{SwitcherRow, SwitcherRowKind};

    fn worktree(name: &str) -> SwitcherRow {
        SwitcherRow::new(
            SwitcherTarget::Worktree(WorktreeId::new(format!("/{name}"))),
            SwitcherRowKind::Worktree,
            name.to_owned(),
            String::new(),
        )
    }

    fn target(name: &str) -> SwitcherTarget {
        SwitcherTarget::Worktree(WorktreeId::new(format!("/{name}")))
    }

    fn two_sections() -> Vec<SwitcherSection> {
        vec![
            SwitcherSection {
                kind: SectionKind::Waiting,
                rows: vec![worktree("a"), worktree("b")],
            },
            SwitcherSection {
                kind: SectionKind::Recent,
                rows: vec![worktree("c")],
            },
        ]
    }

    fn results(state: &SwitcherState) -> SwitcherResults {
        state.results(two_sections(), EmptyReason::NothingToList)
    }

    #[test]
    fn the_first_row_is_selected_until_an_arrow_moves_and_moves_stop_at_either_end() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        assert_eq!(results(&state).selection, Some(target("a")));
        state.step_selection(CycleDirection::Previous, &results(&state));
        assert_eq!(results(&state).selection, Some(target("a")));
        for _ in 0..5 {
            state.step_selection(CycleDirection::Next, &results(&state));
        }
        assert_eq!(results(&state).selection, Some(target("c")));
    }

    #[test]
    fn each_arrow_press_reaches_a_row_anew_at_the_end_too_and_the_pointer_and_text_reach_none() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        let reached = |state: &SwitcherState| results(state).press_that_reached_selection();
        assert_eq!(reached(&state), None);
        for press in 1..=4 {
            state.step_selection(CycleDirection::Next, &results(&state));
            assert_eq!(reached(&state), Some(press));
        }
        state.point_at(&target("c"));
        assert_eq!(reached(&state), Some(4));
        state.point_at(&target("a"));
        assert_eq!(reached(&state), None);
        state.step_selection(CycleDirection::Next, &results(&state));
        assert_eq!(reached(&state), Some(5));
        state.set_text("x");
        assert_eq!(reached(&state), None);
    }

    #[test]
    fn a_selection_no_longer_listed_falls_to_the_first_and_is_then_forgotten() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        state.point_at(&target("gone"));
        let lost = results(&state);
        assert!(lost.is_selection_lost);
        assert_eq!(lost.selection, Some(target("a")));
        state.forget_lost_selection(&lost);
        assert!(!results(&state).is_selection_lost);
    }

    #[test]
    fn a_greater_than_sign_typed_first_into_all_turns_it_to_commands() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        assert!(state.set_text(">split"));
        assert_eq!(state.scope, SwitcherScope::Commands);
        assert_eq!(state.text, "split");
    }

    #[test]
    fn a_greater_than_sign_after_other_text_or_in_another_scope_stays_text() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        state.set_text("a");
        assert!(!state.set_text(">a"));
        assert_eq!(state.scope, SwitcherScope::All);
        let mut tabs = SwitcherState::new(SwitcherScope::Tabs);
        assert!(!tabs.set_text(">"));
        assert_eq!(tabs.text, ">");
    }

    #[test]
    fn new_text_or_a_new_scope_forgets_the_selection() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        state.point_at(&target("b"));
        state.set_text("x");
        assert_eq!(results(&state).selection, Some(target("a")));
        state.point_at(&target("b"));
        state.set_scope(SwitcherScope::Tabs);
        assert_eq!(results(&state).selection, Some(target("a")));
    }

    #[test]
    fn nothing_listed_says_why_and_something_listed_says_nothing() {
        let state = SwitcherState::new(SwitcherScope::All);
        let empty = state.results(Vec::new(), EmptyReason::NoMatch);
        assert_eq!(empty.empty_reason, Some(EmptyReason::NoMatch));
        assert_eq!(empty.selection, None);
        assert_eq!(results(&state).empty_reason, None);
    }

    #[test]
    fn only_new_text_or_an_arrow_scrolls_and_the_first_row_scrolls_to_the_top() {
        let mut state = SwitcherState::new(SwitcherScope::All);
        let first = results(&state);
        assert_eq!(results(&state).scroll_target(&first), None);
        state.step_selection(CycleDirection::Next, &first);
        let second = results(&state);
        assert_eq!(
            second.scroll_target(&first),
            Some(ScrollTarget::Row(target("b")))
        );
        state.set_text("x");
        assert_eq!(
            results(&state).scroll_target(&second),
            Some(ScrollTarget::Top)
        );
    }

    #[test]
    fn up_onto_the_first_row_of_a_later_section_scrolls_to_its_title() {
        let sections = vec![
            SwitcherSection {
                kind: SectionKind::Waiting,
                rows: vec![worktree("a")],
            },
            SwitcherSection {
                kind: SectionKind::Recent,
                rows: vec![worktree("b"), worktree("c")],
            },
        ];
        let mut state = SwitcherState::new(SwitcherScope::All);
        let listed = |state: &SwitcherState| state.results(sections.clone(), EmptyReason::NoMatch);
        state.step_selection(CycleDirection::Next, &listed(&state));
        state.step_selection(CycleDirection::Next, &listed(&state));
        let at_c = listed(&state);
        state.step_selection(CycleDirection::Previous, &at_c);
        assert_eq!(
            listed(&state).scroll_target(&at_c),
            Some(ScrollTarget::SectionTitle(SectionKind::Recent))
        );
    }
}
