//! The built `multishell`'s command line: help, usage errors and the version.

use multishell_daemon::control::{ControlReply, ControlRequest, SessionStateReport};
use uuid::Uuid;

use super::CONTROL_SOCKET;
use super::support::{Listener, run};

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
        &[(CONTROL_SOCKET, &socket)],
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
        &[(CONTROL_SOCKET, &socket)],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    let requests = app.requests();
    let [ControlRequest::NewTab { order }] = requests.as_slice() else {
        panic!("{:?}", app.lines());
    };
    assert_eq!(order.program.task.as_deref(), Some("-h"));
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
fn help_on_help_the_version_or_the_environment_is_answered_too() {
    for line in [
        &["help", "--help"][..],
        &["help", "tabs", "--help"],
        &["version", "-h"],
        &["help", "environment"],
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
fn the_versions_usage_error_points_at_help_version() {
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
fn ui_dismiss_with_an_option_is_a_usage_error_and_dismisses_nothing() {
    let app = Listener::new(Some(ControlReply::output("{}".to_owned())));
    let socket = app.path_text();

    let output = run(&["ui", "dismiss", "--foo"], &[(CONTROL_SOCKET, &socket)]);

    assert_eq!(output.status, 2);
    assert!(
        output.standard_error.contains("unexpected argument --foo"),
        "{}",
        output.standard_error
    );
    assert!(app.lines_up_to_a_barrier().is_empty());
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
        .find("Usage\n  multishell tabs list")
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
fn an_option_joined_to_its_value_asks_for_what_the_two_apart_do() {
    let id = Uuid::new_v4().to_string();
    let lines: [(&[&str], &[&str]); 3] = [
        (
            &["tabs", "open", "w-0123abcd", "--prompt", "a=b"],
            &["tabs", "open", "w-0123abcd", "--prompt=a=b"],
        ),
        (
            &["tabs", "open", "w-0123abcd", "--prompt", "-h"],
            &["tabs", "open", "w-0123abcd", "--prompt=-h"],
        ),
        (
            &["tabs", "resize", &id, "1", "2", "--at", "1,0"],
            &["tabs", "resize", &id, "1", "2", "--at=1,0"],
        ),
    ];
    for (apart, joined) in lines {
        let app = Listener::new(Some(ControlReply::done()));
        let socket = app.path_text();
        for line in [apart, joined] {
            let output = run(line, &[(CONTROL_SOCKET, &socket)]);
            assert!(output.succeeded(), "{line:?}: {}", output.standard_error);
        }
        let requests = app.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0], requests[1]);
    }
}

#[test]
fn a_subcommand_given_options_before_its_words_is_told_what_it_takes_and_its_own_forms() {
    let id = Uuid::new_v4().to_string();

    let output = run(&["panes", "read", "--lines", "40", &id], &[]);

    assert_eq!(output.status, 2);
    assert_eq!(
        output.standard_error,
        "multishell: panes read takes PANE_ID, then its options\n\n\
         Usage\n  multishell panes read PANE_ID [--lines N] [--scrollback] [--plain]\n\n\
         Run `multishell help panes` for the details.\n"
    );
}

#[test]
fn a_subcommand_that_takes_no_words_says_so_where_it_is_given_one() {
    for command in ["board", "sidebar"] {
        let said = run(&[command, "list", "bogus"], &[]).standard_error;
        let takes = format!("multishell: {command} list takes no words\n");
        assert!(said.starts_with(&takes), "{said}");
    }
}

#[test]
fn no_subcommand_or_an_unknown_one_is_told_every_one_the_commands_help_has() {
    let lists = [
        ("actions", "list or run"),
        ("board", "list"),
        (
            "debug",
            "tools, info, samples, memory, git, mark, log, notifications, report, screenshot, \
             scroll or services",
        ),
        ("files", "list, filter, expand, collapse or search"),
        ("panes", "split, select, "),
        (
            "projects",
            "list, add, remove, expand, collapse, expand-hidden, collapse-hidden, ",
        ),
        ("review", "list, add, send or clear"),
        ("sidebar", "list"),
        ("tabs", "list, "),
        ("ui", "show, hide, filter, dismiss, menu or switcher"),
        ("window", "size, full-screen, sidebar-width or panel-width"),
        ("worktrees", "list, add, "),
    ];
    for (command, subcommands) in lists {
        for line in [&[command][..], &[command, "bogus"]] {
            let said = run(line, &[]).standard_error;
            let needs = format!("multishell: {command} needs: {subcommands}");
            assert!(said.starts_with(&needs), "{said}");
        }
    }
}

#[test]
fn the_overview_help_for_no_command_and_for_an_unknown_one_print_only_their_own_words() {
    let overview = run(&[], &[]);
    let unknown = run(&["help", "bogus"], &[]);
    let flagged = run(&["bogus", "-h"], &[]);

    assert_eq!(overview.status, 2);
    assert_eq!(overview.standard_output, "");
    assert!(
        overview
            .standard_error
            .starts_with("multishell: drive the Multishell app")
    );
    for output in [unknown, flagged] {
        assert_eq!(output.status, 2);
        assert_eq!(
            output.standard_error,
            "multishell: no command bogus; `multishell help` lists them\n"
        );
    }
}
