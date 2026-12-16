//! A CircleCI phase and outcome as one status: its API's words exactly,
//! others loosely, and a word neither knows is no status.

use super::CiRunStatus;

const LOOSE_WORDS: [(&str, CiRunStatus); 9] = [
    ("success", CiRunStatus::Passed),
    ("fail", CiRunStatus::Failed),
    ("error", CiRunStatus::Failed),
    ("cancel", CiRunStatus::Cancelled),
    ("hold", CiRunStatus::OnHold),
    ("approval", CiRunStatus::OnHold),
    ("run", CiRunStatus::Running),
    ("pend", CiRunStatus::Running),
    ("progress", CiRunStatus::Running),
];
/// A word that denies one, `unsuccessful`, says nothing a guess could use.
const NEGATIONS: [&str; 4] = ["un", "not", "no_", "non"];
/// The phases a run has left once it stops changing: 1.11 prints `ended`.
const ENDED_PHASES: [&str; 4] = ["ended", "completed", "finished", "done"];
/// Said while the run's other jobs still go.
const FAILING: &str = "failing";

fn exactly(word: &str) -> Option<CiRunStatus> {
    match word {
        "success" | "succeeded" | "passed" => Some(CiRunStatus::Passed),
        "failed"
        | FAILING
        | "error"
        | "errored"
        | "infrastructure_fail"
        | "timedout"
        | "unauthorized" => Some(CiRunStatus::Failed),
        "canceled" | "cancelled" | "not_run" => Some(CiRunStatus::Cancelled),
        "on_hold" | "needs_approval" => Some(CiRunStatus::OnHold),
        "running" | "started" | "queued" | "not_running" | "blocked" | "pending" | "created"
        | "setup" | "setup-pending" => Some(CiRunStatus::Running),
        _ => None,
    }
}

fn loosely(word: &str) -> Option<CiRunStatus> {
    if NEGATIONS.iter().any(|it| word.starts_with(it)) {
        return None;
    }
    LOOSE_WORDS
        .iter()
        .find(|(fragment, _)| word.contains(fragment))
        .map(|(_, status)| *status)
}

/// The current outcome first, which a rerun moves; then the outcome, then the
/// phase, which says what is still under way.
pub(super) fn status(
    phase: Option<&str>,
    outcome: Option<&str>,
    current_outcome: Option<&str>,
) -> Option<CiRunStatus> {
    // Each word in full before the next: a rerun's current outcome in a new
    // word still outranks the first attempt's.
    [current_outcome, outcome, phase]
        .into_iter()
        .flatten()
        .map(str::to_lowercase)
        .find_map(|word| exactly(&word).or_else(|| loosely(&word)))
}

/// With no phase, one that is itself an outcome such as `errored`, or one
/// neither list knows, the outcome says.
pub(super) fn is_finished(phase: Option<&str>, status: CiRunStatus) -> bool {
    let Some(phase) = phase.map(str::to_lowercase) else {
        return is_settled(status);
    };
    // A rerun moves the current outcome before the phase leaves `ended`.
    if ENDED_PHASES.contains(&phase.as_str()) {
        return is_settled(status);
    }
    phase != FAILING && is_settled(self::status(Some(&phase), None, None).unwrap_or(status))
}

/// `Unknown` is settled, or a word this build lacks would be asked every minute.
fn is_settled(status: CiRunStatus) -> bool {
    !matches!(status, CiRunStatus::Running | CiRunStatus::OnHold)
}

#[cfg(test)]
mod tests {
    use CiRunStatus::{Cancelled, Failed, OnHold, Passed, Running, Unknown};

    use super::*;

    #[test]
    fn circlecis_own_words_read_as_their_status() {
        for (phase, outcome, expected) in [
            ("completed", Some("success"), Passed),
            ("completed", Some("failed"), Failed),
            ("running", Some("failing"), Failed),
            ("completed", Some("canceled"), Cancelled),
            ("on_hold", None, OnHold),
            ("running", None, Running),
            ("created", None, Running),
            ("started", None, Running),
            ("completed", Some("infrastructure_fail"), Failed),
            ("completed", Some("not_run"), Cancelled),
            ("queued", Some("not_running"), Running),
        ] {
            assert_eq!(
                status(Some(phase), outcome, None),
                Some(expected),
                "{phase}"
            );
        }
    }

    #[test]
    fn a_reruns_current_outcome_wins_over_the_first_though_only_loosely_known() {
        assert_eq!(
            status(Some("running"), Some("success"), Some("failed")),
            Some(Failed)
        );
        assert_eq!(
            status(Some("ended"), Some("failed"), Some("rerunning")),
            Some(Running)
        );
    }

    #[test]
    fn words_in_another_case_or_form_are_matched_loosely_and_a_denied_one_not_at_all() {
        assert_eq!(
            status(Some("COMPLETED"), Some("SUCCESS"), None),
            Some(Passed)
        );
        assert_eq!(
            status(None, Some("Cancelled by user"), None),
            Some(Cancelled)
        );
        assert_eq!(status(Some("awaiting_approval"), None, None), Some(OnHold));
        assert_eq!(status(Some("completed"), Some("mystery"), None), None);
        assert_eq!(status(None, Some("unsuccessful"), None), None);
        assert_eq!(status(None, Some("not_failed"), None), None);
        assert_eq!(status(None, None, None), None);
    }

    #[test]
    fn a_run_has_finished_once_its_phase_ended_or_else_its_outcome_settled() {
        for (phase, outcome, expected) in [
            (Some("errored"), Failed, true),
            (Some("ended"), Passed, true),
            (Some("ended"), Running, false),
            (Some("running"), Failed, false),
            (Some("failing"), Failed, false),
            (Some("created"), Running, false),
            (Some("mystery"), Unknown, true),
            (None, Unknown, true),
            (Some("complete"), Passed, true),
            (Some("complete"), Running, false),
            (Some("in_progress"), Failed, false),
            (Some("awaiting_approval"), Cancelled, false),
        ] {
            assert_eq!(
                is_finished(phase, outcome),
                expected,
                "{phase:?} {outcome:?}"
            );
        }
    }
}
