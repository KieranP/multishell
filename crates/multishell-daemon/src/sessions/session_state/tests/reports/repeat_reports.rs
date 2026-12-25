use super::*;

fn claude_from(directory: &str) -> SessionStateReport {
    SessionStateReport {
        working_directory: Some(directory.to_owned()),
        pid: Some(4242),
        ..from_claude(Running)
    }
}

#[test]
fn a_report_saying_what_the_last_one_said_leaves_the_summary_unchanged() {
    let mut keeper = StateKeeper::new(None);
    let same = for_pane(Running, Some(4242));
    let claude = SessionStateReport {
        agent_id: Some("claude".to_owned()),
        ..same
    };
    keeper.take(claude.clone());
    let before = keeper.summary(at(5.0));

    keeper.take_report(&claude, at(5.0), nothing_gone);

    assert_eq!(keeper.summary(at(5.0)), before);
    let codex = SessionStateReport {
        agent_id: Some("codex".to_owned()),
        ..for_pane(Running, Some(99))
    };
    keeper.take_report(&codex, at(5.0), nothing_gone);
    assert_eq!(keeper.summary(at(5.0)).agent.as_deref(), Some("codex"));
}

#[test]
fn a_report_that_only_moves_the_agents_directory_leaves_the_summary_unchanged() {
    let mut keeper = StateKeeper::new(None);
    keeper.take(claude_from("/w/main"));
    let before = keeper.summary(at(5.0));

    keeper.take_report(&claude_from("/w/main/Sources"), at(5.0), nothing_gone);

    assert_eq!(keeper.summary(at(5.0)), before);
}
