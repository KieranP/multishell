//! The built `multishell`'s command line: help, usage errors and the version.

mod support;

use multishell_daemon::control::{ControlReply, ControlRequest, SessionStateReport};
use support::{Listener, run};
use uuid::Uuid;

#[test]
fn usage_errors_exit_two() {
    for line in [
        &[][..],
        &["state", "sleeping"],
        &["state", "done", "--bogus"],
        &["frobnicate"],
    ] {
        assert_eq!(run(line, &[]).status, 2, "{line:?}");
    }
}

#[test]
fn help_and_its_flags_print_the_overview_to_standard_output_and_exit_zero() {
    for line in [["help"], ["--help"], ["-h"]] {
        let output = run(&line, &[]);
        assert!(output.succeeded(), "{line:?}");
        assert!(
            output
                .standard_output
                .starts_with("multishell: drive the Multishell app"),
            "{line:?}"
        );
        assert!(output.standard_error.is_empty(), "{line:?}");
    }
}

#[test]
fn a_commands_help_names_its_arguments_however_it_is_asked_for() {
    for line in [
        &["help", "tabs"][..],
        &["tabs", "--help"],
        &["tabs", "open", "-h"],
    ] {
        let output = run(line, &[]);
        assert!(output.succeeded(), "{line:?}");
        assert!(
            output
                .standard_output
                .contains("  multishell tabs open WORKTREE_ID"),
            "{line:?}"
        );
    }
}

#[test]
fn help_on_a_word_that_is_no_command_is_a_usage_error() {
    assert_eq!(run(&["help", "frobnicate"], &[]).status, 2);
}

#[test]
fn a_help_flag_later_in_a_line_that_fails_to_parse_prints_that_commands_help() {
    let app = Listener::new(Some(ControlReply::done()));
    let id = Uuid::new_v4().to_string();
    let socket = app.path_text();

    let output = run(
        &["tabs", "select", &id, "--help"],
        &[("MULTISHELL_CONTROL_SOCKET", &socket)],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert!(output.standard_output.starts_with("multishell tabs: "));
    assert!(app.lines_up_to_a_barrier().is_empty());
}

#[test]
fn an_options_value_that_spells_a_help_flag_is_sent_not_taken_for_help() {
    let app = Listener::new(Some(ControlReply::output("{}".to_owned())));
    let socket = app.path_text();

    let output = run(
        &["tabs", "open", "w-0123abcd", "--prompt", "-h"],
        &[("MULTISHELL_CONTROL_SOCKET", &socket)],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    let requests = app.requests();
    let [ControlRequest::NewTab { order }] = requests.as_slice() else {
        panic!("{:?}", app.lines());
    };
    assert_eq!(order.task.as_deref(), Some("-h"));
}

#[test]
fn a_hook_lines_value_that_spells_a_help_flag_is_reported_not_taken_for_help() {
    let listener = Listener::new(None);
    let socket = listener.path_text();

    let output = run(
        &["command-started", "--command", "-h"],
        &[("MULTISHELL_SOCKET", &socket)],
    );

    assert!(output.succeeded() && output.standard_output.is_empty());
    let lines = listener.lines_up_to_a_barrier();
    assert_eq!(lines.len(), 1);
    let report = SessionStateReport::parse(&lines[0]).unwrap();
    assert_eq!(report.command.as_deref(), Some("-h"));
}

#[test]
fn the_window_command_has_help_of_its_own() {
    let output = run(&["window", "--help"], &[]);
    assert!(output.succeeded());
    assert!(output.standard_output.contains("  multishell window size"));
}

#[test]
fn help_on_help_or_the_version_is_answered_too() {
    for line in [
        &["help", "--help"][..],
        &["help", "tabs", "--help"],
        &["version", "-h"],
    ] {
        let output = run(line, &[]);
        assert!(output.succeeded(), "{line:?}: {}", output.standard_error);
        assert!(output.standard_output.starts_with("multishell"), "{line:?}");
    }
}

#[test]
fn the_version_takes_no_arguments() {
    assert_eq!(run(&["--version", "extra"], &[]).status, 2);
}

#[test]
fn the_versions_usage_error_points_at_help_version_as_swifts_did() {
    let output = run(&["--version", "extra"], &[]);
    assert!(
        output
            .standard_error
            .ends_with("Run `multishell help version` for the details.\n"),
        "{}",
        output.standard_error
    );
}

#[test]
fn the_version_names_the_report_and_control_protocols_the_app_speaks() {
    let output = run(&["--version"], &[]);
    assert!(output.succeeded());
    assert_eq!(
        output.standard_output,
        "{\n  \"controlProtocolVersion\" : 1,\n  \"protocolVersion\" : 1\n}\n"
    );
}

#[test]
fn a_misspelt_option_with_a_value_is_a_usage_error_for_every_reporting_command() {
    let pane = Uuid::new_v4().to_string();
    for line in [
        &["state", "running", "--sesion", &pane][..],
        &["command-started", "--pdi", "4242"],
        &["command-finished", "--exit", "0", "--duraton", "3"],
        &["relay", "--ppid", "1"],
    ] {
        let output = run(line, &[]);
        assert_eq!(output.status, 2, "{line:?}");
        assert!(
            output.standard_error.contains("unexpected argument --"),
            "{line:?}"
        );
    }
}

#[test]
fn help_piped_elsewhere_is_plain_and_a_commands_opens_with_its_forms() {
    let overview = run(&["help"], &[]);
    let tabs = run(&["help", "tabs"], &[]);

    assert!(overview.succeeded());
    assert!(!overview.standard_output.contains('\u{1B}'));
    assert!(overview.standard_output.contains("Tabs and panes\n  tabs "));
    assert!(
        tabs.standard_output.starts_with("multishell tabs: "),
        "{}",
        tabs.standard_output
    );
    let usage = tabs
        .standard_output
        .find("Usage\n  multishell tabs open")
        .unwrap();
    let details = tabs.standard_output.find("\nDetails\n").unwrap();
    assert!(usage < details);
}

#[test]
fn a_mistyped_command_gets_its_forms_and_not_its_details() {
    let output = run(&["tabs", "bogus"], &[]);

    assert_eq!(output.status, 2);
    assert!(output.standard_error.contains("  multishell tabs open"));
    assert!(output.standard_error.contains("multishell help tabs"));
    assert!(!output.standard_error.contains("Open a tab"));
}

#[test]
fn an_unknown_command_points_to_the_overview_rather_than_printing_it() {
    let output = run(&["bogus"], &[]);

    assert_eq!(output.status, 2);
    assert!(output.standard_error.contains("multishell help"));
    assert!(!output.standard_error.contains("Tabs and panes"));
}

#[test]
fn a_command_of_the_swift_helper_not_yet_in_this_build_says_so_and_asks_nothing() {
    let app = Listener::new(Some(ControlReply::done()));
    let socket = app.path_text();

    let output = run(
        &["worktrees", "list"],
        &[("MULTISHELL_CONTROL_SOCKET", &socket)],
    );

    assert_eq!(output.status, 2);
    assert!(
        output
            .standard_error
            .contains("worktrees is not in this build of Multishell yet"),
        "{}",
        output.standard_error
    );
    assert!(app.lines_up_to_a_barrier().is_empty());
}

#[test]
fn a_command_the_swift_helper_had_says_it_is_not_in_this_build_yet() {
    let lines: [&[&str]; 9] = [
        &["agent-hook", "--agent", "claude"],
        &["install-agent-hooks", "claude"],
        &["remove-agent-hooks", "claude"],
        &["tabs", "list"],
        &["config", "global", "list"],
        &["config", "project", "p-0000", "list"],
        &["window", "full-screen", "on"],
        &["debug", "log"],
        &["help", "environment"],
    ];
    for line in lines {
        let output = run(line, &[]);

        assert_eq!(output.status, 2, "{line:?}");
        assert!(
            output
                .standard_error
                .contains("is not in this build of Multishell yet"),
            "{line:?}: {}",
            output.standard_error
        );
    }
}
