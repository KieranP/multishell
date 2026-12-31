//! The one line every agent's hooks run, and how to tell it from a user's own.

use crate::state_paths::HELPER_NAME;

/// How `helper_reference` spells the home folder.
pub(super) const HOME_VARIABLE: &str = "$HOME";
pub const AGENT_HOOK: &str = "agent-hook";
/// What the first builds' Claude hooks ran. The helper still answers it, and
/// reports nothing, as it names no agent.
pub const CLAUDE_HOOK: &str = "claude-hook";

/// Runs the helper rather than `exec`ing it, and exits 0 whatever became of
/// it; parses in fish as well as sh. See docs/design/agents/hook-files.md.
pub(super) fn command(agent: &str, helper: &str, event: Option<&str>) -> String {
    let naming = event.map_or(String::new(), |event| format!(" --event {event}"));
    let helper = double_quoted(helper);
    format!("[ -x \"{helper}\" ] && \"{helper}\" {AGENT_HOOK} --agent {agent}{naming}; exit 0")
}

/// The path escaped for double quotes, a leading `$HOME` left to expand. A
/// backtick steps out into single quotes: fish keeps the backslash sh needs.
fn double_quoted(helper: &str) -> String {
    let (home, rest) = match helper.strip_prefix(HOME_VARIABLE) {
        Some(rest) => (HOME_VARIABLE, rest),
        None => ("", helper),
    };
    let mut escaped = home.to_owned();
    for character in rest.chars() {
        match character {
            '`' => escaped.push_str("\"'`'\""),
            '"' | '\\' | '$' => {
                escaped.push('\\');
                escaped.push(character);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

/// Whether a hook line is ours. Whole words, not substrings: the user's own
/// `multishell-agent-hook-logger` spells both names, and Remove must leave it.
pub(super) fn is_our_hook(command: &str) -> bool {
    let words: Vec<&str> = command
        .split(|it: char| it.is_whitespace() || it == '"' || it == '\'')
        .filter(|it| !it.is_empty())
        .map(|word| word.trim_matches(|it| ";&|()".contains(it)))
        .collect();
    let runs_the_helper = words
        .iter()
        .any(|word| *word == HELPER_NAME || word.ends_with(&format!("/{HELPER_NAME}")));
    runs_the_helper
        && words
            .iter()
            .any(|word| *word == AGENT_HOOK || *word == CLAUDE_HOOK)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    const HELPER: &str = "$HOME/Library/Application Support/Multishell/bin/multishell";

    fn status_of(line: &str) -> Option<i32> {
        Command::new("/bin/sh")
            .args(["-c", line])
            .env("HISTFILE", "")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .code()
    }

    #[test]
    fn the_command_guards_on_the_helper_names_the_agent_and_ends_in_exit_zero() {
        let command = command("codex", HELPER, None);
        assert_eq!(
            command,
            format!("[ -x \"{HELPER}\" ] && \"{HELPER}\" agent-hook --agent codex; exit 0")
        );
        assert!(!command.contains('='));
        assert!(is_our_hook(&command));
        assert!(!is_our_hook("curl -sf http://127.0.0.1:9/hook"));
        assert!(
            super::command("antigravity", HELPER, Some("Stop"))
                .ends_with("agent-hook --agent antigravity --event Stop; exit 0")
        );
    }

    #[test]
    fn a_helper_that_dies_takes_the_dots_with_it_and_not_the_tool_call() {
        let directory = scratch_dir("hooks");
        let fake = directory.path().join("multishell");
        let line = command("copilot", &fake.display().to_string(), None);
        for ending in ["exit 3", "exit 2", "kill -TERM $$"] {
            std::fs::remove_file(&fake).ok();
            write_script(ending, &fake).unwrap();
            assert_eq!(status_of(&line), Some(0), "{ending}");
        }
        std::fs::remove_file(&fake).unwrap();
        assert_eq!(status_of(&line), Some(0), "missing");
    }

    /// The line of a fake helper in `folder`, and the file it makes as it runs.
    fn line_of_a_marking_helper(scratch: &Path, folder: &str) -> (String, PathBuf) {
        let folder = scratch.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let marker = scratch.join("ran");
        let fake = folder.join("multishell");
        write_script(&format!("touch '{}'", marker.display()), &fake).unwrap();
        let line = command("codex", &fake.display().to_string(), None);
        (line, marker)
    }

    #[test]
    fn a_helper_path_holding_shell_characters_is_still_the_one_run() {
        let directory = scratch_dir("hooks");
        let (line, marker) = line_of_a_marking_helper(directory.path(), "data$x \"q\" \\");
        assert_eq!(status_of(&line), Some(0));
        assert!(marker.exists(), "{line}");
        assert!(is_our_hook(&line), "{line}");
    }

    #[test]
    fn a_helper_path_holding_a_backtick_is_the_one_sh_and_fish_run() {
        let directory = scratch_dir("hooks");
        let (line, marker) = line_of_a_marking_helper(directory.path(), "a`b $c \"d\" \\e");
        let environment = multishell_test_support::shells::bare_shell_environment(directory.path());
        for shell in std::iter::once("/bin/sh").chain(multishell_test_support::shells::fish()) {
            std::fs::remove_file(&marker).ok();
            let status = Command::new(shell)
                .args(["-c", &line])
                .env_clear()
                .envs(environment.iter().map(|(key, value)| (key, value)))
                .stdin(Stdio::null())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(0), "{shell}: {line}");
            assert!(marker.exists(), "{shell}: {line}");
        }
        assert!(is_our_hook(&line), "{line}");
    }

    #[test]
    fn the_line_the_first_builds_wrote_is_still_ours_to_replace() {
        let retired = format!("[ -x \"{HELPER}\" ] && exec \"{HELPER}\" claude-hook; exit 0");
        assert!(is_our_hook(&retired));
    }

    #[test]
    fn a_users_own_hook_that_merely_spells_the_names_is_not_ours() {
        for command in [
            "~/bin/multishell-agent-hook-logger",
            "$HOME/bin/log-multishell-agent-hook --verbose",
            "echo multishell agent-hooked",
            "notify multishell_agent_hook",
            "run claude-hooks",
            "~/bin/mymultishell agent-hook",
        ] {
            assert!(!is_our_hook(command), "{command:?}");
        }
    }
}
