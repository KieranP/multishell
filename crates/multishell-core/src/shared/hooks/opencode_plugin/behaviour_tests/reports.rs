use super::*;

#[test]
fn each_report_is_sent_only_once_the_one_before_it_has_exited() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let lines: Vec<String> = driver
        .run(
            &[
                Step::message(Some("parent")),
                Step::child("a", "parent", "Explore"),
                Step::interrupted("parent/a", "user"),
                Step::succeeded("parent"),
            ],
            &Options::default(),
        )
        .lines
        .into_iter()
        .filter(|line| line.starts_with('[') || line.contains("exited"))
        .collect();
    assert_eq!(lines.len(), 8, "{lines:?}");
    assert!(
        lines
            .iter()
            .enumerate()
            .all(|(index, line)| (index % 2 == 1) == line.contains("exited")),
        "{lines:?}"
    );
}

#[test]
fn a_run_of_plain_working_reports_waiting_to_be_sent_is_sent_once() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::tool("parent"),
        Step::tool("parent"),
        Step::tool("parent"),
        Step::tool("parent"),
        Step::succeeded("parent"),
    ]);
    assert_eq!(chips(&out), ["running true", "running", "done"]);
}

#[test]
fn a_working_queued_before_a_prompt_does_not_swallow_the_replys_working() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("p")),
        Step::tool("p"),
        Step::asked("p", "edit", "f"),
        Step::replied("p"),
    ]);
    assert_eq!(
        chips(&out),
        ["running true", "running", "attention edit f", "running"]
    );
}

#[test]
fn a_parents_and_childs_tool_calls_in_turn_queue_one_working_each() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::message(Some("p")), Step::child("c", "p", "Explore")];
    for _ in 0..4 {
        steps.extend([Step::tool("p"), Step::tool("p/c")]);
    }
    steps.push(Step::succeeded("p"));
    assert_eq!(
        chips(&driver.reports(&steps)),
        [
            "running true",
            "running started Explore",
            "running",
            "running working Explore",
            "done"
        ]
    );
}

#[test]
fn the_parents_done_says_it_resumes_and_lists_the_children_still_running() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::child("a", "parent", "Explore"),
        Step::child("b", "parent", "Plan"),
        Step::succeeded("parent/b"),
        Step::succeeded("parent"),
    ]);
    let done = out.last().expect("a done");
    assert_eq!(flag_value(done, "--resumes"), Some("true"));
    assert_eq!(flag_value(done, "--out"), Some("parent/a"));
}

#[test]
fn the_parents_done_with_no_child_out_lists_none() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[Step::message(Some("parent")), Step::succeeded("parent")]);
    assert_eq!(flag_value(out.last().expect("a done"), "--out"), Some(""));
}

#[test]
fn a_child_the_user_interrupted_ends_as_a_failed_one_does_and_the_parents_woken_turn_ends() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::child("a", "parent", "Explore"),
        Step::child("b", "parent", "Plan"),
        Step::succeeded("parent"),
        Step::interrupted("parent/a", "user"),
        Step::failed("parent/b"),
        Step::started("parent"),
        Step::succeeded("parent"),
    ]);
    let ends: Vec<&Vec<String>> = out
        .iter()
        .filter(|report| flag_value(report, "--subagent-phase") == Some("ended"))
        .collect();
    assert_eq!(
        ends.iter()
            .map(|report| flag_value(report, "--subagent"))
            .collect::<Vec<_>>(),
        [Some("parent/a"), Some("parent/b")]
    );
    assert!(
        ends.iter()
            .all(|report| flag_value(report, "--subagent-wakes").is_none())
    );
    assert_eq!(chips(&out[out.len() - 2..]), ["running", "done"]);
    assert_eq!(flag_value(out.last().expect("a done"), "--out"), Some(""));
}

#[test]
fn a_turn_started_with_no_prompt_is_the_woken_turn_not_a_new_one() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::started("parent"),
        Step::succeeded("parent"),
        Step::started("parent"),
        Step::succeeded("parent"),
    ]);
    assert_eq!(chips(&out), ["running true", "done", "running", "done"]);
}

#[test]
fn a_prompt_in_the_parent_starts_a_turn_and_a_tool_call_in_a_child_is_its_work() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::child("a", "parent", "Explore"),
        Step::tool("parent/a"),
        Step::succeeded("parent/a"),
        Step::succeeded("parent"),
    ]);
    assert_eq!(
        chips(&out),
        [
            "running true",
            "running started Explore",
            "running working Explore",
            "running ended Explore",
            "done"
        ]
    );
}

#[test]
fn a_failed_turn_is_an_error_and_one_the_user_interrupted_is_idle() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::failed("parent"),
        Step::message(Some("parent")),
        Step::interrupted("parent", "user"),
    ]);
    assert_eq!(
        chips(&out),
        ["running true", "error expired", "running true", "idle"]
    );
}

#[test]
fn a_superseded_turn_reports_nothing() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::message(Some("parent")),
        Step::interrupted("parent", "superseded"),
        Step::succeeded("parent"),
    ]);
    assert_eq!(chips(&out), ["running true", "running true", "done"]);
}

#[test]
fn a_message_naming_no_session_starts_no_turn() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::child("a", "parent", "Explore"),
        Step::message(None),
        Step::succeeded("parent/a"),
    ]);
    assert_eq!(
        chips(&out),
        [
            "running true",
            "running started Explore",
            "running",
            "running ended Explore"
        ]
    );
}

#[test]
fn a_permission_asked_inside_a_child_is_that_workers_prompt() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::child("a", "parent", "Plan"),
        Step::asked("parent/a", "bash", "echo hi"),
    ]);
    assert_eq!(
        chips(&out),
        [
            "running true",
            "running started Plan",
            "attention working Plan bash echo hi"
        ]
    );
}

#[test]
fn a_permission_is_reported_once_and_its_reply_puts_the_agent_back_to_work() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::asked("parent", "bash", "echo hi"),
        Step::replied("parent"),
    ]);
    assert_eq!(
        chips(&out),
        ["running true", "attention bash echo hi", "running"]
    );
}

#[test]
fn a_session_in_another_directory_reports_nothing() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("elsewhere", Some("/other")),
            Step::started("elsewhere"),
            Step::asked("elsewhere", "bash", "ls"),
            Step::succeeded("elsewhere"),
            Step::started("unknown"),
            Step::succeeded("unknown"),
        ],
        json!({"unknown": {"id": "unknown", "directory": "/other"}}),
    );
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_session_only_the_bus_names_is_looked_up_and_reported_when_it_is_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[Step::started("resumed"), Step::succeeded("resumed")],
        json!({"resumed": {"id": "resumed"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn every_report_names_the_plugins_directory() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[Step::message(Some("parent")), Step::succeeded("parent")]);
    assert_eq!(
        out.iter()
            .map(|report| flag_value(report, "--cwd"))
            .collect::<Vec<_>>(),
        [Some("/w"), Some("/w")]
    );
}

#[test]
fn under_the_background_service_the_helper_is_told_of_no_tab_and_finds_the_app_itself() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let steps = [Step::message(Some("parent")), Step::succeeded("parent")];
    assert_eq!(
        driver.helper_environments(&steps, true),
        [Map::new(), Map::new()]
    );
    let standalone = driver.helper_environments(&steps, false);
    assert_eq!(
        standalone
            .iter()
            .map(|handed| handed.get("session").and_then(Value::as_str))
            .collect::<Vec<_>>(),
        [Some("TAB"), Some("TAB")],
        "the tab's own is inherited"
    );
}

#[test]
fn under_the_background_service_a_command_the_agent_runs_is_told_of_no_tab() {
    let Some(driver) = Driver::found() else {
        return;
    };
    assert!(driver.pane_variables_left(true).is_empty());
    assert_eq!(
        driver.pane_variables_left(false),
        [
            "MULTISHELL_APP_PID",
            "MULTISHELL_BRANCH",
            "MULTISHELL_PANE_ID",
            "MULTISHELL_PORT",
            "MULTISHELL_SOCKET",
            "MULTISHELL_TAB_ID",
            "MULTISHELL_TASK",
            "MULTISHELL_WORKTREE_ID",
            "MULTISHELL_WORKTREE_PATH",
        ]
    );
}

#[test]
fn past_the_ended_child_limit_only_the_oldest_leaves_the_roster_and_rejoins_as_a_child() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let steps = Step::ended_children("parent", ENDED_CHILD_LIMIT + 1);
    let ended = driver.reports(&steps).len();
    let remembered = driver.reports(&[steps.clone(), vec![Step::tool("parent/e1")]].concat());
    let forgotten = driver.reports(&[steps, vec![Step::tool("parent/e0")]].concat());
    assert_eq!(
        remembered.len(),
        ended,
        "the second child's late call says nothing"
    );
    assert_eq!(
        forgotten
            .iter()
            .skip(ended)
            .map(|report| flag_value(report, "--subagent"))
            .collect::<Vec<_>>(),
        [Some("parent/e0"), Some("parent/e0")],
        "the first child's call starts it again as a child, never the parent's"
    );
}

#[test]
fn an_event_after_a_child_has_ended_reports_nothing() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::child("a", "parent", "Explore"),
        Step::succeeded("parent/a"),
        Step::succeeded("parent/a"),
        Step::tool("parent/a"),
    ]);
    assert_eq!(
        chips(&out),
        ["running started Explore", "running ended Explore"]
    );
}

#[test]
fn a_child_running_and_ending_over_and_over_keeps_one_place_among_the_ended_ids() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::child("a", "parent", "Explore"),
        Step::child("b", "parent", "Plan"),
        Step::succeeded("parent/b"),
    ];
    for _ in 0..=ENDED_CHILD_LIMIT {
        steps.extend([Step::started("parent/a"), Step::succeeded("parent/a")]);
    }
    steps.push(Step::succeeded("parent/b"));
    let out = chips(&driver.reports(&steps));
    assert_eq!(
        out.last().map(String::as_str),
        Some("running ended Explore"),
        "b's late end says nothing"
    );
    assert!(
        !out.iter().any(|chip| chip == "done"),
        "and is not read as the parent's Done"
    );
}

#[test]
fn a_resumed_childs_first_message_starts_no_turn_of_the_parents() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("parent")),
            Step::message(Some("parent/a")),
            Step::succeeded("parent/a"),
        ],
        json!({"parent/a": {"id": "parent/a", "parentID": "parent"}}),
    );
    assert_eq!(
        chips(&out),
        [
            "running true",
            "running started",
            "running working",
            "running ended"
        ]
    );
}

#[test]
fn a_child_of_a_child_names_its_parent_and_a_child_of_the_session_names_none() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::child("a", "parent", "general"),
        Step::child("b", "parent/a", "explore"),
        Step::tool("parent/a/b"),
    ]);
    assert_eq!(
        out.iter()
            .filter(|report| flag_value(report, "--subagent").is_some())
            .map(|report| flag_value(report, "--subagent-parent"))
            .collect::<Vec<_>>(),
        [None, Some("parent/a"), Some("parent/a")]
    );
}

#[test]
fn a_resumed_child_of_a_child_names_its_parent_once_looked_up() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("parent")),
            Step::child("a", "parent", "general"),
            Step::message(Some("parent/a/b")),
        ],
        json!({"parent/a/b": {"id": "parent/a/b", "parentID": "parent/a"}}),
    );
    assert_eq!(
        out.iter()
            .filter(|report| flag_value(report, "--subagent") == Some("parent/a/b"))
            .map(|report| flag_value(report, "--subagent-parent"))
            .collect::<Vec<_>>(),
        [Some("parent/a"), Some("parent/a")]
    );
}

#[test]
fn a_lookup_that_fails_leaves_the_session_the_parents() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[Step::message(Some("parent")), Step::succeeded("parent")],
        json!({"parent": {"throws": "true"}}),
    );
    assert_eq!(chips(&out), ["running true", "done"]);
}

#[test]
fn the_parent_is_looked_up_once_however_the_lookup_ends() {
    let Some(driver) = Driver::found() else {
        return;
    };
    for sessions in [json!({}), json!({"parent": {"hangs": "true"}})] {
        let out = driver.run(
            &[
                Step::message(Some("parent")),
                Step::tool("parent"),
                Step::tool("parent"),
                Step::succeeded("parent"),
            ],
            &Options::knowing(sessions.clone()),
        );
        assert_eq!(
            chips(&out.reports),
            ["running true", "running", "done"],
            "the second collapses, knowing {sessions}"
        );
        assert_eq!(out.lookups, 1, "knowing {sessions}");
    }
}

#[test]
fn a_child_whose_lookup_answers_after_the_bound_is_put_back_when_it_lands() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("parent/a")),
            Step::answer_late_lookups(),
            Step::succeeded("parent/a"),
        ],
        json!({"parent/a": {"id": "parent/a", "parentID": "parent", "late": "true"}}),
    );
    assert_eq!(
        chips(&out),
        ["running true", "running started", "running ended"]
    );
}

#[test]
fn a_child_put_back_by_a_lookup_is_not_started_again_by_a_late_creation() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("parent/a")),
            Step::child("a", "parent", "Explore"),
            Step::succeeded("parent/a"),
        ],
        json!({"parent/a": {"id": "parent/a", "parentID": "parent"}}),
    );
    assert_eq!(
        chips(&out),
        ["running started", "running working", "running ended"]
    );
}

#[test]
fn a_child_the_roster_forgot_is_read_as_a_child_when_resumed_not_as_the_parent() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::message(Some("parent"))];
    steps.extend(Step::ended_children("parent", ENDED_CHILD_LIMIT + 1));
    steps.extend([Step::started("parent/e0"), Step::succeeded("parent/e0")]);
    let out = chips(&driver.reports_knowing(
        &steps,
        json!({"parent/e0": {"id": "parent/e0", "parentID": "parent", "agent": "Explore"}}),
    ));
    assert!(
        !out.iter().any(|chip| chip == "done"),
        "the parent's turn is still running"
    );
    assert_eq!(
        out[out.len() - 2..],
        ["running working Explore", "running ended Explore"]
    );
}

#[test]
fn a_lookup_for_another_session_holds_back_no_event_of_this_one() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let options = Options {
        bounds: Bounds::AfterASecond,
        ..Options::knowing(json!({"unknown": {"hangs": "true"}}))
    };
    let out = driver.run(
        &[
            Step::message(Some("parent")),
            Step::started("unknown"),
            Step::succeeded("parent"),
            Step::message(Some("parent")),
        ],
        &options,
    );
    assert_eq!(
        chips(&out.reports),
        ["running true", "done", "running true"]
    );
}

#[test]
fn a_session_only_the_bus_names_is_reported_once_a_slow_lookup_lands() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("resumed"),
            Step::answer_late_lookups(),
            Step::succeeded("resumed"),
        ],
        json!({"resumed": {"id": "resumed", "late": "true"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn a_shutdown_reports_nothing_and_a_run_ended_for_inactivity_has_failed() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::message(Some("parent")),
        Step::interrupted("parent", "shutdown"),
        Step::interrupted("parent", "inactivity"),
    ]);
    assert_eq!(chips(&out), ["running true", "error"]);
}

#[test]
fn each_sessions_done_is_its_own() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::created("first", Some("/w")),
        Step::created("second", Some("/w")),
        Step::message(Some("first")),
        Step::started("second"),
        Step::succeeded("first"),
        Step::succeeded("second"),
    ]);
    assert_eq!(chips(&out), ["running true", "running", "done", "done"]);
}

#[test]
fn a_setup_that_fails_to_register_a_hook_stops_reading_the_bus() {
    let Some(driver) = Driver::found() else {
        return;
    };
    for throws_at_once in [false, true] {
        let options = Options {
            tool_hook_rejects: !throws_at_once,
            tool_hook_throws: throws_at_once,
            ..Options::default()
        };
        let out = driver.run(
            &[
                Step::created("here", Some("/w")),
                Step::started("here"),
                Step::succeeded("here"),
            ],
            &options,
        );
        assert!(
            out.reports.is_empty(),
            "throwing at once: {throws_at_once}, {:?}",
            out.reports
        );
    }
}

#[test]
fn a_sessions_done_lists_only_its_own_children_as_out() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::created("first", Some("/w")),
        Step::created("second", Some("/w")),
        Step::message(Some("first")),
        Step::child("a", "first", "Explore"),
        Step::child("b", "first/a", "Explore"),
        Step::message(Some("second")),
        Step::succeeded("second"),
        Step::succeeded("first"),
    ]);
    assert_eq!(
        dones(&out)
            .map(|done| flag_value(done, "--out"))
            .collect::<Vec<_>>(),
        [Some(""), Some("first/a,first/a/b")]
    );
}

#[test]
fn a_child_whose_run_ends_before_its_late_answer_ends_as_a_child() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let options = Options {
        bounds: Bounds::Never,
        ..Options::knowing(
            json!({"parent/a": {"id": "parent/a", "parentID": "parent", "late": "true"}}),
        )
    };
    let out = driver
        .run(
            &[
                Step::message(Some("parent")),
                Step::tool("parent/a").unawaited(),
                Step::succeeded("parent/a"),
                Step::answer_late_lookups(),
                Step::succeeded("parent"),
            ],
            &options,
        )
        .reports;
    assert_eq!(
        dones(&out)
            .map(|done| flag_value(done, "--out"))
            .collect::<Vec<_>>(),
        [Some("")],
        "the parent's alone, nothing out"
    );
    assert!(
        out.iter()
            .any(|report| flag_value(report, "--subagent-phase") == Some("ended"))
    );
}

#[test]
fn a_child_whose_run_ended_before_an_answer_past_the_bound_joins_the_roster_ended() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::message(Some("p/c")),
            Step::child("g", "p/c", "Explore"),
            Step::succeeded("p/c"),
            Step::answer_late_lookups(),
            Step::succeeded("p"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    );
    assert_eq!(
        out.iter()
            .filter(|report| flag_value(report, "--subagent") == Some("p/c"))
            .map(|report| flag_value(report, "--subagent-phase"))
            .collect::<Vec<_>>(),
        [Some("started"), Some("ended")],
        "its end wakes the worktree and leaves nothing out"
    );
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("p/c/g")
    );
}

#[test]
fn a_childs_late_answer_landing_after_its_parents_done_joins_the_roster_quietly() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::message(Some("p/c")),
            Step::started("p/c"),
            Step::succeeded("p/c"),
            Step::started("p"),
            Step::succeeded("p"),
            Step::answer_late_lookups(),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    );
    assert_eq!(
        chips(&out).last().map(String::as_str),
        Some("done"),
        "the parent's Done stands"
    );
}

#[test]
fn a_grandchilds_late_answer_landing_after_the_sessions_done_joins_the_roster_quietly() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::child("c", "p", "Explore"),
            Step::tool("p/c/g"),
            Step::succeeded("p/c/g"),
            Step::succeeded("p/c"),
            Step::started("p"),
            Step::succeeded("p"),
            Step::answer_late_lookups(),
        ],
        json!({"p/c/g": {"id": "p/c/g", "parentID": "p/c", "late": "true"}}),
    );
    assert_eq!(
        chips(&out).last().map(String::as_str),
        Some("done"),
        "the session's Done stands"
    );
}

#[test]
fn a_childs_late_answer_leaves_its_parents_own_prompt_standing() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::tool("p/c"),
            Step::asked("p", "edit", "x.swift"),
            Step::asked("p/c", "bash", "ls"),
            Step::answer_late_lookups(),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    );
    assert_prompt_left_standing(&out, "edit x.swift");
}

#[test]
fn a_childs_late_answer_leaves_another_sessions_prompt_standing() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::created("q", Some("/w")),
            Step::message(Some("p")),
            Step::message(Some("q")),
            Step::tool("p/c"),
            Step::asked("q", "edit", "q.swift"),
            Step::asked("p/c", "bash", "ls"),
            Step::answer_late_lookups(),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    );
    assert_prompt_left_standing(&out, "edit q.swift");
}

#[test]
fn a_prompt_a_child_raised_as_its_own_becomes_the_workers_once_its_late_answer_lands() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::message(Some("p/c")),
            Step::asked("p/c", "bash", "ls"),
            Step::answer_late_lookups(),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    );
    let after_asking: Vec<&Vec<String>> = out
        .iter()
        .skip_while(|report| state(report) != Some("attention"))
        .skip(1)
        .collect();
    assert!(
        after_asking
            .iter()
            .any(|report| is_the_agents_own_working(report)),
        "the agent's own prompt is answered: {out:?}"
    );
    let last = after_asking.last().expect("a report after asking");
    assert_eq!(
        (state(last), flag_value(last, "--subagent")),
        (Some("attention"), Some("p/c")),
        "and raised again as the worker's"
    );
}

#[test]
fn under_the_service_a_done_lists_every_sessions_children_as_out() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let options = Options {
        as_service: true,
        ..Options::default()
    };
    let out = driver
        .run(
            &[
                Step::created("first", Some("/w")),
                Step::created("second", Some("/w")),
                Step::message(Some("second")),
                Step::child("a", "second", "Explore"),
                Step::message(Some("first")),
                Step::succeeded("first"),
            ],
            &options,
        )
        .reports;
    let done = dones(&out).last().expect("a done");
    assert_eq!(flag_value(done, "--out"), Some("second/a"));
}

fn dones(reports: &[Vec<String>]) -> impl Iterator<Item = &Vec<String>> {
    reports
        .iter()
        .filter(|report| state(report) == Some("done"))
}

fn is_the_agents_own_working(report: &[String]) -> bool {
    state(report) == Some("running") && flag_value(report, "--subagent").is_none()
}

/// The late answer made `p/c` a child, and nothing put the agent back to work
/// after it raised `message`.
fn assert_prompt_left_standing(out: &[Vec<String>], message: &str) {
    assert!(
        out.iter()
            .any(|report| flag_value(report, "--message") == Some(message)),
        "{out:?}"
    );
    assert!(
        out.iter()
            .any(|report| flag_value(report, "--subagent") == Some("p/c")),
        "the late answer made a child: {out:?}"
    );
    assert!(
        !out.iter()
            .skip_while(|report| flag_value(report, "--message") != Some(message))
            .skip(1)
            .any(|report| is_the_agents_own_working(report)),
        "nothing answers the prompt: {out:?}"
    );
}
