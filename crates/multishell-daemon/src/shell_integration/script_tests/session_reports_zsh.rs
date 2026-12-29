use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use multishell_core::integrations::shells::any_shell_quoted;
use multishell_test_support::detached::Stderr;
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::is_installed;

use super::harness::{
    Environment, Integration, Terminal, WORKTREE_PATH_VARIABLE, ZSH, in_pane, in_session, output,
    zsh_output, zsh_tab_environment,
};
use crate::control::{ReportedState, SessionStateReport};

const SENT_BY_PRINT: &str = "_multishell_send() { print -r -- \"sent $1\" }\n";
const RUNNING: &str = "\"state\":\"running\"";
const DONE: &str = "\"state\":\"done\"";
/// A pane id the report reader takes as a session: it reads only a UUID.
const SESSION: &str = "01234567-89AB-CDEF-0123-456789ABCDEF";
const REPORT_WAIT: Duration = Duration::from_secs(10);
/// zsh writes its own lines only on macOS; this tests them on Linux too.
const CONNECTING_ITSELF: &str = "OSTYPE=darwin";
/// A locale whose decimal separator is a comma, where this machine has it.
const COMMA_LOCALE: &str = "de_DE.UTF-8";

/// A tab outside Ghostty whose socket is `socket`, or none.
fn script_environment(integration: &Integration, socket: Option<&Path>) -> Environment {
    let no_socket = integration.home().join("no-socket");
    in_session(
        in_pane(integration.environment(Terminal::NotGhostty), "zsh-script"),
        socket.unwrap_or(&no_socket),
    )
}

fn zsh_script_output(integration: &Integration, script: &str, socket: Option<&Path>) -> String {
    let environment = script_environment(integration, socket);
    output(ZSH, &["-c", script], &environment, "", Stderr::WithOutput)
}

fn sourcing_zshrc(integration: &Integration) -> String {
    format!(
        "source {}",
        any_shell_quoted(&integration.zshrc().display().to_string())
    )
}

/// The lines the real `.zshrc` sends as it runs each line given, with the
/// send replaced so nothing needs a socket.
fn zsh_sent_lines(calls: &[&str]) -> Option<Vec<String>> {
    if !is_installed(ZSH) {
        return None;
    }
    let integration = Integration::new();
    let mut script = vec![
        sourcing_zshrc(&integration),
        r#"_multishell_send() { print -r -- "$1" }"#.to_owned(),
    ];
    script.extend(calls.iter().map(|it| (*it).to_owned()));
    let text = zsh_script_output(&integration, &script.join("\n"), None);
    Some(text.lines().map(str::to_owned).collect())
}

/// Read to its end as the daemon reads a line: Linux holds a connect to a
/// listener that never accepts once two are queued.
fn accepting_every_line(socket: &Path) -> Receiver<String> {
    let listener = UnixListener::bind(socket).unwrap();
    let (lines, received) = channel();
    std::thread::spawn(move || {
        for mut connection in listener.incoming().flatten() {
            let mut line = String::new();
            let _ = connection.read_to_string(&mut line);
            let _ = lines.send(line);
        }
    });
    received
}

fn zsh_tab_output(input: &str) -> Option<String> {
    zsh_output(None, input, None)
}

#[test]
fn zsh_marks_each_line_it_sends_as_its_own_and_names_no_plain_command() {
    let calls = [
        "_multishell_preexec 'ls -la ~/codex'",
        "_multishell_preexec 'git status'",
    ];
    let Some(lines) = zsh_sent_lines(&calls) else {
        return;
    };
    let lines: Vec<&String> = lines.iter().filter(|it| it.contains(RUNNING)).collect();
    assert_eq!(lines.len(), calls.len(), "one line per command: {lines:?}");
    for line in lines {
        assert!(line.contains("\"shell\":true"), "{line:?}");
        assert!(!line.contains("command"), "{line:?}");
    }
}

#[test]
fn zsh_names_an_agent_it_starts_by_its_executable_past_a_prefix() {
    let Some(lines) = zsh_sent_lines(&["_multishell_preexec 'FOO=1 claude --resume'"]) else {
        return;
    };
    let started: Vec<&String> = lines.iter().filter(|it| it.contains(RUNNING)).collect();
    assert_eq!(started.len(), 1, "{lines:?}");
    assert!(started[0].contains("\"command\":\"claude\""), "{started:?}");
}

#[test]
fn zsh_names_an_agent_behind_an_alias_or_past_where_its_short_line_is_cut() {
    let long = "ANTHROPIC_BASE_URL=https://bedrock-proxy.internal.example.com/anthropic/v1";
    let Some(lines) = zsh_sent_lines(&[
        "_multishell_preexec 'cx' 'codex --continue' 'codex --continue'",
        &format!("_multishell_preexec '{long} codex' '{long} =' '{long} codex'"),
        "_multishell_preexec 'MY_CODEX=1 ls'",
    ]) else {
        return;
    };
    let names_codex: Vec<bool> = lines
        .iter()
        .filter(|it| it.contains(RUNNING))
        .map(|it| it.contains("\"command\":\"codex\""))
        .collect();
    assert_eq!(names_codex, [true, true, false], "{lines:?}");
}

/// An integration whose helper keeps the arguments it is run with in the file named.
fn recording_helper(folder: &Path) -> (Integration, PathBuf) {
    let arguments = folder.join("arguments");
    let helper = folder.join("helper");
    let quoted_arguments = any_shell_quoted(&arguments.display().to_string());
    let recording = format!("printf '%s\\n' \"$*\" >> {quoted_arguments}");
    write_script(&recording, &helper).unwrap();
    let integration = Integration::with_helper(&helper.display().to_string());
    (integration, arguments)
}

#[test]
fn a_linux_zsh_sends_its_reports_through_the_helper_and_never_connects_itself() {
    if !is_installed(ZSH) {
        return;
    }
    let helper_home = scratch_dir("recording-helper");
    let (integration, arguments) = recording_helper(helper_home.path());
    let socket = integration.home().join("s");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let script = format!(
        "{}\nOSTYPE=linux-gnu\n_multishell_preexec 'git status'",
        sourcing_zshrc(&integration)
    );

    zsh_script_output(&integration, &script, Some(&socket));

    let sent = fs::read_to_string(&arguments).unwrap_or_default();
    assert!(sent.contains("command-started --pid"), "{sent:?}");
    let connection = listener.accept().map(|_| ()).map_err(|error| error.kind());
    assert_eq!(connection, Err(ErrorKind::WouldBlock));
}

#[test]
fn a_zsh_whose_sockets_path_zsocket_would_cut_sends_its_reports_through_the_helper() {
    if !is_installed(ZSH) {
        return;
    }
    let helper_home = scratch_dir("recording-helper");
    let (integration, arguments) = recording_helper(helper_home.path());
    let script = format!(
        "{}\n{CONNECTING_ITSELF}\n_multishell_preexec 'git status'",
        sourcing_zshrc(&integration)
    );
    let sent_over = |socket: String| {
        let _none_yet = fs::remove_file(&arguments);
        zsh_script_output(&integration, &script, Some(Path::new(&socket)));
        fs::read_to_string(&arguments).unwrap_or_default()
    };

    assert_eq!(sent_over(format!("/{}", "s".repeat(102))), "");
    for longer in [
        format!("/{}", "s".repeat(103)),
        format!("/{}", "\u{e9}".repeat(60)),
    ] {
        let sent = sent_over(longer);
        assert!(sent.contains("command-started --pid"), "{sent:?}");
    }
}

#[test]
fn zsh_under_no_unset_still_installs_the_reports() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let script = format!(
        "setopt no_unset\n{}\nprint -r -- \"hooks=${{precmd_functions[*]-}}\"",
        sourcing_zshrc(&integration)
    );
    let mut environment = script_environment(&integration, None);
    environment.insert(
        "ZDOTDIR".to_owned(),
        integration.files().zsh_directory().display().to_string(),
    );
    let printed = output(ZSH, &["-c", &script], &environment, "", Stderr::WithOutput);
    assert!(printed.contains("hooks=_multishell_precmd"), "{printed:?}");
}

#[test]
fn zsh_reports_leave_the_users_reply_alone() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let socket = integration.home().join("s");
    let sent = accepting_every_line(&socket);
    let script = format!(
        "{}\n\
         {CONNECTING_ITSELF}\n\
         REPLY=kept\n\
         _multishell_preexec true\n\
         _multishell_precmd\n\
         print -r -- \"REPLY=[$REPLY]\"",
        sourcing_zshrc(&integration)
    );
    let printed = zsh_script_output(&integration, &script, Some(&socket));
    assert!(printed.contains("REPLY=[kept]"), "{printed:?}");
    let first = sent.recv_timeout(REPORT_WAIT).unwrap();
    assert!(first.contains(RUNNING), "{first:?}");
}

#[test]
fn zsh_reports_a_commands_end_before_the_users_prompt_hooks_run() {
    let Some(printed) = zsh_output(
        None,
        &format!("{SENT_BY_PRINT}true\nexit\n"),
        Some("theirs() { print -r -- theirs-ran }\nprecmd_functions+=(theirs)\n"),
    ) else {
        return;
    };
    let started = printed.find(RUNNING).expect(&printed);
    let rest = &printed[started..];
    let done = rest.find(DONE).expect(&printed);
    let theirs = rest.find("theirs-ran").expect(&printed);
    assert!(done < theirs, "{printed:?}");
}

#[test]
fn a_zsh_that_execs_zsh_keeps_the_reports() {
    let input = "exec zsh -i\n\
        print -r -- \"hooks=[${precmd_functions[*]}] zdotdir=[${ZDOTDIR-}]\"\nexit\n";
    let Some(printed) = zsh_tab_output(input) else {
        return;
    };
    assert!(printed.contains("_multishell_precmd"), "{printed:?}");
    assert!(printed.contains("zdotdir=[]"), "{printed:?}");
}

#[test]
fn a_zsh_execd_under_another_name_keeps_the_reports() {
    let input = "exec -a renamed zsh -i\nprint -r -- \"hooks=[${precmd_functions[*]}]\"\nexit\n";
    let Some(printed) = zsh_tab_output(input) else {
        return;
    };
    assert!(printed.contains("_multishell_precmd"), "{printed:?}");
}

#[test]
fn a_zsh_that_execs_zsh_sends_no_start_for_the_exec() {
    let Some(printed) = zsh_tab_output(&format!("{SENT_BY_PRINT}exec zsh -i\nexit\n")) else {
        return;
    };
    assert!(printed.contains(DONE), "{printed:?}");
    assert!(!printed.contains(RUNNING), "{printed:?}");
}

#[test]
fn a_zsh_that_execs_a_shell_left_at_a_prompt_sends_no_start() {
    for program in [
        "zsh -f",
        "zsh -o norcs",
        "zsh --no-rcs",
        "bash --norc",
        "sh",
        "bash -O extglob",
        "fish -C 'set x 1'",
        "fish --init-command 'set x 1'",
        "zsh --emulate sh",
        "-a name zsh",
        "tcsh",
        "csh",
        "nu",
    ] {
        let Some(printed) = zsh_tab_output(&format!("{SENT_BY_PRINT}exec {program}\nexit\n"))
        else {
            return;
        };
        assert!(printed.contains(DONE), "exec {program}: {printed:?}");
        assert!(!printed.contains(RUNNING), "exec {program}: {printed:?}");
    }
}

#[test]
fn a_zsh_that_execs_a_command_sends_its_start() {
    for program in [
        "zsh -c true",
        "zsh -fc true",
        "bash missing-script.sh",
        "true",
        "-a name zsh -c true",
        "bash -O extglob missing-script.sh",
    ] {
        let Some(printed) = zsh_tab_output(&format!("{SENT_BY_PRINT}exec {program}\n")) else {
            return;
        };
        assert!(printed.contains(RUNNING), "exec {program}: {printed:?}");
    }
}

#[test]
fn a_zsh_that_execs_its_shell_variable_keeps_the_reports() {
    for word in ["\"$SHELL\"", "$SHELL", "${SHELL}"] {
        let input = format!(
            "export SHELL={ZSH}\nexec {word} -i\nprint -r -- \"hooks=[${{precmd_functions[*]}}]\"\nexit\n"
        );
        let Some(printed) = zsh_tab_output(&input) else {
            return;
        };
        assert!(
            printed.contains("_multishell_precmd"),
            "{word}: {printed:?}"
        );
    }
}

#[test]
fn a_zsh_exec_that_reads_no_rc_keeps_the_users_zdotdir() {
    for exec in [
        "exec zsh -f",
        "exec zsh -c 'print -r -- \"zdotdir=[${ZDOTDIR-}]\"'",
    ] {
        let input = format!("{exec}\nprint -r -- \"zdotdir=[${{ZDOTDIR-}}]\"\nexit\n");
        let Some(printed) = zsh_tab_output(&input) else {
            return;
        };
        assert!(printed.contains("zdotdir=[]"), "{exec}: {printed:?}");
    }
}

#[test]
fn a_reload_that_did_not_replace_the_shell_hands_zdotdir_back() {
    let input = "omz reload\nprint -r -- \"zdotdir=[${ZDOTDIR-}]\"\nexit\n";
    let Some(printed) = zsh_tab_output(input) else {
        return;
    };
    assert!(printed.contains("zdotdir=[]"), "{printed:?}");
}

#[test]
fn a_users_errexit_does_not_end_zsh_at_its_first_prompt() {
    let Some(printed) = zsh_output(
        None,
        "true\nprint -r survived\nexit\n",
        Some("setopt err_exit\n"),
    ) else {
        return;
    };
    assert!(printed.contains("survived"), "{printed:?}");
}

#[test]
fn a_report_the_helper_fails_to_send_does_not_end_a_zsh_under_errexit() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::with_helper("/usr/bin/false");
    let printed = integration.interactive_output(
        ZSH,
        zsh_tab_environment(&integration, None),
        "setopt err_exit\ndisable zsocket\ntrue\nprint -r survived\nexit\n",
    );
    assert!(printed.contains("survived"), "{printed:?}");
}

#[test]
fn zsh_reports_idle_only_as_the_shell_itself_exits_and_not_a_subshell() {
    let Some(lines) = zsh_sent_lines(&["(exit 4)", "print -r after"]) else {
        return;
    };
    assert!(lines.iter().any(|it| it == "after"), "{lines:?}");
    let idles = lines
        .iter()
        .filter(|it| it.contains("\"state\":\"idle\""))
        .count();
    assert_eq!(idles, 1, "{lines:?}");
}

#[test]
fn zsh_sends_an_idle_line_for_its_session_on_the_way_out() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let input = r#"_multishell_send() { print -r -- "line=$1" }; _multishell_zshexit"#;
    integration.write_home_file("script.zsh", input);
    let script = integration.home().join("script.zsh").display().to_string();
    let printed = integration.shell_output(
        ZSH,
        &["-i", &script],
        zsh_tab_environment(&integration, None),
        input,
        Stderr::WithOutput,
    );
    assert!(
        printed.contains(r#"line={"v":1,"state":"idle","session":"zsh-output""#),
        "{printed:?}"
    );
}

/// A tab's zsh given `script` with `-i -c`, its socket a listener here: what
/// it printed, and the first `count` lines it sent.
fn zsh_sending(
    integration: &Integration,
    script: &str,
    variables: &[(&str, &str)],
    count: usize,
) -> (String, Vec<String>) {
    let socket = integration.home().join("s");
    let sent = accepting_every_line(&socket);
    let mut environment = in_session(
        in_pane(integration.environment(Terminal::NotGhostty), SESSION),
        &socket,
    );
    environment.extend(
        variables
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
    );
    let script = format!("{CONNECTING_ITSELF}; {script}");
    let printed = integration.shell_output(
        ZSH,
        &["-i", "-c", &script],
        environment,
        "",
        Stderr::Discarded,
    );
    let lines = (0..count)
        .map_while(|_| sent.recv_timeout(REPORT_WAIT).ok())
        .collect();
    (printed, lines)
}

fn parsed(lines: &[String]) -> Vec<SessionStateReport> {
    lines
        .iter()
        .filter_map(|it| SessionStateReport::parse(it))
        .collect()
}

#[test]
fn a_comma_decimal_locale_still_sends_a_report_that_parses() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let mut probe_environment = integration.environment(Terminal::NotGhostty);
    probe_environment.insert("LC_ALL".to_owned(), COMMA_LOCALE.to_owned());
    let probe = output(
        ZSH,
        &["-f", "-c", "printf '%.3f' 1.5"],
        &probe_environment,
        "",
        Stderr::Discarded,
    );
    if !probe.contains(',') {
        return;
    }
    let (_, lines) = zsh_sending(
        &integration,
        "_multishell_preexec; true; _multishell_precmd",
        &[("LC_ALL", COMMA_LOCALE)],
        2,
    );
    let reports = parsed(&lines);
    assert_eq!(reports.len(), 2, "unparsed: {lines:?}");
    let done = reports
        .iter()
        .find(|it| it.state == ReportedState::Done)
        .unwrap_or_else(|| panic!("{lines:?}"));
    assert!(done.duration.is_some(), "{lines:?}");
}

#[test]
fn zsh_integration_follows_a_zdotdir_set_by_the_users_zshenv() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    integration.write_home_file(".zshenv", "export ZDOTDIR=\"$HOME/.config/zsh\"\n");
    integration.write_home_file(
        ".config/zsh/.zshrc",
        "export MULTISHELL_USER_RC_LOADED=relocated\n",
    );
    let (printed, lines) = zsh_sending(
        &integration,
        "printf '%s|%s' \"$MULTISHELL_USER_RC_LOADED\" \"$ZDOTDIR\"; _multishell_preexec",
        &[],
        1,
    );
    let relocated = integration.home().join(".config/zsh").display().to_string();
    assert_eq!(printed, format!("relocated|{relocated}"));
    let reports = parsed(&lines);
    assert_eq!(
        reports.first().map(|it| it.state),
        Some(ReportedState::Running),
        "{lines:?}"
    );
}

#[test]
fn a_worktree_path_holding_a_control_character_still_reports_from_zsh() {
    if !is_installed(ZSH) {
        return;
    }
    let worktree = "/w/re\tpo\nsit\"or\\y";
    let (_, lines) = zsh_sending(
        &Integration::new(),
        "_multishell_preexec; true; _multishell_precmd",
        &[(WORKTREE_PATH_VARIABLE, worktree)],
        2,
    );
    let reports = parsed(&lines);
    assert_eq!(reports.len(), 2, "unparsed: {lines:?}");
    let states: Vec<ReportedState> = reports.iter().map(|it| it.state).collect();
    assert_eq!(states, [ReportedState::Running, ReportedState::Done]);
    for report in reports {
        assert_eq!(report.working_directory.as_deref(), Some(worktree));
    }
}
