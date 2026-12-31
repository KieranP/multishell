use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::Command;

use multishell_test_support::detached::{Stderr, detached_output};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::{
    ScratchShell, bare_shell_environment, installed, long_history,
};

use super::*;

const HANDED_OVER: &str = "--handed-over--";

struct Run {
    output: String,
    reports: Vec<String>,
}

impl Run {
    fn finished(&self) -> &str {
        self.reports.last().map_or("", String::as_str)
    }
}

struct Action<'a> {
    script: &'a str,
    directory: Option<&'a Path>,
    environment: &'a [(&'a str, &'a str)],
    has_port: bool,
    zshenv: Option<&'a str>,
}

impl<'a> Action<'a> {
    fn new(script: &'a str) -> Action<'a> {
        Action {
            script,
            directory: None,
            environment: &[],
            has_port: true,
            zshenv: None,
        }
    }

    fn run(&self) -> Run {
        let scratch = scratch_dir("action tab");
        let home = scratch.path();
        if let Some(zshenv) = self.zshenv {
            std::fs::write(home.join(".zshenv"), zshenv).unwrap();
        }
        let log = home.join("reports.log");
        let record = format!("printf '%s\\n' \"$*\" >> '{}'", log.display());
        let helper = write_script(&record, &home.join("helper")).unwrap();
        let told = format!(
            "printf '%s HISTFILE=%s SCRIPT=%s PORT=%s BRANCH=%s PATH=%s\\n' '{HANDED_OVER}' \
             \"${{HISTFILE-unset}}\" \"${{MULTISHELL_ACTION_SCRIPT-unset}}\" \
             \"${{MULTISHELL_PORT-unset}}\" \"${{MULTISHELL_BRANCH-unset}}\" \
             \"${{MULTISHELL_WORKTREE_PATH-unset}}\""
        );
        let tab_shell = tab_shell_running(&told, home);
        let helper = helper.display().to_string();
        let action = ActionTab {
            script: self.script,
            directory: self.directory.unwrap_or(home),
            helper: Some(&helper),
            has_port: self.has_port,
        };
        let start = action_then_shell(&action, Path::new("/bin/zsh"), &tab_shell);
        let output = Command::new(&start.program)
            .args(&start.arguments)
            .env_clear()
            .envs(bare_shell_environment(home))
            .envs(self.environment.iter().copied())
            .envs(start.environment.iter().map(|(name, value)| (name, value)))
            .current_dir("/")
            .process_group(0)
            .output()
            .unwrap();
        Run {
            output: String::from_utf8_lossy(&output.stdout).into_owned(),
            reports: std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect(),
        }
    }
}

fn tab_shell_running(script: &str, home: &Path) -> ShellStart {
    ShellStart {
        program: write_script(script, &home.join("tab-shell")).unwrap(),
        argument_zero: "tab-shell".into(),
        arguments: Vec::new(),
        environment: Vec::new(),
    }
}

#[test]
fn the_script_runs_in_the_worktree_and_its_end_is_told_before_the_tabs_shell_takes_over() {
    let worktree = scratch_dir("action worktree");
    let mut action = Action::new("printf 'in %s\\n' \"$(pwd -P)\"");
    action.directory = Some(worktree.path());

    let run = action.run();

    let script = run
        .output
        .find(&format!("in {}\n", worktree.path().display()));
    let started = run.output.find("\u{1B}]133;C\u{07}");
    let ended = run.output.find("\u{1B}]133;D;0\u{07}");
    let handed_over = run.output.find(HANDED_OVER);
    assert!(started.is_some() && started < script, "{}", run.output);
    assert!(script < ended && ended < handed_over, "{}", run.output);
    assert!(run.reports[0].starts_with("command-started --pid "));
    assert!(
        run.finished()
            .starts_with("command-finished --exit 0 --duration ")
    );
}

#[test]
fn the_end_is_told_with_the_seconds_the_script_ran() {
    let run = Action::new("sleep 1").run();

    let seconds: u32 = run.finished().rsplit(' ').next().unwrap().parse().unwrap();
    assert!((1..=3).contains(&seconds), "{seconds}");
}

#[test]
fn the_first_failing_line_ends_the_script_and_the_tab_still_gets_its_shell() {
    let run = Action::new("echo first\nfalse\necho never").run();

    assert!(run.output.contains("first\n"));
    assert!(!run.output.contains("never"));
    assert!(run.output.contains("\u{1B}]133;D;1\u{07}"));
    assert!(run.finished().starts_with("command-finished --exit 1 "));
    assert!(run.output.contains(HANDED_OVER));
}

#[test]
fn a_value_is_never_read_as_script_text() {
    let scratch = scratch_dir("action values");
    let planted: PathBuf = scratch.path().join("planted");
    let branch = format!("x$(touch '{}')", planted.display());
    let mut action = Action::new("printf '[%s]\\n' \"$MULTISHELL_BRANCH\"");
    let environment = [("MULTISHELL_BRANCH", branch.as_str())];
    action.environment = &environment;

    let run = action.run();

    assert!(run.output.contains(&format!("[{branch}]\n")));
    assert!(!planted.exists());
}

#[test]
fn the_shell_after_the_script_keeps_the_port_and_path_but_not_the_script_or_its_other_values() {
    let mut action = Action::new("echo \"$MULTISHELL_BRANCH\"");
    action.environment = &[
        ("MULTISHELL_BRANCH", "feature-x"),
        ("MULTISHELL_PORT", "3010"),
        ("MULTISHELL_WORKTREE_PATH", "/w/repo"),
    ];

    let run = action.run();

    assert!(run.output.contains("feature-x\n"));
    assert!(
        run.output
            .contains("HISTFILE=unset SCRIPT=unset PORT=3010 BRANCH=unset PATH=/w/repo"),
        "{}",
        run.output
    );
}

#[test]
fn an_action_leaves_a_history_file_the_environment_names_alone() {
    for path in installed(&["/bin/bash", "/bin/sh", "/bin/ksh"]) {
        let shell = ScratchShell::new(path);
        let home = shell.home();
        let history = home.join("zsh_history");
        std::fs::write(&history, long_history()).unwrap();
        for startup_file in [".bash_profile", ".profile"] {
            shell.write_startup_file(startup_file, "HISTFILESIZE=10\n");
        }
        let action = ActionTab {
            script: "true",
            directory: home,
            helper: None,
            has_port: true,
        };
        let tab_shell = tab_shell_running(&format!("echo '{HANDED_OVER}'"), home);
        let start = action_then_shell(&action, &shell.path, &tab_shell);
        let mut environment = shell.environment();
        environment.extend([
            ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
            ("HISTFILE".to_owned(), history.display().to_string()),
        ]);
        let added = start.environment.into_iter();
        environment.extend(added.map(|(name, value)| (name, value.into_string().unwrap())));
        let arguments: Vec<&str> = start.arguments.iter().map(String::as_str).collect();
        let program = start.program.to_str().unwrap();

        let output = detached_output(program, &arguments, &environment, "", Stderr::WithOutput);

        assert!(output.unwrap().contains(HANDED_OVER), "{path}");
        let kept = std::fs::read_to_string(&history).unwrap();
        assert_eq!(kept, long_history(), "{path}");
    }
}

#[test]
fn a_worktree_with_no_port_block_leaves_the_port_unset_whatever_the_startup_files_said() {
    let mut action = Action::new("printf 'port=%s\\n' \"${MULTISHELL_PORT-unset}\"");
    action.has_port = false;
    action.zshenv = Some("export MULTISHELL_PORT=3010\n");

    assert!(action.run().output.contains("port=unset\n"));
}

#[test]
fn an_interrupt_ends_the_script_but_not_the_wrapper_so_its_end_is_still_told() {
    let run = Action::new("kill -INT 0\nsleep 30\necho never").run();

    assert!(!run.output.contains("never"));
    assert!(run.finished().starts_with("command-finished --exit 130 "));
    assert!(run.output.contains(HANDED_OVER));
}

#[test]
fn a_worktree_folder_that_has_gone_is_a_failure_and_the_tab_still_gets_its_shell() {
    let mut action = Action::new("echo never");
    action.directory = Some(Path::new("/no/such/worktree"));

    let run = action.run();

    assert!(!run.output.contains("never"));
    assert!(run.finished().starts_with("command-finished --exit 1 "));
    assert!(run.output.contains(HANDED_OVER));
}
