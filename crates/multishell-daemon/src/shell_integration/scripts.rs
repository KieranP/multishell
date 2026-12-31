//! The integration scripts, embedded, and the startup files made from them:
//! each `# include` joined in and each placeholder filled.

use multishell_core::integrations::agents::AGENTS;
use multishell_core::integrations::pane_variables;
use multishell_core::integrations::shells::any_shell_quoted;

/// Filled with the helper's path as one quoted word, so no character in a
/// checkout's path is read as shell.
const HELPER_PLACEHOLDER: &str = "__MULTISHELL_HELPER__";
/// The executables of the agents a shell names as it starts one; see
/// docs/design/agents/board-and-pane-rows.md.
const AGENTS_PLACEHOLDER: &str = "__MULTISHELL_AGENTS__";
const INCLUDE_DIRECTIVE: &str = "# include ";

macro_rules! resources {
    ($($folder:literal / $name:literal),+ $(,)?) => {
        const RESOURCES: &[(&str, &str, &str)] = &[
            $(($folder, $name, include_str!(concat!(
                "../../resources/shell-integration/", $folder, "/", $name
            )))),+
        ];
    };
}

resources! {
    "zsh" / "init.zsh",
    "zsh" / "leading-path.zsh",
    "zsh" / "exec-lines.zsh",
    "zsh" / "terminal-reports.zsh",
    "zsh" / "command-wrappers.zsh",
    "zsh" / "session-reports.zsh",
    "bash" / "init.bash",
    "bash" / "leading-path.sh",
    "bash" / "terminal-reports.bash",
    "bash" / "command-wrappers.bash",
    "bash" / "session-reports.bash",
    "fish" / "init.fish",
    "fish" / "leading-path.fish",
    "fish" / "exec-lines.fish",
    "fish" / "terminal-reports.fish",
    "fish" / "command-wrappers.fish",
    "fish" / "session-reports.fish",
}

pub(super) const USER_ZDOTDIR_VARIABLE: &str = pane_variables::USER_ZDOTDIR;

/// The zsh startup files placed in the directory a session's `ZDOTDIR` names.
/// Each sources the user's own first, editing no file of theirs.
pub(super) fn zsh_files(helper: &str) -> [(&'static str, String); 3] {
    let before_zshrc = |name| ChainedFile {
        name,
        end: ChainEnd::KeepsOurs,
        captures_user_zdotdir: true,
        restores_history: false,
        extra: None,
    };
    let zshrc = ChainedFile {
        name: ".zshrc",
        end: ChainEnd::HandsBack,
        captures_user_zdotdir: false,
        restores_history: true,
        extra: Some(script("zsh", "init.zsh", helper)),
    };
    [before_zshrc(".zshenv"), before_zshrc(".zprofile"), zshrc].map(|file| (file.name, file.text()))
}

/// For `--init-file`, which bash reads in place of `.bashrc`, skipping the
/// profile chain; the file reproduces that chain first.
pub(super) fn bash_init(helper: &str) -> String {
    script("bash", "init.bash", helper) + "\n"
}

/// For `-C`, which fish runs once its own config has.
pub(super) fn fish_init(helper: &str) -> String {
    script("fish", "init.fish", helper) + "\n"
}

/// The integration's own reordering of PATH, for a line through a login shell
/// that reads none of our files: POSIX but for zsh's and fish's.
pub(super) fn leading_path_statement(shell_name: &str) -> &'static str {
    let (folder, name) = match shell_name {
        "zsh" => ("zsh", "leading-path.zsh"),
        "fish" => ("fish", "leading-path.fish"),
        _ => ("bash", "leading-path.sh"),
    };
    resource(folder, name).unwrap_or_default()
}

/// What `ZDOTDIR` is left as when a file ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChainEnd {
    /// Ours still, so zsh reads our next file.
    KeepsOurs,
    /// The user's again, so a nested shell skips the chain.
    HandsBack,
}

/// One of zsh's startup files, which sources the user's own of its name.
struct ChainedFile {
    name: &'static str,
    end: ChainEnd,
    /// Whether the user's file may have pointed `ZDOTDIR` elsewhere for the next.
    captures_user_zdotdir: bool,
    /// Whether the history file is to be moved back beside the user's own.
    restores_history: bool,
    extra: Option<String>,
}

impl ChainedFile {
    fn text(self) -> String {
        let user_zdotdir_restore = format!(
            "if [ -n \"${{{USER_ZDOTDIR_VARIABLE}-}}\" ]; then\n  \
             export ZDOTDIR=\"${USER_ZDOTDIR_VARIABLE}\"\nelse\n  unset ZDOTDIR\nfi"
        );
        // macOS's /etc/zshrc names the history file after ZDOTDIR while it is
        // still ours; terminals/shell-integration.md.
        let history_from_users_directory = "case \"${HISTFILE-}\" in\n  \
             \"$_multishell_self_zdotdir\"/*) HISTFILE=\"${ZDOTDIR:-$HOME}/.zsh_history\" ;;\nesac";
        let capture =
            format!("[ -n \"${{ZDOTDIR-}}\" ] && export {USER_ZDOTDIR_VARIABLE}=\"$ZDOTDIR\"");
        let header = format!(
            "# Multishell zsh integration, for this app's terminals only. It chains\n\
             # to your own zsh startup files, so nothing here is written to your\n\
             # ~/.zshrc; it runs solely because Multishell set ZDOTDIR for this\n\
             # session.\n\
             _multishell_self_zdotdir=\"$ZDOTDIR\"\n\
             {user_zdotdir_restore}\n\
             {history}\n\
             [ -f \"${{ZDOTDIR:-$HOME}}/{name}\" ] && source \"${{ZDOTDIR:-$HOME}}/{name}\"\n\
             {capture}",
            name = self.name,
            history = if self.restores_history {
                history_from_users_directory
            } else {
                ""
            },
            capture = if self.captures_user_zdotdir {
                capture.as_str()
            } else {
                ""
            },
        );
        let footer = match self.end {
            ChainEnd::KeepsOurs => "export ZDOTDIR=\"$_multishell_self_zdotdir\"".to_owned(),
            ChainEnd::HandsBack => format!(
                "# Hand ZDOTDIR back to the user so nested shells do not re-enter this.\n\
                 {user_zdotdir_restore}"
            ),
        };
        [Some(header), self.extra, Some(footer)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    }
}

/// A script with its includes joined and placeholders filled, less its
/// trailing newlines, so callers place it in a chain.
fn script(folder: &str, name: &str, helper: &str) -> String {
    including_files(resource(folder, name).unwrap_or_default(), folder)
        .replace(HELPER_PLACEHOLDER, &any_shell_quoted(helper))
        .replace(AGENTS_PLACEHOLDER, &agent_executables())
}

fn agent_executables() -> String {
    let mut executables: Vec<&str> = AGENTS.iter().map(|agent| agent.executable).collect();
    executables.sort_unstable();
    executables.join(" ")
}

/// Each `# include <file>` line replaced by that file from the same folder,
/// indented as the line is, so the shell reads one file.
fn including_files(text: &str, folder: &str) -> String {
    text.split('\n')
        .map(|line| {
            let (indent, unindented) =
                line.split_at(line.len() - line.trim_start_matches(' ').len());
            let Some(included) = unindented
                .strip_prefix(INCLUDE_DIRECTIVE)
                .and_then(|name| resource(folder, name))
            else {
                return line.to_owned();
            };
            included
                .split('\n')
                .map(|included| {
                    if included.is_empty() {
                        String::new()
                    } else {
                        format!("{indent}{included}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `None` for a name the list above leaves out; a test checks every include.
fn resource(folder: &str, name: &str) -> Option<&'static str> {
    RESOURCES
        .iter()
        .find(|(it_folder, it_name, _)| *it_folder == folder && *it_name == name)
        .map(|(_, _, text)| text.trim_end_matches('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zshrc(helper: &str) -> String {
        zsh_files(helper)
            .into_iter()
            .find(|(name, _)| *name == ".zshrc")
            .map(|(_, text)| text)
            .unwrap()
    }

    #[test]
    fn each_included_file_is_joined_in_at_the_indent_of_its_line() {
        let zshrc = zshrc("/x/multishell");
        let bash = bash_init("/x/multishell");
        let fish = fish_init("/x/multishell");
        for text in [&zshrc, &bash, &fish] {
            assert!(!text.contains("# include "));
        }
        assert!(zshrc.contains("\n  _multishell_terminal_precmd() {"));
        assert!(zshrc.contains("\n  _multishell_report_state() {"));
        assert!(bash.contains("\n  _multishell_relayed() {"));
        assert!(bash.contains("\n  _multishell_prompt_marks() {"));
        assert!(fish.contains("\n    function _multishell_preexec --on-event fish_preexec"));
        assert!(
            fish.contains("\n        function _multishell_prompt_cursor --on-event fish_prompt")
        );
        assert!(fish.contains("\n        function sudo --wraps sudo"));
    }

    #[test]
    fn every_placeholder_is_filled_in() {
        let mut texts: Vec<String> = zsh_files("/x/multishell")
            .into_iter()
            .map(|(_, text)| text)
            .collect();
        texts.push(bash_init("/x/multishell"));
        texts.push(fish_init("/x/multishell"));
        for text in texts {
            assert!(!text.contains("__MULTISHELL_"), "{text}");
        }
    }

    #[test]
    fn the_bash_init_reproduces_the_login_chain_then_adds_hooks() {
        let text = bash_init("/x/multishell");
        assert!(text.contains(". /etc/profile"));
        assert!(text.contains("$HOME/.bash_profile"));
        assert!(
            text.contains("command-started --pid ") && text.contains("command-finished --exit ")
        );
        assert!(
            text.contains("${MULTISHELL_PANE_ID-}"),
            "reports nothing outside a tab, and reading it trips no nounset"
        );
        assert!(text.contains("/x/multishell"));
        assert!(text.find(".bashrc").unwrap() < text.find("command-started").unwrap());
    }

    #[test]
    fn the_three_startup_files_chain_to_the_user_and_only_zshrc_adds_hooks() {
        let files = zsh_files("/x/multishell");
        let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, [".zshenv", ".zprofile", ".zshrc"]);
        for (name, text) in &files {
            assert!(
                text.contains(&format!("source \"${{ZDOTDIR:-$HOME}}/{name}\"")),
                "{name} chains"
            );
        }
        let zshrc = zshrc("/x/multishell");
        assert!(zshrc.contains("command-started --pid $$"));
        assert!(zshrc.contains("command-finished --exit"));
        assert!(zshrc.contains("$MULTISHELL_PANE_ID"));
        assert!(zshrc.contains("/x/multishell"));
        assert!(
            zshrc.contains("add-zsh-hook zshexit _multishell_zshexit")
                && zshrc.contains("state idle")
        );
        assert!(
            !files[0].1.contains("command-started"),
            "hooks only in .zshrc"
        );
        let capture = "export MULTISHELL_USER_ZDOTDIR=\"$ZDOTDIR\"";
        assert!(files[0].1.contains(capture) && files[1].1.contains(capture));
        assert!(
            !zshrc.contains(capture),
            "the last file hands it back instead"
        );
    }

    #[test]
    fn the_zsh_prompt_says_a_click_in_it_may_move_the_cursor() {
        let zshrc = zshrc("/x/multishell");
        assert!(zshrc.contains("]133;A;cl=line"));
        assert!(zshrc.contains("]133;B"));
        assert!(zshrc.contains("add-zsh-hook precmd _multishell_prompt_marks"));
        assert!(zshrc.contains("add-zsh-hook preexec _multishell_terminal_preexec"));
        assert!(zshrc.contains("[ \"${TERM_PROGRAM-}\" = ghostty ]"));
    }

    #[test]
    fn the_bash_prompt_carries_every_mark_itself() {
        let text = bash_init("/x/multishell");
        assert!(text.contains("]133;A;cl=line"));
        assert!(text.contains("]133;B"));
        assert!(text.contains("]133;C"));
        assert!(
            text.contains("]133;D;"),
            "the end, which the daemon's state reads"
        );
        assert!(
            text.contains("${newline}_multishell_prompt_marks\"")
                && text.contains("${newline}_multishell_arm\"")
        );
        assert!(!text.contains("_multishell_prompt_marks; _multishell_arm"));
    }

    #[test]
    fn a_script_nothing_lists_is_not_found() {
        assert_eq!(resource("zsh", "missing.zsh"), None);
    }

    #[test]
    fn every_included_script_is_among_the_embedded_ones() {
        for (folder, name, text) in RESOURCES {
            for line in text.lines() {
                if let Some(included) = line.trim_start().strip_prefix(INCLUDE_DIRECTIVE) {
                    assert!(
                        resource(folder, included).is_some(),
                        "{folder}/{name} includes {included}"
                    );
                }
            }
        }
    }
}
