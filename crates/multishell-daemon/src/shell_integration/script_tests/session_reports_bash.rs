use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

use multishell_core::integrations::shells::any_shell_quoted;
use multishell_test_support::detached::Stderr;
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::fish;
use multishell_test_support::wait::poll_until;
use tempfile::TempDir;

use super::harness::{Integration, Terminal, bashes, in_pane};

const PANE: &str = "session-reports";
const LOG_WAIT: Duration = Duration::from_secs(10);
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// A helper whose relay writes down each line bash sends it, and any other run its arguments.
/// It can finish just after bash exits, so a test waits on the log rather than reads it.
struct RelayLog {
    directory: TempDir,
}

impl RelayLog {
    fn new() -> RelayLog {
        RelayLog::relaying_as(
            "while IFS= read -r line; do printf '%s\\n' \"$line\" >> \"$log\"; done\nexit 0",
        )
    }

    /// `relay_body` run for `relay`, with `$directory` and `$log` its own.
    fn relaying_as(relay_body: &str) -> RelayLog {
        let directory = scratch_dir("relay-log");
        write_script(
            &format!(
                "directory={}\nlog=$directory/log\n\
                 if [ \"$1\" = relay ]; then\n{relay_body}\nfi\n\
                 printf '%s\\n' \"$*\" >> \"$log\"",
                any_shell_quoted(&directory.path().display().to_string())
            ),
            &directory.path().join("multishell"),
        )
        .unwrap();
        RelayLog { directory }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn quoted_file(&self, name: &str) -> String {
        any_shell_quoted(&self.file(name).display().to_string())
    }

    fn helper(&self) -> PathBuf {
        self.file("multishell")
    }

    fn lines(&self) -> Vec<String> {
        fs::read_to_string(self.file("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The lines once `condition` holds of them, or as they stand when it never does.
    fn lines_once(&self, condition: impl Fn(&[String]) -> bool) -> Vec<String> {
        poll_until(LOG_WAIT, || condition(&self.lines()));
        self.lines()
    }
}

fn starts(lines: &[String]) -> Vec<&String> {
    lines
        .iter()
        .filter(|it| it.starts_with("command-started"))
        .collect()
}

fn finished_statuses(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .filter_map(|it| it.strip_prefix("command-finished "))
        .map(|it| it.split(' ').next().unwrap_or_default())
        .collect()
}

fn has_failure(lines: &[String]) -> bool {
    lines.iter().any(|it| it.starts_with("command-finished 1"))
}

/// A tab's bash outside Ghostty, `.bashrc` read on the way.
fn tab_bash_output(bash: &str, integration: &Integration, users_rc: &str, input: &str) -> String {
    integration.write_home_file(".bashrc", users_rc);
    let environment = in_pane(integration.environment(Terminal::NotGhostty), PANE);
    integration.interactive_output(bash, environment, input)
}

fn relayed_bash_output(bash: &str, log: &RelayLog, users_rc: &str, input: &str) -> String {
    let integration = Integration::with_helper(&log.helper().display().to_string());
    tab_bash_output(bash, &integration, users_rc, input)
}

#[test]
fn a_users_errexit_does_not_end_bash_after_a_failure() {
    for bash in bashes() {
        let output = relayed_bash_output(
            bash,
            &RelayLog::new(),
            "set -e\nPS1='[$?]> '\nPROMPT_COMMAND='seen=$?'\n",
            "false && true\necho \"survived $seen\"\nexit\n",
        );
        assert!(output.contains("survived 1"), "{bash}: {output:?}");
    }
}

#[test]
fn a_users_errexit_does_not_end_bash_once_prompt_command_is_unset() {
    for bash in bashes() {
        let output = relayed_bash_output(
            bash,
            &RelayLog::new(),
            "set -e\nPS1='> '\n",
            "unset PROMPT_COMMAND\necho two\nexit\n",
        );
        assert!(output.contains("two"), "{bash}: {output:?}");
    }
}

#[test]
fn a_bashrc_sourced_again_leaves_failures_reported_as_failures() {
    for bash in bashes() {
        let log = RelayLog::new();
        relayed_bash_output(
            bash,
            &log,
            "PS1='> '\nmine() { :; }\nexport PROMPT_COMMAND=\"mine; ${PROMPT_COMMAND-}\"\n",
            "false\nsource ~/.bashrc\nfalse\nfalse\nexit\n",
        );
        let lines = log.lines_once(|lines| finished_statuses(lines).len() >= 4);
        assert_eq!(finished_statuses(&lines), ["1", "0", "1", "1"], "{bash}");
    }
}

#[test]
fn a_bashrc_sourced_again_that_sets_the_prompt_command_gets_the_hooks_back() {
    for bash in bashes() {
        let log = RelayLog::new();
        relayed_bash_output(
            bash,
            &log,
            "PS1='> '\nmine() { :; }\nPROMPT_COMMAND=mine\n",
            "source ~/.bashrc\ntrue\nfalse\nexit\n",
        );
        let lines = log.lines_once(|lines| finished_statuses(lines).len() >= 2);
        let statuses = finished_statuses(&lines);
        assert_eq!(statuses.last(), Some(&"1"), "{bash}: {statuses:?}");
    }
}

#[test]
fn a_bash_under_functrace_reports_no_command_for_an_empty_enter() {
    for bash in bashes() {
        let log = RelayLog::new();
        relayed_bash_output(bash, &log, "set -T\nPS1='> '\n", "\n\nfalse\nexit\n");
        let lines = log.lines_once(has_failure);
        assert_eq!(finished_statuses(&lines), ["1"], "{bash}: {lines:?}");
    }
}

#[test]
fn a_bash_under_nounset_still_arms_and_reports_each_command_it_starts() {
    for bash in bashes() {
        let log = RelayLog::new();
        let output = relayed_bash_output(
            bash,
            &log,
            "PS1='> '\nset -u\ngemini() { :; }\n",
            "gemini\nexit\n",
        );
        assert!(!output.contains("unbound variable"), "{bash}: {output:?}");
        let lines = log.lines_once(|lines| starts(lines).len() >= 2);
        assert_eq!(starts(&lines).len(), 2, "{bash}: {lines:?}");
    }
}

#[test]
fn a_prepending_bashrc_sourced_again_under_nounset_keeps_the_reports() {
    for bash in bashes() {
        let log = RelayLog::new();
        let output = relayed_bash_output(
            bash,
            &log,
            "PS1='> '\nset -u\nmine() { :; }\nPROMPT_COMMAND=\"mine; ${PROMPT_COMMAND-}\"\n",
            "source ~/.bashrc\nfalse\nfalse\nexit\n",
        );
        assert!(!output.contains("unbound variable"), "{bash}: {output:?}");
        let lines = log.lines_once(has_failure);
        assert!(has_failure(&lines), "{bash}: {lines:?}");
    }
}

#[test]
fn an_array_bashrc_sourced_again_keeps_every_hook_running() {
    let users_rc = r#"PS1='> '
mine() { :; }
if [ -z "${loaded-}" ]; then loaded=1; PROMPT_COMMAND=(mine mine)
else PROMPT_COMMAND="mine; ${PROMPT_COMMAND}"; fi
"#;
    for bash in bashes() {
        let log = RelayLog::new();
        relayed_bash_output(
            bash,
            &log,
            users_rc,
            "false\nsource ~/.bashrc\nfalse\nfalse\nexit\n",
        );
        let lines = log.lines_once(|lines| finished_statuses(lines).len() >= 4);
        assert_eq!(finished_statuses(&lines), ["1", "0", "1", "1"], "{bash}");
    }
}

#[test]
fn bash_preexecs_first_entry_keeps_its_place() {
    let users_rc = r#"PS1='> '
__bp_precmd_invoke_cmd() { :; }
__bp_install() {
  PROMPT_COMMAND="__bp_precmd_invoke_cmd"$'\n'"${PROMPT_COMMAND//__bp_install/:}"
}
PROMPT_COMMAND=__bp_install
"#;
    let input = "true\ntrue\necho \"first=[${PROMPT_COMMAND%%$'\\n'*}]\"\nexit\n";
    for bash in bashes() {
        let output = relayed_bash_output(bash, &RelayLog::new(), users_rc, input);
        assert!(
            output.contains("first=[__bp_precmd_invoke_cmd]"),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn a_bash_that_execs_its_shell_variable_keeps_the_reports() {
    let input = "exec \"$SHELL\"\n\
        declare -F _multishell_precmd >/dev/null && echo HOOKED-$((1+1))\nexit\n";
    for bash in bashes() {
        let integration = Integration::new();
        integration.write_home_file(".bashrc", "PS1='> '\n");
        let mut environment = in_pane(integration.environment(Terminal::NotGhostty), PANE);
        environment.insert("SHELL".to_owned(), bash.to_owned());
        let output = integration.interactive_output(bash, environment, input);
        assert!(output.contains("HOOKED-2"), "{bash}: {output:?}");
    }
}

#[test]
fn an_exec_of_a_bash_that_is_not_there_leaves_the_shell_running() {
    for bash in bashes() {
        let output = tab_bash_output(
            bash,
            &Integration::new(),
            "PS1='> '\n",
            "exec /nowhere/bash\necho SURVIVED-$((1+1))\nexit\n",
        );
        assert!(output.contains("SURVIVED-2"), "{bash}: {output:?}");
    }
}

/// Where a program writes down the relay's pipe it inherits: dash, Debian's
/// `sh`, takes no descriptor above 9, so it is named by path.
const SENTINEL_WRITE: &str = "echo exec-sentinel >> /dev/fd/62";

/// What bash sends for `exec <program>`, up to a line the program writes down
/// the relay's pipe, so nothing bash sent can still be on its way.
fn bash_exec_log(bash: &str, program: &str) -> Vec<String> {
    let log = RelayLog::new();
    relayed_bash_output(
        bash,
        &log,
        "PS1='> '\n",
        &format!("exec {program}\n{SENTINEL_WRITE}\nexit\n"),
    );
    log.lines_once(|lines| lines.iter().any(|it| it == "exec-sentinel"))
}

#[test]
fn a_bash_that_execs_another_shell_left_at_a_prompt_sends_no_start() {
    let mut programs: Vec<String> = [
        "/bin/zsh -f",
        "/bin/zsh",
        "/bin/sh",
        "/bin/bash --norc",
        "/bin/bash -O extglob",
        "-a name /bin/zsh -f",
        "/bin/zsh --emulate sh",
    ]
    .map(str::to_owned)
    .into();
    programs.extend(fish().map(|fish| format!("{fish} -C 'set x 1'")));
    for bash in bashes() {
        for program in &programs {
            let lines = bash_exec_log(bash, program);
            assert!(
                lines.iter().any(|it| it == "exec-sentinel"),
                "{bash} exec {program}: {lines:?}"
            );
            assert!(
                starts(&lines).is_empty(),
                "{bash} exec {program}: {lines:?}"
            );
        }
    }
}

#[test]
fn a_bash_that_execs_a_shell_given_a_command_sends_its_start() {
    for bash in bashes() {
        for program in [
            format!("/bin/sh -c '{SENTINEL_WRITE}'"),
            format!("/bin/zsh -fc '{SENTINEL_WRITE}'"),
        ] {
            let lines = bash_exec_log(bash, &program);
            assert!(
                lines.iter().any(|it| it == "exec-sentinel"),
                "{bash} exec {program}: {lines:?}"
            );
            assert!(
                !starts(&lines).is_empty(),
                "{bash} exec {program}: {lines:?}"
            );
        }
    }
}

fn started_programs(lines: &[String]) -> Vec<&str> {
    starts(lines)
        .into_iter()
        .filter_map(|it| it.splitn(3, ' ').nth(2))
        .collect()
}

#[test]
fn bash_names_an_agent_it_starts_past_a_prefix_and_names_no_plain_command() {
    for bash in bashes() {
        let log = RelayLog::new();
        relayed_bash_output(
            bash,
            &log,
            "PS1='> '\nclaude() { :; }\n",
            "true ~/claude\nFOO='a b' BAR=1 claude --resume\nenv MY_CODEX=1 true\nexit\n",
        );
        let lines = log.lines_once(|lines| starts(lines).len() >= 4);
        assert_eq!(
            started_programs(&lines),
            ["", "claude", "", ""],
            "{bash}: {lines:?}"
        );
    }
}

#[test]
fn a_bash_that_execs_an_agent_names_it_by_its_executable() {
    let scratch = scratch_dir("bash-exec-agent");
    let agent = write_script(SENTINEL_WRITE, &scratch.path().join("claude")).unwrap();
    for bash in bashes() {
        let lines = bash_exec_log(bash, &format!("{} --resume", agent.display()));
        assert_eq!(started_programs(&lines), ["claude"], "{bash}: {lines:?}");
    }
}

#[test]
fn an_empty_enter_under_the_users_prompt_command_starts_no_command() {
    for bash in bashes() {
        let log = RelayLog::new();
        relayed_bash_output(
            bash,
            &log,
            "PS1='> '\nPROMPT_COMMAND='history -a'\n",
            "\n\ntrue\n\nexit\n",
        );
        let lines = log.lines_once(|lines| lines.len() >= 3);
        assert_eq!(starts(&lines).len(), 2, "true and exit: {bash}: {lines:?}");
        assert_eq!(finished_statuses(&lines), ["0"], "{bash}: {lines:?}");
    }
}

#[test]
fn a_debug_trap_the_users_prompt_sets_late_still_fires_beside_the_reports() {
    let users_rc = r#"PS1='> '
theirs() { echo "[theirs:$BASH_COMMAND]"; }
PROMPT_COMMAND='[ -n "$installed" ] || { trap theirs DEBUG; installed=1; }'
"#;
    for bash in bashes() {
        let log = RelayLog::new();
        let output = relayed_bash_output(bash, &log, users_rc, "true\nexit\n");
        assert!(output.contains("[theirs:true]"), "{bash}: {output:?}");
        assert!(
            !output.contains("[theirs:trap -p PIPE"),
            "their trap never sees our reads: {bash}: {output:?}"
        );
        let lines = log.lines_once(|lines| !starts(lines).is_empty());
        assert!(!starts(&lines).is_empty(), "{bash}: {lines:?}");
    }
}

#[test]
fn the_users_debug_trap_sees_no_arguments_of_ours() {
    let users_rc = r#"PS1='> '
theirs() { case "$BASH_COMMAND" in true) echo "[args:$#]" ;; esac; }
PROMPT_COMMAND='[ -n "$installed" ] || { trap '"'"'theirs "$@"'"'"' DEBUG; installed=1; }'
"#;
    for bash in bashes() {
        let output = relayed_bash_output(bash, &RelayLog::new(), users_rc, "true\nexit\n");
        assert!(output.contains("[args:0]"), "{bash}: {output:?}");
    }
}

#[test]
fn the_users_debug_trap_still_skips_a_command_under_extdebug() {
    let users_rc = r#"PS1='> '
shopt -s extdebug
guard() { case "$BASH_COMMAND" in *BLOCKED*) return 1 ;; esac; }
trap guard DEBUG
"#;
    for bash in bashes() {
        let output = relayed_bash_output(
            bash,
            &RelayLog::new(),
            users_rc,
            "echo RAN-$((1+1))\necho BLOCKED-$((1+1))\nexit\n",
        );
        assert!(output.contains("RAN-2"), "{bash}: {output:?}");
        assert!(!output.contains("BLOCKED-2"), "{bash}: {output:?}");
    }
}

#[test]
fn an_exec_the_users_debug_trap_skips_under_extdebug_replaces_nothing() {
    let users_rc = r#"PS1='> '
shopt -s extdebug
guard() { case "$BASH_COMMAND" in exec*) return 1 ;; esac; }
trap guard DEBUG
"#;
    for bash in bashes() {
        let output = relayed_bash_output(
            bash,
            &RelayLog::new(),
            users_rc,
            &format!("marker=kept\nexec {bash}\necho \"marker=[$marker]\"\nexit\n"),
        );
        assert!(output.contains("marker=[kept]"), "{bash}: {output:?}");
    }
}

#[test]
fn the_last_argument_survives_the_reports_for_the_user_and_their_own_trap() {
    let users_rc = r#"PS1='> '
theirs() { case "$BASH_COMMAND" in true) echo "[theirs:$1]" ;; esac; }
PROMPT_COMMAND='[ -n "$installed" ] || { trap '"'"'theirs "$_"'"'"' DEBUG; installed=1; }'
"#;
    for bash in bashes() {
        let output = relayed_bash_output(
            bash,
            &RelayLog::new(),
            users_rc,
            "echo foo bar\necho \"last=$_\"\necho one two\ntrue\nexit\n",
        );
        assert!(output.contains("last=bar"), "{bash}: {output:?}");
        assert!(output.contains("[theirs:two]"), "{bash}: {output:?}");
    }
}

/// A tab's bash under the integration running `script` with `-c`, as its
/// `--init-file` and `-i` leave it.
fn bash_running(bash: &str, integration: &Integration, script: &str) -> String {
    let environment = in_pane(integration.environment(Terminal::NotGhostty), PANE);
    integration.shell_output(bash, &["-c", script], environment, "", Stderr::WithOutput)
}

#[test]
fn a_comma_decimal_locale_still_gives_bash_a_sane_duration() {
    // bash 5 ignores an assignment to EPOCHREALTIME until it is unset.
    let script = "unset EPOCHREALTIME\n\
        EPOCHREALTIME='1700000000,250000'\n\
        _multishell_command_started\n\
        EPOCHREALTIME='1700000004,750000'\n\
        _multishell_precmd\n";
    for bash in bashes() {
        let log = RelayLog::new();
        let integration = Integration::with_helper(&log.helper().display().to_string());
        let output = bash_running(bash, &integration, script);
        let lines = log.lines_once(|lines| !finished_statuses(lines).is_empty());
        let finished: Vec<&String> = lines
            .iter()
            .filter(|it| it.starts_with("command-finished"))
            .collect();
        assert_eq!(
            finished,
            ["command-finished 0 4"],
            "{bash}: {lines:?} {output:?}"
        );
    }
}

#[test]
fn bash_chains_to_a_trap_its_user_installed_first() {
    for bash in bashes() {
        let integration = Integration::new();
        let marks = integration.home().join("theirs.txt").display().to_string();
        let output = tab_bash_output(
            bash,
            &integration,
            &format!("trap 'printf x >> {marks}' DEBUG\n"),
            "uname\nexit\n",
        );
        let theirs = fs::read_to_string(&marks).unwrap_or_default();
        assert!(!theirs.is_empty(), "{bash}: {output:?}");
        assert!(
            !output.contains(&marks),
            "run as one word: {bash}: {output:?}"
        );
    }
}

#[test]
fn a_bare_wait_in_a_bash_tab_returns() {
    for bash in bashes() {
        let log = RelayLog::new();
        let integration = Integration::with_helper(&log.helper().display().to_string());
        let pid_file = integration.home().join("pid");
        let script = format!(
            "printf '%s' $$ > {}\nwait\nprintf 'waited\\n'",
            any_shell_quoted(&pid_file.display().to_string())
        );
        let (finished, outcome) = channel();
        let printed = std::thread::scope(|scope| {
            scope.spawn(|| finished.send(bash_running(bash, &integration, &script)));
            let printed = outcome.recv_timeout(WAIT_LIMIT);
            if printed.is_err() {
                kill_written_pid(&pid_file);
            }
            printed
        });
        let printed = printed.unwrap_or_else(|_| panic!("{bash}: a bare wait never returned"));
        assert!(printed.contains("waited"), "{bash}: {printed:?}");
    }
}

/// What a script left running: a hung shell, so the test fails rather than hangs
/// the run, or a child that was to outlive its shell.
fn kill_written_pid(pid_file: &Path) {
    if let Some(pid) = written_pid(pid_file) {
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
    }
}

fn written_pid(pid_file: &Path) -> Option<rustix::process::Pid> {
    let text = fs::read_to_string(pid_file).ok()?;
    let pid = text.trim().parse::<i32>().ok().filter(|pid| *pid > 0)?;
    rustix::process::Pid::from_raw(pid)
}

fn is_written_pid_running(pid_file: &Path) -> bool {
    written_pid(pid_file).is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

/// `condition` waited on inside a script, given up on rather than hung on.
fn waiting_until(condition: &str) -> String {
    format!(
        "tries=0\nuntil {condition} || [ $tries -ge 200 ]; do\n\
         sleep 0.05; tries=$((tries + 1)); done"
    )
}

fn script_output(bash: &str, log: &RelayLog, users_rc: &str, script: &str) -> String {
    let integration = Integration::with_helper(&log.helper().display().to_string());
    integration.write_home_file(".bashrc", users_rc);
    bash_running(bash, &integration, script)
}

fn kinds(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .map(|it| it.split(' ').next().unwrap_or_default())
        .collect()
}

const ONE_COMMAND: &str = "_multishell_command_started ls\ntrue\n_multishell_precmd";
const ONE_COMMANDS_KINDS: [&str; 2] = ["command-started", "command-finished"];

#[test]
fn a_bash_whose_relay_was_killed_lives_on_and_reports_through_the_helper() {
    for bash in bashes() {
        let log = RelayLog::relaying_as("echo \"$PPID $$\" > \"$directory/pids\"\nexec sleep 60");
        let pids = log.quoted_file("pids");
        let script = [
            waiting_until(&format!("[ -s {pids} ]")),
            format!("read -r reader relay < {pids}\nkill -KILL \"$reader\" \"$relay\""),
            waiting_until("! { kill -0 \"$reader\" || kill -0 \"$relay\"; } 2>/dev/null"),
            ONE_COMMAND.to_owned(),
            "echo alive\necho still-heard >&2".to_owned(),
        ]
        .join("\n");

        let output = script_output(bash, &log, "", &script);

        assert!(output.contains("alive"), "{bash}: {output:?}");
        assert!(output.contains("still-heard"), "{bash}: {output:?}");
        assert_eq!(kinds(&log.lines()), ONE_COMMANDS_KINDS, "{bash}");
    }
}

#[test]
fn a_relay_that_ends_in_failure_without_reading_loses_no_report() {
    for bash in bashes() {
        let refusing = format!("{}\nexit 2", waiting_until("[ -e \"$directory/written\" ]"));
        let log = RelayLog::relaying_as(&refusing);
        let script = format!("{ONE_COMMAND}\n: > {}", log.quoted_file("written"));

        script_output(bash, &log, "", &script);

        let lines = log.lines_once(|lines| lines.len() >= 2);
        assert_eq!(kinds(&lines), ONE_COMMANDS_KINDS, "{bash}: {lines:?}");
    }
}

#[test]
fn the_loop_standing_in_for_a_relay_ends_with_its_shell_though_a_child_holds_the_pipe() {
    for bash in bashes() {
        let log = RelayLog::relaying_as("echo \"$PPID\" > \"$directory/loop\"\nexit 2");
        let script = format!(
            "{}\nsleep 60 </dev/null >/dev/null 2>&1 &\necho $! > {}",
            waiting_until(&format!("[ -s {} ]", log.quoted_file("loop"))),
            log.quoted_file("child")
        );

        script_output(bash, &log, "", &script);

        let child_was_running = is_written_pid_running(&log.file("child"));
        let loop_ended = poll_until(LOG_WAIT, || !is_written_pid_running(&log.file("loop")));
        kill_written_pid(&log.file("child"));
        assert!(written_pid(&log.file("loop")).is_some(), "{bash}");
        assert!(
            child_was_running,
            "{bash}: the child ended before its shell was read"
        );
        assert!(loop_ended, "{bash}: the loop outlived its shell");
    }
}

#[test]
fn a_pipe_trap_the_user_sets_survives_the_reports_after_it() {
    let script = "trap 'echo mine' PIPE\n\
        _multishell_command_started true\n_multishell_precmd\ntrap -p PIPE";
    for bash in bashes() {
        let output = script_output(bash, &RelayLog::new(), "", script);
        assert!(
            output.contains("trap -- 'echo mine' SIGPIPE"),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn bash_writes_each_report_to_the_relay_without_a_subshell() {
    for bash in bashes() {
        let log = RelayLog::new();
        let users_rc = format!(
            "printf() {{\n\
             case \"$2\" in command-*) echo \"$BASH_SUBSHELL ${{2%% *}}\" >> {} ;; esac\n\
             builtin printf \"$@\"\n}}\n",
            log.quoted_file("depths")
        );

        script_output(bash, &log, &users_rc, ONE_COMMAND);

        let depths = fs::read_to_string(log.file("depths")).unwrap_or_default();
        assert_eq!(depths, "0 command-started\n0 command-finished\n", "{bash}");
    }
}
