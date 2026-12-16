//! The order rows come in: by how well the text names them, a waiting agent
//! lifted, or with no text by how long an agent has been in its state.

use std::cmp::Ordering;

use super::folding::character_count;
use super::place_match::PlaceMatch;
use super::query::SwitcherQuery;
use super::rows::{SwitcherRow, SwitcherRowKind};
use crate::agents::BoardLane;

/// Enough to lift a question over a slightly better-matching name, not over
/// a row the text names far better.
const WAITING_BONUS: i32 = 120;

/// Failed waits with Waiting, as on the board. A worktree holding a waiting
/// agent is not lifted with it, the agent being what asked.
pub(crate) fn is_waiting_agent(row: &SwitcherRow) -> bool {
    row.is_agent() && BoardLane::of(row.state) == BoardLane::Waiting
}

/// Between two equal matches, the more particular place first; it breaks a
/// tie and is never added to a score.
fn kind_bias(kind: &SwitcherRowKind) -> i32 {
    match kind {
        SwitcherRowKind::Agent(_) => 40,
        SwitcherRowKind::Worktree => 30,
        SwitcherRowKind::Project { .. } => 20,
        SwitcherRowKind::Shell { .. }
        | SwitcherRowKind::FileTab
        | SwitcherRowKind::AllChangesTab => 10,
        SwitcherRowKind::File | SwitcherRowKind::Command => 0,
    }
}

/// Best match first, a waiting agent lifted; a tie goes to the shorter
/// title, a path's more general place, then the kind, then the order given.
pub(crate) fn ranked(rows: Vec<SwitcherRow>, query: &SwitcherQuery) -> Vec<SwitcherRow> {
    if query.is_empty() {
        return rows;
    }
    let mut matched: Vec<(i32, usize, i32, usize, SwitcherRow)> = rows
        .into_iter()
        .enumerate()
        .filter_map(|(offset, mut row)| {
            let found = PlaceMatch::new(query, &row.title, &row.location)?;
            let lift = if is_waiting_agent(&row) {
                WAITING_BONUS
            } else {
                0
            };
            row.title_offsets = found.title_offsets;
            Some((
                found.score + lift,
                character_count(&row.title),
                kind_bias(&row.kind),
                offset,
                row,
            ))
        })
        .collect();
    matched.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1.cmp(&b.1))
            .then(b.2.cmp(&a.2))
            .then(a.3.cmp(&b.3))
    });
    matched.into_iter().map(|(.., row)| row).collect()
}

/// Waiting longest first, the one owed an answer longest; any other state
/// newest first, as its column on the board. A row with no time goes last.
pub(crate) fn by_since(mut rows: Vec<SwitcherRow>, lane: BoardLane) -> Vec<SwitcherRow> {
    rows.sort_by(|a, b| match (a.since, b.since) {
        (Some(a), Some(b)) if lane == BoardLane::Waiting => a.cmp(&b),
        (Some(a), Some(b)) => b.cmp(&a),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
    rows
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use multishell_core::shared::id::SessionId;
    use multishell_daemon::SessionState;

    use super::*;
    use crate::quick_switcher::rows::SwitcherTarget;

    fn row(title: &str, kind: SwitcherRowKind, state: Option<SessionState>) -> SwitcherRow {
        let mut row = SwitcherRow::new(
            SwitcherTarget::Pane(SessionId::new()),
            kind,
            title.to_owned(),
            String::new(),
        );
        row.state = state;
        row
    }

    fn agent(title: &str, state: Option<SessionState>) -> SwitcherRow {
        row(title, SwitcherRowKind::Agent("claude".to_owned()), state)
    }

    fn titles(rows: &[SwitcherRow]) -> Vec<&str> {
        rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn a_waiting_agent_is_lifted_over_a_slightly_better_named_row() {
        let rows = vec![
            agent("port › main", None),
            agent("api › port", Some(SessionState::Waiting)),
        ];
        let ranked = ranked(rows, &SwitcherQuery::new("port"));
        assert_eq!(titles(&ranked), ["api › port", "port › main"]);
        let rows = vec![agent("port › main", None), agent("api › port", None)];
        let ranked = super::ranked(rows, &SwitcherQuery::new("port"));
        assert_eq!(titles(&ranked), ["port › main", "api › port"]);
    }

    #[test]
    fn a_failed_agent_waits_with_the_waiting_but_a_worktree_holding_one_is_not_lifted() {
        assert!(is_waiting_agent(&agent("a", Some(SessionState::Failed))));
        assert!(!is_waiting_agent(&row(
            "a",
            SwitcherRowKind::Worktree,
            Some(SessionState::Waiting)
        )));
    }

    #[test]
    fn an_equal_match_goes_to_the_shorter_title_then_the_more_particular_kind() {
        let rows = vec![
            row(
                "api › main › zsh",
                SwitcherRowKind::Shell { is_action: false },
                None,
            ),
            row("api › main", SwitcherRowKind::Worktree, None),
        ];
        assert_eq!(
            titles(&ranked(rows, &SwitcherQuery::new("main"))),
            ["api › main", "api › main › zsh"]
        );
        let rows = vec![
            row("api", SwitcherRowKind::Command, None),
            row("api", SwitcherRowKind::Worktree, None),
        ];
        let ranked = ranked(rows, &SwitcherQuery::new("api"));
        assert_eq!(ranked[0].kind, SwitcherRowKind::Worktree);
    }

    #[test]
    fn rows_no_word_names_are_left_out_and_no_text_keeps_the_order_given() {
        let rows = vec![agent("api", None), agent("web", None)];
        assert_eq!(
            titles(&ranked(rows.clone(), &SwitcherQuery::new("we"))),
            ["web"]
        );
        assert_eq!(
            titles(&ranked(rows, &SwitcherQuery::new(""))),
            ["api", "web"]
        );
    }

    #[test]
    fn waiting_lists_the_longest_wait_first_and_other_lanes_the_newest() {
        let now = Instant::now();
        let mut older = agent("older", Some(SessionState::Waiting));
        older.since = now.checked_sub(Duration::from_secs(60));
        let mut newer = agent("newer", Some(SessionState::Waiting));
        newer.since = Some(now);
        let untimed = agent("untimed", Some(SessionState::Waiting));
        let rows = vec![untimed, newer, older];
        assert_eq!(
            titles(&by_since(rows.clone(), BoardLane::Waiting)),
            ["older", "newer", "untimed"]
        );
        assert_eq!(
            titles(&by_since(rows, BoardLane::Working)),
            ["newer", "older", "untimed"]
        );
    }
}
