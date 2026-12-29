use std::fs;
use std::path::{Path, PathBuf};

use multishell_core::integrations::shells::any_shell_quoted;
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::fish;

use super::harness::{Integration, Terminal, in_pane};

struct FishRun {
    output: String,
    sent: Vec<String>,
}

fn sends_a_command_report(sent: &[String]) -> bool {
    sent.iter().any(|it| it.starts_with("command-"))
}

fn fish_run(fish: &str, input: &str) -> FishRun {
    fish_run_in_pane(fish, "fish-home", input)
}

/// Under its home, by a spaced path.
const HELPER: &str = "Application Support/multishell";

/// A fish in `pane` with a helper that writes down what it is sent.
fn fish_run_in_pane(fish: &str, pane: &str, input: &str) -> FishRun {
    let integration = Integration::with_helper_at_home(HELPER, |home| {
        let log = home.join("sent").display().to_string();
        format!("printf '%s\\n' \"$*\" >> {}", any_shell_quoted(&log))
    });
    let log = integration.home().join("sent");
    let environment = in_pane(integration.environment(Terminal::NotGhostty), pane);
    let output = integration.interactive_output(fish, environment, input);
    let sent = fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    FishRun { output, sent }
}

/// A stand-in fish that writes down the arguments it was started with.
fn recording_fish(directory: &Path) -> (PathBuf, PathBuf) {
    let arguments = directory.join("arguments");
    let replacement = write_script(
        &format!(
            "printf '%s\\n' \"$@\" > {}",
            any_shell_quoted(&arguments.display().to_string())
        ),
        &directory.join("fish"),
    )
    .unwrap();
    (replacement, arguments)
}

#[test]
fn fish_reports_nothing_for_a_line_holding_only_a_comment() {
    let Some(fish) = fish() else {
        return;
    };
    let sent = fish_run(
        fish,
        "false; emit fish_preexec '# a note'; emit fish_postexec '# a note'\nexit\n",
    )
    .sent;
    assert!(!sends_a_command_report(&sent), "{sent:?}");
}

#[test]
fn a_fish_that_execs_fish_starts_it_with_the_integration() {
    let Some(fish) = fish() else {
        return;
    };
    let scratch = scratch_dir("fish-exec");
    let (replacement, arguments) = recording_fish(scratch.path());
    fish_run(
        fish,
        &format!(
            "emit fish_preexec 'exec {} -i'\nexit\n",
            replacement.display()
        ),
    );
    let given = fs::read_to_string(arguments).unwrap_or_default();
    assert!(given.starts_with("-i\n-C\nsource "), "{given:?}");
}

#[test]
fn a_fish_with_jobs_running_execs_fish_with_the_integration_where_fish_lets_it_through() {
    let Some(fish) = fish() else {
        return;
    };
    let scratch = scratch_dir("fish-exec-jobs");
    let (replacement, arguments) = recording_fish(scratch.path());
    let input = format!(
        "sh -c 'while [ -d \"$1\" ]; do sleep 0.1; done' sh {} </dev/null >/dev/null 2>&1 &\n\
         emit fish_preexec 'exec {} -i'\n\
         kill (jobs -p)\n\
         exit\n",
        any_shell_quoted(&scratch.path().display().to_string()),
        replacement.display()
    );
    fish_run(fish, &input);
    let given = fs::read_to_string(arguments).unwrap_or_default();
    assert!(given.starts_with("-i\n-C\nsource "), "{given:?}");
}

#[test]
fn a_fish_that_execs_another_shell_left_at_a_prompt_sends_no_start() {
    let Some(fish) = fish() else {
        return;
    };
    for program in [
        "/bin/sh",
        "zsh",
        "/bin/bash --norc",
        "fish --no-config",
        "fish -C 'set x 1'",
        "fish --init-command 'set x 1'",
        "tcsh",
    ] {
        let sent = fish_run(
            fish,
            &format!(
                "emit fish_preexec \"exec {program}\"\nemit fish_postexec \"exec {program}\"\nexit\n"
            ),
        )
        .sent;
        assert!(!sends_a_command_report(&sent), "exec {program}: {sent:?}");
    }
}

#[test]
fn a_fish_that_execs_a_command_sends_its_start() {
    let Some(fish) = fish() else {
        return;
    };
    for program in ["/bin/sh -c true", "zsh script.zsh"] {
        let sent = fish_run(
            fish,
            &format!("emit fish_preexec \"exec {program}\"\nexit\n"),
        )
        .sent;
        assert!(
            sent.first()
                .is_some_and(|it| it.starts_with("command-started --pid ")),
            "exec {program}: {sent:?}"
        );
    }
}

#[test]
fn fish_names_an_agent_it_starts_past_a_prefix_and_a_path_and_names_no_plain_command() {
    let Some(fish) = fish() else {
        return;
    };
    for (line, program) in [
        ("FOO=1 command /usr/local/bin/claude --resume", "claude"),
        ("exec claude --resume", "claude"),
        ("env FOO=1 \\\nclaude --resume", "claude"),
        ("ls ~/claude", ""),
    ] {
        let sent = fish_run(fish, &format!("emit fish_preexec '{line}'\nexit\n")).sent;
        assert!(
            sent.first()
                .is_some_and(|it| it.ends_with(&format!(" --command {program}"))),
            "{line}: {sent:?}"
        );
    }
}

#[test]
fn fish_reports_how_each_command_ended_and_its_time_then_idle_as_it_exits() {
    let Some(fish) = fish() else {
        return;
    };
    let input = "emit fish_preexec true; set CMD_DURATION 1500; true; emit fish_postexec true\n\
        emit fish_preexec false; set CMD_DURATION 7; false; emit fish_postexec false\n\
        exit\n";
    let sent = fish_run(fish, input).sent;
    let ends: Vec<&String> = sent
        .iter()
        .filter(|it| !it.starts_with("command-started"))
        .collect();
    assert_eq!(
        ends,
        [
            "command-finished --exit 0 --duration 1.500",
            "command-finished --exit 1 --duration 0.007",
            "state idle --shell true"
        ],
        "{sent:?}"
    );
}

#[test]
fn fish_finds_the_helper_under_the_home_and_spaced_path_it_is_written_as() {
    let Some(fish) = fish() else {
        return;
    };
    let sent = fish_run(fish, "emit fish_preexec true\nexit\n").sent;
    assert!(
        sent.first()
            .is_some_and(|it| it.starts_with("command-started --pid ")),
        "{sent:?}"
    );
}

#[test]
fn fish_prints_no_error_for_a_helper_removed_after_it_started() {
    let Some(fish) = fish() else {
        return;
    };
    let input = format!(
        "rm \"$HOME/{HELPER}\"; echo \"removed=$status\"\n\
         emit fish_preexec true\n\
         emit fish_postexec true\n\
         exit\n"
    );
    let run = fish_run(fish, &input);
    assert!(run.output.contains("removed=0"), "{:?}", run.output);
    assert!(!run.output.contains("Unknown command"), "{:?}", run.output);
}

#[test]
fn fish_outside_a_tab_reports_nothing() {
    let Some(fish) = fish() else {
        return;
    };
    let input = "emit fish_preexec true\n\
        emit fish_postexec true\n\
        functions -q _multishell_preexec; echo \"hook-defined=$status\"\n\
        exit\n";
    let run = fish_run_in_pane(fish, "", input);
    assert!(run.output.contains("hook-defined=1"), "{:?}", run.output);
    assert!(run.sent.is_empty(), "{:?}", run.sent);
}
