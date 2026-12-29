//! Real shells started on the generated files as a tab starts them, over a
//! scratch home with no startup file, and the escapes the integration writes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use multishell_core::integrations::pane_variables;
use multishell_core::integrations::shells::any_shell_quoted;
use multishell_core::model::worktree_placeholder::WorktreePlaceholder;
use multishell_test_support::detached::{Stderr, detached_output};
use multishell_test_support::scratch::{scratch_dir, write_script};
use multishell_test_support::shells::{installed, is_installed, scratch_home_environment};
use tempfile::TempDir;

use crate::shell_integration::{IntegrationFiles, shell_start};

pub(super) const ZSH: &str = "/bin/zsh";
const BASH_CANDIDATES: [&str; 3] = ["/bin/bash", "/opt/homebrew/bin/bash", "/usr/local/bin/bash"];
/// Executable and silent where the scripts call it, so the report half runs
/// and carries nothing.
const ECHO_HELPER: &str = "/bin/echo";
const SCRIPT_PROGRAM: &str = "/usr/bin/script";
pub(super) const DEFAULT_INPUT: &str = "true\nexit\n";

const FEATURES_VARIABLE: &str = "GHOSTTY_SHELL_FEATURES";
pub(super) const WORKTREE_PATH_VARIABLE: &str = WorktreePlaceholder::WorktreePath.variable();

pub(super) const PROMPT_START: &str = "\x1b]133;A;cl=line\x07";
pub(super) const INPUT_START: &str = "\x1b]133;B\x07";
pub(super) const OUTPUT_START: &str = "\x1b]133;C\x07";
pub(super) const ANY_COMMAND_END: &str = "\x1b]133;D";
pub(super) const ANY_TITLE: &str = "\x1b]2;";
pub(super) const DIRECTORY_REPORT_START: &str = "\x1b]7;kitty-shell-cwd://";
/// Tells libghostty the directory is no longer known.
pub(super) const UNKNOWN_DIRECTORY: &str = "\x1b]7;\x07";

pub(super) fn command_end(status: i32) -> String {
    format!("\x1b]133;D;{status}\x07")
}

pub(super) fn title(text: &str) -> String {
    format!("\x1b]2;{text}\x07")
}

/// 0 is the user's own shape, 1 and 2 a block, 5 and 6 a bar; odd blinks.
pub(super) fn cursor_shape(shape: u8) -> String {
    format!("\x1b[{shape} q")
}

pub(super) type Environment = BTreeMap<String, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Terminal {
    Ghostty,
    NotGhostty,
}

pub(super) fn bashes() -> Vec<&'static str> {
    installed(&BASH_CANDIDATES)
}

/// The generated files beside a scratch home; both go when this is dropped.
pub(super) struct Integration {
    files: IntegrationFiles,
    home: TempDir,
}

impl Integration {
    pub(super) fn new() -> Integration {
        Integration::with_helper(ECHO_HELPER)
    }

    pub(super) fn with_helper(helper: &str) -> Integration {
        Integration {
            files: IntegrationFiles::write(helper, None).unwrap(),
            home: scratch_dir("script-home"),
        }
    }

    /// Its helper at `helper` under the home, which `script` is what it does.
    pub(super) fn with_helper_at_home(
        helper: &str,
        script: impl Fn(&Path) -> String,
    ) -> Integration {
        let home = scratch_dir("script-home");
        let helper = home.path().join(helper);
        fs::create_dir_all(helper.parent().unwrap()).unwrap();
        write_script(&script(home.path()), &helper).unwrap();
        Integration {
            files: IntegrationFiles::write(helper.to_str().unwrap(), None).unwrap(),
            home,
        }
    }

    pub(super) fn files(&self) -> &IntegrationFiles {
        &self.files
    }

    pub(super) fn home(&self) -> &Path {
        self.home.path()
    }

    pub(super) fn zshrc(&self) -> PathBuf {
        self.files.zsh_directory().join(".zshrc")
    }

    pub(super) fn write_home_file(&self, name: &str, text: &str) {
        let path = self.home().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub(super) fn environment(&self, terminal: Terminal) -> Environment {
        let mut environment = scratch_environment(self.home());
        environment.insert("TERM".to_owned(), "dumb".to_owned());
        if terminal == Terminal::Ghostty {
            environment.insert("TERM_PROGRAM".to_owned(), "ghostty".to_owned());
        }
        environment
    }

    /// `shell` as `shell_start` starts a tab's, given `arguments` after its own.
    pub(super) fn shell_output(
        &self,
        shell: &str,
        arguments: &[&str],
        mut environment: Environment,
        input: &str,
        stderr: Stderr,
    ) -> String {
        let start = shell_start(Path::new(shell), Some(&self.files), None);
        let own = start.environment.into_iter();
        environment.extend(own.map(|(name, value)| (name, value.into_string().unwrap())));
        let mut all_arguments: Vec<&str> = start.arguments.iter().map(String::as_str).collect();
        all_arguments.extend(arguments);
        output(shell, &all_arguments, &environment, input, stderr)
    }

    /// All an interactive shell writes before its input runs out. bash prompts
    /// on stderr and zsh on stdout, so the two are read as one.
    pub(super) fn interactive_output(
        &self,
        shell: &str,
        environment: Environment,
        input: &str,
    ) -> String {
        let start = shell_start(Path::new(shell), Some(&self.files), None);
        let interactive: &[&str] = if start.arguments.iter().any(|it| it == "-i") {
            &[]
        } else {
            &["-i"]
        };
        self.shell_output(shell, interactive, environment, input, Stderr::WithOutput)
    }
}

pub(super) fn scratch_environment(home: &Path) -> Environment {
    let mut environment: Environment = scratch_home_environment(home).into_iter().collect();
    environment.insert("PATH".to_owned(), "/usr/bin:/bin".to_owned());
    environment
}

pub(super) fn output(
    program: &str,
    arguments: &[&str],
    environment: &Environment,
    input: &str,
    stderr: Stderr,
) -> String {
    let environment: Vec<(String, String)> = environment.clone().into_iter().collect();
    detached_output(program, arguments, &environment, input, stderr).unwrap()
}

pub(super) fn with_features(mut environment: Environment, features: Option<&str>) -> Environment {
    if let Some(features) = features {
        environment.insert(FEATURES_VARIABLE.to_owned(), features.to_owned());
    }
    environment
}

pub(super) fn in_pane(mut environment: Environment, pane: &str) -> Environment {
    environment.insert(pane_variables::PANE_ID.to_owned(), pane.to_owned());
    environment
}

/// A Ghostty pane's zsh in a tab, the user's `.zshrc` read on the way; its
/// socket is absent, so each report is tried and dropped.
pub(super) fn zsh_output(
    features: Option<&str>,
    input: &str,
    users_rc: Option<&str>,
) -> Option<String> {
    if !is_installed(ZSH) {
        return None;
    }
    let integration = Integration::new();
    if let Some(users_rc) = users_rc {
        integration.write_home_file(".zshrc", users_rc);
    }
    Some(integration.interactive_output(ZSH, zsh_tab_environment(&integration, features), input))
}

pub(super) fn zsh_tab_environment(
    integration: &Integration,
    features: Option<&str>,
) -> Environment {
    in_session(
        in_pane(
            with_features(integration.environment(Terminal::Ghostty), features),
            "zsh-output",
        ),
        &integration.home().join("no-socket"),
    )
}

/// A tab's worktree and socket, which answers only where the test listens.
pub(super) fn in_session(mut environment: Environment, socket: &Path) -> Environment {
    environment.insert(WORKTREE_PATH_VARIABLE.to_owned(), "/w".to_owned());
    environment.insert(
        pane_variables::SOCKET.to_owned(),
        socket.display().to_string(),
    );
    environment
}

/// A Ghostty pane's bash in a tab, the user's `.bashrc` read on the way.
pub(super) fn bash_output(
    bash: &str,
    features: Option<&str>,
    input: &str,
    users_rc: &str,
) -> String {
    let integration = Integration::new();
    integration.write_home_file(".bashrc", users_rc);
    let mut environment = in_pane(
        with_features(integration.environment(Terminal::Ghostty), features),
        "bash-output",
    );
    environment.insert(WORKTREE_PATH_VARIABLE.to_owned(), "/w".to_owned());
    integration.interactive_output(bash, environment, input)
}

/// fish, the user's `config.fish` read on the way.
pub(super) fn fish_output(
    fish: &str,
    terminal: Terminal,
    features: Option<&str>,
    input: &str,
    users_config: &str,
) -> String {
    let integration = Integration::new();
    integration.write_home_file(".config/fish/config.fish", users_config);
    let environment = with_features(integration.environment(terminal), features);
    integration.interactive_output(fish, environment, input)
}

/// zle loads with a terminal, which a piped shell has none of, so its
/// modules are loaded by hand before the generated `.zshrc` is read.
pub(super) fn zle_output(features: &str, after: &str, before: &str) -> Option<String> {
    if !is_installed(ZSH) {
        return None;
    }
    let integration = Integration::new();
    let script = format!(
        "zmodload zsh/zle zsh/zleparameter\n{before}\nsource {}\n{after}\n",
        any_shell_quoted(&integration.zshrc().display().to_string())
    );
    let environment = with_features(integration.environment(Terminal::Ghostty), Some(features));
    Some(output(
        ZSH,
        &["-f", "-c", &script],
        &environment,
        "",
        Stderr::WithOutput,
    ))
}

/// The generated `.zshrc` read in a zsh on a terminal of its own, which
/// `script` gives it, past a first prompt, which a `-c` shell never shows.
pub(super) fn terminal_output(after: &str) -> Option<String> {
    if !is_installed(ZSH) || !is_installed(SCRIPT_PROGRAM) {
        return None;
    }
    let integration = Integration::new();
    let script = format!(
        "source {}\n_multishell_prompted=1\n{after}\n",
        any_shell_quoted(&integration.zshrc().display().to_string())
    );
    let environment = integration.environment(Terminal::Ghostty);
    let zsh_command = [ZSH, "-f", "-c", &script];
    let output_text = if cfg!(target_os = "linux") {
        let command = zsh_command.map(any_shell_quoted).join(" ");
        output(
            SCRIPT_PROGRAM,
            &["-q", "-e", "-c", &command, "/dev/null"],
            &environment,
            "",
            Stderr::WithOutput,
        )
    } else {
        let mut arguments = vec!["-q", "/dev/null"];
        arguments.extend(zsh_command);
        output(
            SCRIPT_PROGRAM,
            &arguments,
            &environment,
            "",
            Stderr::WithOutput,
        )
    };
    Some(output_text)
}
