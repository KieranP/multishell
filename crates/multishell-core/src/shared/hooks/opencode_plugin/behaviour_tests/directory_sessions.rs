use super::*;

fn has_attention(chips: &[String]) -> bool {
    chips.iter().any(|chip| chip.starts_with("attention"))
}

fn last(chips: &[String]) -> Option<&str> {
    chips.last().map(String::as_str)
}

fn out_set(report: &[String]) -> Vec<&str> {
    let mut out: Vec<&str> = flag_value(report, "--out")
        .unwrap_or_default()
        .split(',')
        .filter(|id| !id.is_empty())
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn an_envelope_naming_the_directory_settles_whose_session_it_is_with_no_lookup() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("elsewhere").located("/other"),
            Step::started("here").located("/w"),
            Step::succeeded("here"),
        ],
        json!({"elsewhere": {"id": "elsewhere"}, "here": {"throws": "true"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn an_envelope_location_naming_no_directory_is_asked_about() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("here").located_nowhere(),
            Step::succeeded("here").located_nowhere(),
        ],
        json!({"here": {"id": "here"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn an_event_the_plugin_does_not_read_asks_nothing() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let delta = Step::event(
        "message.part.delta",
        json!({"sessionID": "unknown", "delta": "text"}),
    );
    let out = driver.run(
        &[delta.clone(), delta.clone(), delta],
        &Options::knowing(json!({"unknown": {"throws": "true"}})),
    );
    assert!(out.reports.is_empty(), "{:?}", out.reports);
    assert_eq!(out.lookups, 0);
}

#[test]
fn a_lookup_naming_another_directory_outweighs_an_envelope_naming_this_one() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("moved").located("/w"),
            Step::succeeded("moved").located("/w"),
        ],
        json!({"moved": {"id": "moved", "directory": "/other"}}),
    );
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_creation_naming_no_directory_leaves_the_session_to_be_asked_about() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("unplaced", None),
            Step::started("unplaced"),
            Step::succeeded("unplaced"),
        ],
        json!({"unplaced": {"id": "unplaced"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn a_lookup_answering_no_directory_leaves_the_envelope_to_say() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("here").located("/w"),
            Step::succeeded("here").located("/w"),
        ],
        json!({"here": {"id": "here", "unplaced": "true"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn a_session_a_hook_named_is_asked_about_again_once_forgotten() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::message(Some("named"))];
    steps.extend(Step::sessions_created("/w", PLACEMENT_LIMIT + 1));
    steps.push(Step::started("named"));
    let out = driver.run(
        &steps,
        &Options::knowing(json!({"named": {"id": "named", "directory": "/other"}})),
    );
    assert_eq!(
        out.lookups, 2,
        "once for the hook, once after it was forgotten"
    );
}

#[test]
fn a_child_whose_answer_names_no_directory_is_still_a_child_of_a_parent_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("parent")),
            Step::message(Some("parent/a")),
        ],
        json!({"parent/a": {"id": "parent/a", "parentID": "parent", "unplaced": "true"}}),
    );
    assert_eq!(
        chips(&out),
        ["running true", "running started", "running working"]
    );
}

#[test]
fn a_child_a_hook_named_before_its_creation_stays_a_child_once_the_roster_forgets_it() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::message(Some("parent")),
        Step::message(Some("parent/a")),
        Step::child("a", "parent", "Explore"),
        Step::succeeded("parent/a"),
    ];
    steps.extend(Step::ended_children("parent", ENDED_CHILD_LIMIT + 1));
    steps.extend([Step::started("parent/a"), Step::succeeded("parent/a")]);
    let out = chips(&driver.reports_knowing(&steps, json!({"parent/a": {"throws": "true"}})));
    assert!(!out.iter().any(|chip| chip == "done"), "{out:?}");
}

#[test]
fn a_session_a_hook_named_stays_here_when_a_late_answer_names_elsewhere() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("named")),
            Step::answer_late_lookups(),
            Step::succeeded("named"),
        ],
        json!({"named": {"id": "named", "directory": "/other", "late": "true"}}),
    );
    assert_eq!(chips(&out), ["running true", "done"]);
}

#[test]
fn a_session_whose_answer_names_a_parent_is_a_child_wherever_it_was_placed() {
    let Some(driver) = Driver::found() else {
        return;
    };
    for by_envelope in [false, true] {
        let steps = if by_envelope {
            vec![
                Step::started("parent/a").located("/w"),
                Step::succeeded("parent/a").located("/w"),
            ]
        } else {
            vec![Step::tool("parent/a"), Step::succeeded("parent/a")]
        };
        let out = driver.reports_knowing(
            &steps,
            json!({"parent/a": {"id": "parent/a", "parentID": "parent", "unplaced": "true"}}),
        );
        assert_eq!(
            chips(&out),
            ["running started", "running working", "running ended"],
            "placed by envelope: {by_envelope}"
        );
    }
}

#[test]
fn a_late_answer_naming_a_parent_makes_a_child_of_a_session_a_hook_named() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::tool("parent/a"),
            Step::answer_late_lookups(),
            Step::succeeded("parent/a"),
        ],
        json!({"parent/a": {
            "id": "parent/a", "parentID": "parent", "unplaced": "true", "late": "true",
        }}),
    ));
    assert!(!out.iter().any(|chip| chip == "done"), "{out:?}");
    assert_eq!(last(&out), Some("running ended"));
}

#[test]
fn an_event_during_a_hooks_lookup_is_the_hooked_sessions() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[Step::tool("s").unawaited(), Step::asked("s", "bash", "ls")],
        json!({"s": {"throws": "true"}}),
    );
    assert_eq!(chips(&out), ["running", "attention bash ls"]);
}

#[test]
fn a_session_a_hook_named_stays_here_when_its_creation_names_elsewhere() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("named")),
            Step::created("named", Some("/w/sub")),
            Step::succeeded("named"),
        ],
        json!({"named": {"id": "named"}}),
    );
    assert_eq!(chips(&out), ["running true", "done"]);
}

#[test]
fn a_creation_naming_a_parent_makes_a_child_of_a_session_a_hook_named() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::tool("parent/a"),
            Step::created_child("a", "parent", "Explore", None),
            Step::succeeded("parent/a"),
        ],
        json!({"parent/a": {"throws": "true"}}),
    ));
    assert!(!out.iter().any(|chip| chip == "done"), "{out:?}");
    assert_eq!(last(&out), Some("running ended Explore"));
}

#[test]
fn a_session_moved_away_is_another_directorys_and_one_moved_here_is_this_ones() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::created("leaving", Some("/w")),
        Step::message(Some("leaving")),
        Step::moved("leaving", "/other"),
        Step::started("leaving").located("/other"),
        Step::succeeded("leaving").located("/other"),
        Step::created("arriving", Some("/other")),
        Step::moved("arriving", "/w"),
        Step::started("arriving"),
        Step::succeeded("arriving"),
    ]);
    assert_eq!(chips(&out), ["running true", "idle", "running", "done"]);
}

#[test]
fn a_session_moved_away_mid_turn_leaves_its_turn_and_children_ended_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports(&[
        Step::created("leaving", Some("/w")),
        Step::message(Some("leaving")),
        Step::child("a", "leaving", "Explore"),
        Step::moved("leaving", "/other"),
    ]);
    assert_eq!(
        chips(&out),
        [
            "running true",
            "running started Explore",
            "running ended Explore",
            "idle"
        ]
    );
}

#[test]
fn a_late_answer_does_not_undo_a_move() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::tool("s"),
            Step::moved("s", "/other"),
            Step::answer_late_lookups(),
            Step::started("s").located("/other"),
            Step::succeeded("s").located("/other"),
        ],
        json!({"s": {"id": "s", "late": "true"}}),
    );
    assert_eq!(chips(&out), ["running", "idle"]);
}

#[test]
fn a_session_moved_away_after_its_done_or_while_asking_goes_idle_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let after_done = chips(&driver.reports(&[
        Step::created("leaving", Some("/w")),
        Step::message(Some("leaving")),
        Step::child("a", "leaving", "Explore"),
        Step::succeeded("leaving"),
        Step::moved("leaving", "/other"),
    ]));
    assert_eq!(
        after_done[after_done.len() - 2..],
        ["running ended Explore", "idle"]
    );
    let asking = chips(&driver.reports(&[
        Step::created("leaving", Some("/w")),
        Step::message(Some("leaving")),
        Step::asked("leaving", "bash", "ls"),
        Step::moved("leaving", "/other"),
    ]));
    assert_eq!(last(&asking), Some("idle"));
}

#[test]
fn a_moved_sessions_child_running_later_reports_nothing_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports(&[
        Step::created("leaving", Some("/w")),
        Step::message(Some("leaving")),
        Step::child("a", "leaving", "Explore"),
        Step::moved("leaving", "/other"),
        Step::started("leaving/a"),
        Step::succeeded("leaving/a"),
    ]));
    assert_eq!(last(&out), Some("idle"), "nothing after the move's own end");
}

#[test]
fn a_session_moved_back_gets_its_children_back() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::message(Some("p")),
            Step::child("a", "p", "Explore"),
            Step::moved("p", "/other"),
            Step::moved("p", "/w"),
            Step::started("p/a"),
            Step::succeeded("p/a"),
        ],
        json!({"p/a": {"id": "p/a", "parentID": "p", "agent": "Explore"}}),
    ));
    assert_eq!(
        out[out.len() - 2..],
        ["running working Explore", "running ended Explore"]
    );
}

#[test]
fn a_session_forgotten_among_the_latest_still_ends_here_when_moved_away() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::created("p", Some("/w")), Step::message(Some("p"))];
    steps.extend(Step::sessions_created("/w", PLACEMENT_LIMIT + 1));
    steps.push(Step::moved("p", "/other"));
    assert_eq!(chips(&driver.reports(&steps)), ["running true", "idle"]);
}

#[test]
fn a_child_answered_after_its_parent_moved_away_is_elsewheres_too() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::message(Some("p")),
            Step::started("p/a"),
            Step::moved("p", "/other"),
            Step::answer_late_lookups(),
            Step::succeeded("p/a"),
        ],
        json!({"p/a": {"id": "p/a", "parentID": "p", "late": "true"}}),
    );
    assert_eq!(chips(&out), ["running true", "idle"]);
}

#[test]
fn a_hook_named_child_of_another_directorys_session_stays_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::started("p").located("/other"),
            Step::message(Some("c")),
            Step::succeeded("c"),
        ],
        json!({"c": {"id": "c", "parentID": "p"}}),
    ));
    assert!(
        last(&out).is_some_and(|chip| chip.ends_with("ended") || chip == "done"),
        "{out:?}"
    );
}

#[test]
fn a_session_moved_here_brings_its_children_from_elsewhere() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/other")),
            Step::created_child("a", "p", "Explore", Some("/other")),
            Step::moved("p", "/w"),
            Step::message(Some("p")),
            Step::started("p/a"),
            Step::succeeded("p/a"),
            Step::succeeded("p"),
        ],
        json!({"p/a": {"id": "p/a", "parentID": "p", "agent": "Explore"}}),
    );
    assert!(
        out.iter()
            .any(|report| flag_value(report, "--subagent") == Some("p/a")),
        "{out:?}"
    );
    assert_eq!(last(&chips(&out)), Some("done"));
}

#[test]
fn a_moved_childs_event_elsewhere_keeps_it_filed_under_its_session() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::message(Some("p")),
            Step::child("c", "p", "Explore"),
            Step::moved("p", "/other"),
            Step::started("p/c").located("/other"),
            Step::moved("p", "/w"),
            Step::message(Some("p")),
            Step::started("p/c"),
            Step::succeeded("p"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "agent": "Explore"}}),
    );
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("p/c")
    );
}

#[test]
fn a_session_moved_here_brings_its_childrens_children_too() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/other")),
            Step::created_child("c", "p", "Explore", Some("/other")),
            Step::created_child("g", "p/c", "Explore", Some("/other")),
            Step::moved("p", "/w"),
            Step::message(Some("p")),
            Step::started("p/c"),
            Step::started("p/c/g"),
            Step::succeeded("p"),
        ],
        json!({
            "p/c": {"id": "p/c", "parentID": "p", "agent": "Explore"},
            "p/c/g": {"id": "p/c/g", "parentID": "p/c", "agent": "Explore"},
        }),
    );
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("p/c,p/c/g")
    );
}

#[test]
fn a_session_moved_here_brings_a_grandchild_whose_event_comes_before_its_parents() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/other")),
            Step::created_child("c", "p", "Explore", Some("/other")),
            Step::created_child("g", "p/c", "Explore", Some("/other")),
            Step::moved("p", "/w"),
            Step::message(Some("p")),
            Step::started("p/c/g"),
            Step::started("p/c"),
            Step::succeeded("p"),
        ],
        json!({
            "p/c": {"id": "p/c", "parentID": "p", "agent": "Explore", "directory": "/other"},
            "p/c/g": {"id": "p/c/g", "parentID": "p/c", "agent": "Explore", "directory": "/other"},
        }),
    );
    assert_eq!(out_set(out.last().expect("a done")), ["p/c", "p/c/g"]);
}

#[test]
fn a_grandchild_created_before_its_parents_late_answer_counts_under_the_top_level_session() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::tool("p/c"),
            Step::child("g", "p/c", "Explore"),
            Step::answer_late_lookups(),
            Step::succeeded("p"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "agent": "Explore", "late": "true"}}),
    );
    assert_eq!(out_set(out.last().expect("a done")), ["p/c", "p/c/g"]);
}

#[test]
fn a_child_a_hook_named_before_its_parent_moved_away_is_elsewheres_once_answered() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::message(Some("p")),
            Step::tool("p/c"),
            Step::moved("p", "/other"),
            Step::answer_late_lookups(),
            Step::started("p/c"),
            Step::succeeded("p/c"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    ));
    let mut sorted = out.clone();
    sorted.sort();
    assert_eq!(sorted, ["idle", "idle", "running", "running true"]);
    assert_eq!(last(&out), Some("idle"));
}

#[test]
fn a_child_on_the_roster_whose_place_was_forgotten_still_ends() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::created("p", Some("/w")),
        Step::message(Some("p")),
        Step::child("a", "p", "Explore"),
    ];
    steps.extend(Step::sessions_created("/w", PLACEMENT_LIMIT + 1));
    steps.extend([Step::succeeded("p/a"), Step::succeeded("p")]);
    let out = driver.reports_knowing(&steps, json!({"p": {"id": "p"}, "p/a": {"throws": "true"}}));
    let all = chips(&out);
    assert_eq!(all[all.len() - 2..], ["running ended Explore", "done"]);
    assert_eq!(flag_value(out.last().expect("a done"), "--out"), Some(""));
}

#[test]
fn a_child_an_envelope_filed_elsewhere_comes_back_with_its_moved_parent() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/other")),
            Step::started("p/c").located("/other"),
            Step::moved("p", "/w"),
            Step::message(Some("p")),
            Step::started("p/c").located("/w"),
            Step::succeeded("p"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "agent": "Explore"}}),
    );
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("p/c")
    );
}

#[test]
fn a_session_an_answer_files_elsewhere_takes_its_children_along() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::message(Some("q")),
            Step::tool("q/p"),
            Step::moved("q", "/other"),
            Step::child("c", "q/p", "Explore"),
            Step::started("q/p/c"),
            Step::answer_late_lookups(),
            Step::asked("q/p/c", "bash", "ls"),
            Step::succeeded("q/p/c"),
        ],
        json!({"q/p": {"id": "q/p", "parentID": "q", "late": "true"}}),
    ));
    assert!(!has_attention(&out), "{out:?}");
    assert_eq!(
        out.iter()
            .filter(|chip| *chip == "running started Explore")
            .count(),
        1,
        "{out:?}"
    );
}

#[test]
fn a_child_an_envelope_files_elsewhere_leaves_its_parents_roster() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("p/c").located("/w"),
            Step::message(Some("p")),
            Step::child("g", "p/c", "Explore"),
            Step::started("p/c/g"),
            Step::asked("p/c", "bash", "ls").located("/other"),
            Step::succeeded("p/c").located("/other"),
            Step::succeeded("p"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "unplaced": "true"}}),
    );
    assert!(
        !chips(&out).iter().any(|chip| chip == "idle"),
        "the parent's turn is still running"
    );
    assert_eq!(flag_value(out.last().expect("a done"), "--out"), Some(""));
}

#[test]
fn a_child_a_hook_names_again_after_its_parent_moved_away_stays_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::message(Some("p")),
            Step::tool("p/c"),
            Step::moved("p", "/other"),
            Step::tool("p/c"),
            Step::answer_late_lookups(),
            Step::asked("p/c", "bash", "ls"),
            Step::succeeded("p/c"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    ));
    assert!(has_attention(&out), "{out:?}");
}

#[test]
fn a_child_an_envelope_filed_elsewhere_is_asked_again_once_its_parent_moves_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    for later_envelope in [None, Some("/other")] {
        let later = match later_envelope {
            Some(directory) => Step::started("p/c").located(directory),
            None => Step::started("p/c"),
        };
        let out = driver.reports_knowing(
            &[
                Step::created("p", Some("/other")),
                Step::started("p/c").located("/other"),
                Step::moved("p", "/w"),
                Step::message(Some("p")),
                later,
                Step::succeeded("p"),
            ],
            json!({"p/c": {"id": "p/c", "parentID": "p", "agent": "Explore"}}),
        );
        assert_eq!(
            flag_value(out.last().expect("a done"), "--out"),
            Some("p/c"),
            "later envelope: {later_envelope:?}"
        );
    }
}

#[test]
fn another_directorys_session_moving_elsewhere_leaves_its_child_here_alone() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::started("p").located("/other"),
            Step::message(Some("c")),
            Step::moved("p", "/third"),
            Step::asked("c", "bash", "ls").located("/w"),
        ],
        json!({"c": {"id": "c", "parentID": "p"}}),
    ));
    assert!(has_attention(&out), "{out:?}");
}

#[test]
fn a_session_back_here_after_an_envelope_filed_it_elsewhere_brings_its_children_back() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports(&[
        Step::started("s").located("/w"),
        Step::child("c", "s", "Explore"),
        Step::asked("s", "bash", "ls").located("/other"),
        Step::message(Some("s")),
        Step::asked("s/c", "bash", "ls"),
    ]));
    assert!(has_attention(&out), "{out:?}");
}

#[test]
fn an_answer_naming_no_directory_leaves_a_later_envelope_to_say() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("s").located("/other"),
            Step::succeeded("s").located("/other"),
            Step::started("s").located("/w"),
            Step::succeeded("s").located("/w"),
        ],
        json!({"s": {"id": "s", "unplaced": "true"}}),
    );
    assert_eq!(chips(&out), ["running", "done"]);
}

#[test]
fn a_session_whose_record_was_forgotten_goes_idle_when_an_envelope_files_it_elsewhere() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::created("p", Some("/w")), Step::message(Some("p"))];
    steps.extend(Step::sessions_created("/w", PLACEMENT_LIMIT + 1));
    steps.push(Step::asked("p", "bash", "ls").located("/other"));
    assert_eq!(chips(&driver.reports(&steps)), ["running true", "idle"]);
}

#[test]
fn a_forgotten_session_an_envelope_files_elsewhere_takes_its_children_along() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::created("p", Some("/w")),
        Step::message(Some("p")),
        Step::child("c", "p", "Explore"),
    ];
    steps.extend(Step::sessions_created("/w", PLACEMENT_LIMIT - 1));
    steps.extend([
        Step::asked("p", "bash", "ls").located("/other"),
        Step::asked("p/c", "bash", "ls"),
        Step::started("p/c"),
    ]);
    let out = chips(&driver.reports(&steps));
    assert!(!has_attention(&out), "{out:?}");
}

#[test]
fn another_directorys_session_first_seen_after_its_child_is_here_leaves_the_child_running() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::message(Some("c")),
            Step::started("p").located("/other"),
            Step::asked("c", "bash", "ls").located("/w"),
        ],
        json!({"c": {"id": "c", "parentID": "p"}}),
    ));
    assert!(!out.iter().any(|chip| chip.ends_with("ended")), "{out:?}");
}

#[test]
fn a_session_a_hook_brings_back_asks_again_about_a_child_an_envelope_filed_elsewhere() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("s").located("/w"),
            Step::asked("s", "bash", "ls").located("/other"),
            Step::started("s/c").located("/other"),
            Step::message(Some("s")),
            Step::asked("s/c", "bash", "ls"),
            Step::succeeded("s"),
        ],
        json!({"s/c": {"id": "s/c", "parentID": "s"}}),
    );
    assert!(has_attention(&chips(&out)), "{out:?}");
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("s/c")
    );
}

#[test]
fn a_move_here_of_a_session_already_here_still_asks_again_about_an_envelope_filed_child() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::started("p/c").located("/other"),
            Step::message(Some("p")),
            Step::moved("p", "/w"),
            Step::started("p/c"),
            Step::succeeded("p"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p"}}),
    );
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("p/c")
    );
}

#[test]
fn a_parent_unseen_here_that_moves_away_takes_its_child_along() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports(&[
        Step::child("c", "p", "Explore"),
        Step::started("p/c"),
        Step::moved("p", "/other"),
        Step::asked("p/c", "bash", "ls"),
    ]));
    assert!(
        out.iter().any(|chip| chip == "running ended Explore"),
        "{out:?}"
    );
    assert!(!has_attention(&out), "{out:?}");
}

#[test]
fn a_child_the_roster_forgot_sends_no_idle_when_it_leaves_with_a_worker_under_it() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::started("p/c").located("/w"),
        Step::message(Some("p")),
        Step::succeeded("p/c"),
    ];
    steps.extend(Step::ended_children("p", ENDED_CHILD_LIMIT + 1));
    steps.extend([
        Step::message(Some("p")),
        Step::child("g", "p/c", "Explore"),
        Step::asked("p/c", "bash", "ls").located("/other"),
    ]);
    let out = chips(&driver.reports_knowing(
        &steps,
        json!({"p/c": {"id": "p/c", "parentID": "p", "unplaced": "true"}}),
    ));
    assert_eq!(
        last(&out),
        Some("running ended Explore"),
        "its worker leaves with it"
    );
    assert!(
        !out.iter().any(|chip| chip == "idle"),
        "the parent's turn is still running"
    );
}

#[test]
fn a_child_leaving_takes_the_grandchild_the_roster_passed_up_to_its_session() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::started("p/c").located("/w"),
        Step::message(Some("p")),
        Step::child("g", "p/c", "Explore"),
        Step::started("p/c/g"),
        Step::succeeded("p/c"),
    ];
    steps.extend(Step::ended_children("p", ENDED_CHILD_LIMIT + 1));
    steps.extend([
        Step::asked("p/c", "bash", "ls").located("/other"),
        Step::succeeded("p/c/g"),
        Step::succeeded("p"),
    ]);
    let out = driver.reports_knowing(
        &steps,
        json!({"p/c": {"id": "p/c", "parentID": "p", "unplaced": "true"}}),
    );
    assert_eq!(flag_value(out.last().expect("a done"), "--out"), Some(""));
}

#[test]
fn a_parent_unseen_here_that_moves_away_mid_turn_leaves_the_worktree_idle() {
    let Some(driver) = Driver::found() else {
        return;
    };
    for child_has_ended in [false, true] {
        let mut steps = vec![Step::child("c", "p", "Explore"), Step::started("p/c")];
        if child_has_ended {
            steps.push(Step::succeeded("p/c"));
        }
        steps.push(Step::moved("p", "/other"));
        let out = chips(&driver.reports(&steps));
        assert_eq!(
            last(&out),
            Some("idle"),
            "child has ended: {child_has_ended}"
        );
    }
}

#[test]
fn a_child_the_roster_forgot_sends_no_idle_long_after_its_parent_moved_away() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::message(Some("p")),
        Step::tool("p/c"),
        Step::answer_late_lookups(),
        Step::succeeded("p/c"),
    ];
    steps.extend(Step::ended_children("p", ENDED_CHILD_LIMIT + 1));
    steps.extend([
        Step::succeeded("p"),
        Step::moved("p", "/other"),
        Step::message(Some("q")),
    ]);
    steps.extend(Step::sessions_created("/other", PLACEMENT_LIMIT + 1));
    steps.push(Step::asked("p/c", "bash", "ls").located("/other"));
    let out = chips(&driver.reports_knowing(
        &steps,
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    ));
    assert_eq!(last(&out), Some("running true"));
}

#[test]
fn a_child_that_once_reported_as_its_own_sends_no_idle_long_after_its_parent_moved_away() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::message(Some("p")),
        Step::tool("p/c"),
        Step::answer_late_lookups(),
        Step::moved("p", "/other"),
        Step::message(Some("q")),
    ];
    steps.extend(Step::sessions_created("/other", PLACEMENT_LIMIT + 1));
    steps.push(Step::asked("p/c", "bash", "ls").located("/other"));
    let out = chips(&driver.reports_knowing(
        &steps,
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    ));
    assert_eq!(last(&out), Some("running true"));
}

#[test]
fn a_grandchild_answered_after_its_session_moved_away_is_elsewheres_too() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::message(Some("p")),
            Step::started("p/c"),
            Step::started("p/c/g"),
            Step::moved("p", "/other"),
            Step::answer_late_lookups(),
            Step::asked("p/c/g", "bash", "ls"),
            Step::succeeded("p/c/g"),
        ],
        json!({
            "p/c": {"id": "p/c", "parentID": "p", "late": "true"},
            "p/c/g": {"id": "p/c/g", "parentID": "p/c", "late": "true"},
        }),
    );
    assert_eq!(chips(&out), ["running true", "idle"]);
}

#[test]
fn a_hook_that_fired_before_its_parent_moved_away_keeps_no_child_here() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = driver.reports_knowing(
        &[
            Step::created("p", Some("/w")),
            Step::message(Some("p")),
            Step::started("p/c"),
            Step::tool("p/c"),
            Step::moved("p", "/other"),
            Step::answer_late_lookups(),
            Step::asked("p/c", "bash", "ls"),
            Step::succeeded("p/c"),
        ],
        json!({"p/c": {"id": "p/c", "parentID": "p", "late": "true"}}),
    );
    assert_eq!(chips(&out), ["running true", "idle"]);
}

#[test]
fn a_grandchild_under_an_unknown_parent_leaves_with_its_moved_session() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let out = chips(&driver.reports_knowing(
        &[
            Step::child("g", "t/k", "Explore"),
            Step::started("t/k/g"),
            Step::moved("t", "/other"),
            Step::asked("t/k/g", "bash", "ls"),
        ],
        json!({"t/k": {"id": "t/k", "parentID": "t"}, "t": {"id": "t"}}),
    ));
    assert_eq!(last(&out), Some("idle"));
    assert!(!has_attention(&out), "{out:?}");
}

#[test]
fn a_move_away_forgets_no_other_sessions_ended_child() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::message(Some("q"))];
    steps.extend(Step::ended_children("q", ENDED_CHILD_LIMIT));
    steps.extend([
        Step::message(Some("p")),
        Step::child("r", "p", "Explore"),
        Step::moved("p", "/other"),
        Step::succeeded("q/e0"),
    ]);
    let out = chips(&driver.reports(&steps));
    assert_eq!(last(&out), Some("idle"), "q/e0's stray end says nothing");
}

#[test]
fn a_grandchild_still_running_counts_under_the_session_once_its_ended_parent_is_forgotten() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![
        Step::message(Some("p")),
        Step::child("c", "p", "Explore"),
        Step::child("g", "p/c", "Explore"),
        Step::succeeded("p/c"),
    ];
    steps.extend(Step::ended_children("p", ENDED_CHILD_LIMIT + 1));
    steps.push(Step::succeeded("p"));
    let out = driver.reports(&steps);
    assert_eq!(
        flag_value(out.last().expect("a done"), "--out"),
        Some("p/c/g")
    );
}

#[test]
fn a_session_a_hook_named_keeps_its_place_while_other_directories_sessions_come_and_go() {
    let Some(driver) = Driver::found() else {
        return;
    };
    let mut steps = vec![Step::message(Some("named"))];
    steps.extend(Step::sessions_created("/other", PLACEMENT_LIMIT + 1));
    steps.push(Step::succeeded("named"));
    let out = driver.reports_knowing(
        &steps,
        json!({"named": {"id": "named", "directory": "/w/sub"}}),
    );
    assert_eq!(chips(&out), ["running true", "done"]);
}
