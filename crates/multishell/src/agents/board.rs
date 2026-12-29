//! The Agents Dashboard's arrangement: every pane as a card, in the column its
//! state puts it in. See docs/design/agents/board-and-pane-rows.md.

use std::cmp::Ordering;
use std::time::Duration;
use strum::VariantArray;

use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{SessionState, WorkerSummary};
use multishell_git::WorktreeStatus;

use super::elapsed::precise_elapsed;
use crate::time_order::newest_first;
use crate::words::t;

/// A column of the board, most urgent first. Failed waits with Waiting,
/// since a failure wants the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, VariantArray)]
pub(crate) enum BoardLane {
    Waiting,
    Working,
    Done,
    Idle,
}

impl BoardLane {
    pub(crate) const ALL: &[Self] = Self::VARIANTS;

    /// What the sidebar's entry counts: Idle is where most cards rest, so its
    /// number says nothing about whether the board is worth opening.
    const SIDEBAR: [BoardLane; 3] = [BoardLane::Waiting, BoardLane::Working, BoardLane::Done];

    pub(crate) fn of(state: Option<SessionState>) -> BoardLane {
        match state {
            Some(SessionState::Waiting | SessionState::Failed) => BoardLane::Waiting,
            Some(SessionState::Running) => BoardLane::Working,
            Some(SessionState::Done) => BoardLane::Done,
            None => BoardLane::Idle,
        }
    }

    /// The state whose dot heads the column; `None` is Idle's hollow ring.
    /// Waiting wears Waiting's though it holds failures, being named for what it asks.
    pub(crate) fn header_state(self) -> Option<SessionState> {
        match self {
            BoardLane::Waiting => Some(SessionState::Waiting),
            BoardLane::Working => Some(SessionState::Running),
            BoardLane::Done => Some(SessionState::Done),
            BoardLane::Idle => None,
        }
    }

    pub(super) fn title(self) -> String {
        match self {
            BoardLane::Waiting => t!("lane-waiting"),
            BoardLane::Working => t!("lane-working"),
            BoardLane::Done => t!("lane-done"),
            BoardLane::Idle => t!("lane-idle"),
        }
    }

    pub(crate) fn title_in_sentence(self) -> String {
        match self {
            BoardLane::Waiting => t!("lane-waiting-in-sentence"),
            BoardLane::Working => t!("lane-working-in-sentence"),
            BoardLane::Done => t!("lane-done-in-sentence"),
            BoardLane::Idle => t!("lane-idle-in-sentence"),
        }
    }

    /// As `board list` spells it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            BoardLane::Waiting => "waiting",
            BoardLane::Working => "working",
            BoardLane::Done => "done",
            BoardLane::Idle => "idle",
        }
    }
}

/// One open pane, as everything the board needs of it. Flattened so the
/// arrangement is testable without a window, a host or a clock.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoardCard {
    pub(crate) pane: PaneId,
    pub(crate) tab: TabId,
    pub(crate) worktree: WorktreeId,
    /// The catalogue agent at the prompt; `None` is a shell.
    pub(crate) agent: Option<String>,
    /// Runs a project action, which the board lists as it lists an agent.
    pub(crate) is_action: bool,
    pub(crate) title: String,
    pub(crate) project_name: String,
    pub(crate) worktree_name: String,
    /// The worktree's name is one the user gave it, so it is not cut at a `/`.
    pub(super) has_custom_name: bool,
    /// `None` for a pane with nothing to report, which is what Idle means.
    pub(crate) state: Option<SessionState>,
    /// When it entered that state; `None` for a pane that never left Idle.
    pub(crate) since: Option<ContinuousInstant>,
    /// The report's words, while the state they came with stands.
    pub(super) message: Option<String>,
    /// How long the command that finished ran, where the state is its end.
    pub(crate) runtime: Option<Duration>,
    pub(crate) workers: Vec<WorkerSummary>,
    /// Which pane of a split tab; `None` for a tab of one pane.
    pub(super) number: Option<usize>,
    /// How many its tab holds.
    pub(super) pane_count: usize,
    pub(crate) status: Option<WorktreeStatus>,
}

impl BoardCard {
    pub(crate) fn lane(&self) -> BoardLane {
        BoardLane::of(self.state)
    }

    /// The state the card draws a dot for: only one its column does not
    /// already say, which is a failure waiting in Waiting.
    pub(super) fn dot_state(&self) -> Option<SessionState> {
        self.state
            .filter(|&state| Some(state) != self.lane().header_state())
    }

    pub(super) fn shown_message(&self) -> Option<String> {
        card_message(self.state, self.message.as_deref(), self.runtime)
    }

    fn is_listed_without_all_terminals(&self) -> bool {
        self.agent.is_some() || self.is_action
    }
}

/// What a card says under its title: the report's words, else how long a
/// finished command took. A command still running has taken no time yet.
fn card_message(
    state: Option<SessionState>,
    message: Option<&str>,
    runtime: Option<Duration>,
) -> Option<String> {
    if let Some(message) = message.filter(|it| !it.is_empty()) {
        return Some(message.to_owned());
    }
    let elapsed = precise_elapsed(runtime?.as_secs_f64())?;
    match state? {
        SessionState::Done => Some(t!("card-done", elapsed = elapsed)),
        SessionState::Failed => Some(t!("card-failed", elapsed = elapsed)),
        SessionState::Running | SessionState::Waiting => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoardColumn {
    pub(crate) lane: BoardLane,
    pub(crate) cards: Vec<BoardCard>,
}

impl BoardColumn {
    /// An empty column's header names a state rather than reports one.
    pub(super) fn animates_header(&self) -> bool {
        !self.cards.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AgentBoard {
    /// One per lane, in `BoardLane::ALL`'s order, empty or not.
    pub(crate) columns: Vec<BoardColumn>,
    pub(crate) shows_all_terminals: bool,
}

impl AgentBoard {
    /// `shows_all_terminals` is the board's one filter: a shell it lets in
    /// lands where its state says, as an agent's or an action's pane does.
    pub(crate) fn new(cards: Vec<BoardCard>, shows_all_terminals: bool) -> AgentBoard {
        let mut shown: Vec<BoardCard> = cards
            .into_iter()
            .filter(|card| shows_all_terminals || card.is_listed_without_all_terminals())
            .collect();
        shown.sort_by(board_order);
        let columns = BoardLane::ALL
            .iter()
            .copied()
            .map(|lane| BoardColumn {
                lane,
                cards: shown
                    .iter()
                    .filter(|card| card.lane() == lane)
                    .cloned()
                    .collect(),
            })
            .collect();
        AgentBoard {
            columns,
            shows_all_terminals,
        }
    }

    fn card_count(&self) -> usize {
        self.columns.iter().map(|column| column.cards.len()).sum()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.card_count() == 0
    }

    pub(crate) fn count(&self, lane: BoardLane) -> usize {
        self.columns
            .iter()
            .find(|column| column.lane == lane)
            .map_or(0, |column| column.cards.len())
    }

    /// `5 terminals · 2 waiting on you`; nothing is said of Waiting while it is empty.
    pub(super) fn summary(&self) -> String {
        let terminals = t!("count-terminals", count = self.card_count());
        match self.count(BoardLane::Waiting) {
            0 => terminals,
            waiting => t!(
                "board-summary",
                terminals = terminals,
                waiting = t!("count-waiting-on-you", count = waiting)
            ),
        }
    }

    /// The sidebar entry's counts, in its order; an empty lane is left out.
    pub(crate) fn sidebar_counts(&self) -> Vec<(BoardLane, usize)> {
        BoardLane::SIDEBAR
            .into_iter()
            .map(|lane| (lane, self.count(lane)))
            .filter(|(_, count)| *count > 0)
            .collect()
    }
}

/// Newest into its state first, a pane that never reported last; then by
/// title, then by id, so equal cards never trade places between draws.
fn board_order(a: &BoardCard, b: &BoardCard) -> Ordering {
    newest_first(a.since, b.since)
        .then_with(|| a.title.cmp(&b.title))
        .then_with(|| a.pane.uuid().cmp(&b.pane.uuid()))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn sample_card(agent: Option<&str>, state: Option<SessionState>) -> BoardCard {
        BoardCard {
            pane: PaneId::new(),
            tab: TabId::new(),
            worktree: WorktreeId::new("/code/widgets"),
            agent: agent.map(str::to_owned),
            is_action: false,
            title: "claude".to_owned(),
            project_name: "widgets".to_owned(),
            worktree_name: "main".to_owned(),
            has_custom_name: false,
            state,
            since: None,
            message: None,
            runtime: None,
            workers: Vec::new(),
            number: None,
            pane_count: 1,
            status: None,
        }
    }

    fn card(state: Option<SessionState>, seconds_ago: Option<u64>, title: &str) -> BoardCard {
        let drawn_at = ContinuousInstant::now();
        BoardCard {
            title: title.to_owned(),
            since: seconds_ago.and_then(|it| drawn_at.checked_sub(Duration::from_secs(it))),
            ..sample_card(Some("claude"), state)
        }
    }

    fn titles(board: &AgentBoard, lane: BoardLane) -> Vec<String> {
        let column = board.columns.iter().find(|it| it.lane == lane).unwrap();
        column.cards.iter().map(|card| card.title.clone()).collect()
    }

    #[test]
    fn every_open_pane_has_exactly_one_card() {
        let cards = vec![
            sample_card(Some("claude"), Some(SessionState::Waiting)),
            sample_card(Some("codex"), Some(SessionState::Running)),
            sample_card(Some("gemini"), Some(SessionState::Done)),
            sample_card(Some("copilot"), None),
        ];
        let board = AgentBoard::new(cards.clone(), false);
        assert_eq!(board.card_count(), cards.len());
        let mut listed: Vec<_> = board
            .columns
            .iter()
            .flat_map(|column| column.cards.iter().map(|card| card.pane))
            .collect();
        let mut given: Vec<_> = cards.iter().map(|card| card.pane).collect();
        listed.sort_by_key(|it| it.uuid());
        given.sort_by_key(|it| it.uuid());
        assert_eq!(listed, given);
    }

    #[test]
    fn a_pane_with_nothing_to_report_rests_in_idle() {
        let board = AgentBoard::new(vec![sample_card(Some("claude"), None)], false);
        assert_eq!(board.count(BoardLane::Idle), 1);
        assert_eq!(board.count(BoardLane::Waiting), 0);
    }

    #[test]
    fn the_filter_decides_membership_and_never_the_column() {
        let cards = vec![
            sample_card(Some("claude"), Some(SessionState::Waiting)),
            sample_card(None, Some(SessionState::Running)),
            sample_card(None, Some(SessionState::Failed)),
        ];
        let agents_only = AgentBoard::new(cards.clone(), false);
        assert_eq!(agents_only.card_count(), 1);
        assert_eq!(agents_only.count(BoardLane::Working), 0);
        let everything = AgentBoard::new(cards, true);
        assert_eq!(everything.card_count(), 3);
        assert_eq!(everything.count(BoardLane::Working), 1);
        assert_eq!(everything.count(BoardLane::Waiting), 2);
    }

    #[test]
    fn an_actions_pane_is_listed_without_all_terminals_as_an_agents_is() {
        let action = BoardCard {
            is_action: true,
            ..sample_card(None, None)
        };
        assert_eq!(AgentBoard::new(vec![action], false).card_count(), 1);
    }

    #[test]
    fn most_recently_entered_that_state_comes_first() {
        let running = Some(SessionState::Running);
        let cards = vec![
            card(running, Some(720), "oldest"),
            card(running, Some(41), "newest"),
            card(running, Some(120), "middle"),
        ];
        let board = AgentBoard::new(cards, false);
        assert_eq!(
            titles(&board, BoardLane::Working),
            ["newest", "middle", "oldest"]
        );
    }

    #[test]
    fn a_pane_that_has_never_reported_sorts_last_and_then_by_title() {
        let cards = vec![
            card(None, None, "b"),
            card(None, Some(60), "reported"),
            card(None, None, "a"),
        ];
        let board = AgentBoard::new(cards, false);
        assert_eq!(titles(&board, BoardLane::Idle), ["reported", "a", "b"]);
    }

    #[test]
    fn every_lane_has_a_column_even_with_nothing_in_it() {
        let board = AgentBoard::new(Vec::new(), true);
        let lanes: Vec<_> = board.columns.iter().map(|it| it.lane).collect();
        assert_eq!(lanes, BoardLane::ALL);
        assert!(board.is_empty());
    }

    #[test]
    fn the_board_says_what_it_holds_and_what_it_is_empty_of() {
        let claude = sample_card(Some("claude"), Some(SessionState::Waiting));
        let codex = sample_card(Some("codex"), Some(SessionState::Running));
        let busy = AgentBoard::new(vec![claude, codex.clone()], false);
        assert_eq!(busy.summary(), "2 terminals · 1 waiting on you");
        assert_eq!(AgentBoard::new(vec![codex], false).summary(), "1 terminal");
        assert_eq!(AgentBoard::new(Vec::new(), false).summary(), "0 terminals");
    }

    #[test]
    fn a_columns_header_moves_only_while_it_holds_a_card() {
        let empty = BoardColumn {
            lane: BoardLane::Waiting,
            cards: Vec::new(),
        };
        assert!(!empty.animates_header());
        let held = BoardColumn {
            cards: vec![sample_card(Some("claude"), Some(SessionState::Waiting))],
            ..empty
        };
        assert!(held.animates_header());
    }

    #[test]
    fn a_failure_waits_with_the_rest_rather_than_sitting_in_done() {
        assert_eq!(
            BoardLane::of(Some(SessionState::Waiting)),
            BoardLane::Waiting
        );
        assert_eq!(
            BoardLane::of(Some(SessionState::Failed)),
            BoardLane::Waiting
        );
        assert_eq!(
            BoardLane::of(Some(SessionState::Running)),
            BoardLane::Working
        );
        assert_eq!(BoardLane::of(Some(SessionState::Done)), BoardLane::Done);
        assert_eq!(BoardLane::of(None), BoardLane::Idle);
    }

    #[test]
    fn the_columns_are_in_drawing_order_each_headed_by_its_state() {
        assert_eq!(
            BoardLane::ALL,
            [
                BoardLane::Waiting,
                BoardLane::Working,
                BoardLane::Done,
                BoardLane::Idle
            ]
        );
        assert_eq!(
            BoardLane::Waiting.header_state(),
            Some(SessionState::Waiting)
        );
        assert_eq!(BoardLane::Idle.header_state(), None);
        assert_eq!(BoardLane::Waiting.title(), "Waiting on you");
    }

    #[test]
    fn a_card_wears_no_dot_where_its_column_already_says_the_state() {
        for state in [
            Some(SessionState::Waiting),
            Some(SessionState::Running),
            Some(SessionState::Done),
            None,
        ] {
            assert_eq!(sample_card(Some("claude"), state).dot_state(), None);
        }
    }

    #[test]
    fn a_failed_card_keeps_its_dot_since_it_waits_in_the_waiting_column() {
        let failed = sample_card(Some("claude"), Some(SessionState::Failed));
        assert_eq!(failed.dot_state(), Some(SessionState::Failed));
    }

    #[test]
    fn the_sidebar_counts_every_lane_but_idle_and_leaves_an_empty_one_out() {
        let cards = vec![
            sample_card(Some("claude"), Some(SessionState::Waiting)),
            sample_card(Some("claude"), Some(SessionState::Failed)),
            sample_card(Some("codex"), Some(SessionState::Done)),
            sample_card(Some("gemini"), None),
        ];
        let board = AgentBoard::new(cards, false);
        assert_eq!(
            board.sidebar_counts(),
            [(BoardLane::Waiting, 2), (BoardLane::Done, 1)]
        );
    }

    #[test]
    fn a_card_shows_the_message_only_while_its_state_stands() {
        let message = Some("Permission to run rm -rf target");
        assert_eq!(
            card_message(Some(SessionState::Waiting), message, None).as_deref(),
            message
        );
        assert_eq!(card_message(Some(SessionState::Done), None, None), None);
    }

    #[test]
    fn a_finished_command_says_how_long_it_took() {
        assert_eq!(
            card_message(
                Some(SessionState::Done),
                None,
                Some(Duration::from_secs(194))
            )
            .as_deref(),
            Some("Done · 3m 14s")
        );
        assert_eq!(
            card_message(
                Some(SessionState::Failed),
                Some(""),
                Some(Duration::from_secs(72))
            )
            .as_deref(),
            Some("Failed · 1m 12s")
        );
        assert_eq!(
            card_message(
                Some(SessionState::Running),
                None,
                Some(Duration::from_secs(5))
            ),
            None
        );
    }
}
