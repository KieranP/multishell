//! Whether a report raises a banner, and its words. Only reports, never
//! engine activity: a bell in a background tab is a dot, not a banner.

use std::time::Duration;

use multishell_core::model::settings::{NotifiableState, NotificationPreference};
use multishell_daemon::{SessionState, StateNews};

use crate::words::t;

/// A command shorter than this earns no banner: a shell hook reports `ls`
/// and a build alike, and only the build should be heard from.
pub(crate) const SHORTEST_NOTIFIED_SECONDS: u64 = 10;

/// A pane on screen needs no banner: in view, and the window looked at.
pub(crate) fn should_notify(
    news: &StateNews,
    preference: NotificationPreference,
    is_on_screen: bool,
) -> bool {
    let is_asked_for = notifiable_state(news.state).is_some_and(|state| preference.notifies(state));
    // A permission prompt reports twice; the dot moves on the first and the
    // banner comes with the second.
    if news.is_silent || !is_asked_for {
        return false;
    }
    let is_finished = matches!(news.state, SessionState::Done | SessionState::Failed);
    if is_finished
        && news
            .duration
            .is_some_and(|it| it < Duration::from_secs(SHORTEST_NOTIFIED_SECONDS))
    {
        return false;
    }
    !is_on_screen
}

/// The pane's title, or the worktree's name for a report naming only a
/// directory, then where it is.
pub(crate) fn notification_title(subject: &str, project: &str, worktree: &str) -> String {
    t!(
        "notification-title",
        subject = subject,
        project = project,
        worktree = worktree
    )
}

/// The agent's own question, else the report's words, else the state in words.
pub(crate) fn notification_body(news: &StateNews) -> String {
    if news.asks_question {
        return t!("notification-agent-question");
    }
    if let Some(message) = news.message.as_deref().filter(|it| !it.is_empty()) {
        return message.to_owned();
    }
    match news.state {
        SessionState::Waiting => t!("notification-attention"),
        SessionState::Done => t!("notification-done"),
        SessionState::Failed => t!("notification-error"),
        SessionState::Running => t!("state-running"),
    }
}

fn notifiable_state(state: SessionState) -> Option<NotifiableState> {
    match state {
        SessionState::Running => None,
        SessionState::Waiting => Some(NotifiableState::Attention),
        SessionState::Done => Some(NotifiableState::Done),
        SessionState::Failed => Some(NotifiableState::Failed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_state() -> NotificationPreference {
        let mut preference = NotificationPreference::default();
        for &state in NotifiableState::ALL {
            preference.set(state, true);
        }
        preference
    }

    fn waiting_only() -> NotificationPreference {
        let mut preference = NotificationPreference::default();
        preference.set(NotifiableState::Attention, true);
        preference
    }

    fn news(state: SessionState) -> StateNews {
        StateNews {
            state,
            message: None,
            duration: None,
            is_silent: false,
            asks_question: false,
        }
    }

    #[test]
    fn a_banner_needs_the_pane_off_screen_and_its_state_in_the_preference() {
        let waiting = news(SessionState::Waiting);
        assert!(!should_notify(&waiting, every_state(), true));
        assert!(should_notify(&waiting, every_state(), false));
        assert!(should_notify(
            &news(SessionState::Done),
            every_state(),
            false
        ));
        assert!(!should_notify(
            &news(SessionState::Done),
            waiting_only(),
            false
        ));
        assert!(!should_notify(
            &news(SessionState::Running),
            every_state(),
            false
        ));
    }

    #[test]
    fn a_silent_report_moves_the_dot_and_raises_no_banner() {
        let silent = StateNews {
            is_silent: true,
            ..news(SessionState::Waiting)
        };
        assert!(!should_notify(&silent, every_state(), false));
    }

    #[test]
    fn a_short_command_earns_no_banner_but_an_agent_or_a_long_one_does() {
        let finished_after = |state, milliseconds: Option<u64>| StateNews {
            duration: milliseconds.map(Duration::from_millis),
            ..news(state)
        };
        let done = SessionState::Done;
        assert!(!should_notify(
            &finished_after(done, Some(200)),
            every_state(),
            false
        ));
        assert!(should_notify(
            &finished_after(done, Some(45_000)),
            every_state(),
            false
        ));
        assert!(should_notify(
            &finished_after(done, None),
            every_state(),
            false
        ));
        let waiting = finished_after(SessionState::Waiting, Some(100));
        assert!(should_notify(&waiting, every_state(), false));
    }

    #[test]
    fn the_body_prefers_the_reports_words() {
        let said = StateNews {
            message: Some("Needs Bash".to_owned()),
            ..news(SessionState::Waiting)
        };
        assert_eq!(notification_body(&said), "Needs Bash");
        let blank = StateNews {
            message: Some(String::new()),
            ..news(SessionState::Waiting)
        };
        assert_eq!(notification_body(&blank), "Waiting on you.");
        assert_eq!(notification_body(&news(SessionState::Done)), "Finished.");
        assert_eq!(
            notification_body(&news(SessionState::Failed)),
            "Finished with an error."
        );
    }

    #[test]
    fn an_agents_own_question_is_worded_by_the_app() {
        let question = StateNews {
            asks_question: true,
            ..news(SessionState::Waiting)
        };
        assert_eq!(notification_body(&question), "An agent needs your input");
    }

    #[test]
    fn an_agents_question_is_said_over_the_reports_words() {
        let question = StateNews {
            asks_question: true,
            message: Some("Claude needs your permission".to_owned()),
            ..news(SessionState::Waiting)
        };
        assert_eq!(notification_body(&question), "An agent needs your input");
    }

    #[test]
    fn the_title_puts_the_subject_before_where_it_is() {
        assert_eq!(
            notification_title("claude", "acme", "feat"),
            "claude · acme › feat"
        );
    }
}
