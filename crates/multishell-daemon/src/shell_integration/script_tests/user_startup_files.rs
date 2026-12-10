use std::path::Path;

use multishell_test_support::detached::Stderr;
use multishell_test_support::scratch::scratch_dir;
use multishell_test_support::shells::is_installed;

use super::harness::{DEFAULT_INPUT, Integration, PROMPT_START, Terminal, ZSH, bashes, in_pane};
use crate::shell_integration::scripts::USER_ZDOTDIR_VARIABLE;

#[test]
fn a_tabs_bash_logs_out_as_a_login_shell_would() {
    for bash in bashes() {
        let integration = Integration::new();
        integration.write_home_file(".bashrc", "PS1='> '\n");
        integration.write_home_file(".bash_logout", "echo LOGGED-OUT-$((1+1))\n");
        let output = integration.interactive_output(
            bash,
            integration.environment(Terminal::NotGhostty),
            "logout\n",
        );
        assert!(!output.contains("not login shell"), "{bash}: {output:?}");
        assert!(output.contains("LOGGED-OUT-2"), "{bash}: {output:?}");
    }
}

#[test]
fn a_tabs_bash_hung_up_over_a_foreground_command_hangs_it_up_at_once() {
    let foreground = "sh -c 'trap \"echo GOT-HUP; exit 0\" HUP; sleep 20 >/dev/null 2>&1 & wait'";
    let input = format!("(sleep 1; kill -HUP $$) & {foreground}\n");
    for bash in bashes() {
        let integration = Integration::new();
        integration.write_home_file(".bashrc", "PS1='> '\n");
        let output = integration.interactive_output(
            bash,
            integration.environment(Terminal::NotGhostty),
            &input,
        );
        assert!(output.contains("GOT-HUP"), "{bash}: {output:?}");
    }
}

#[test]
fn a_real_bash_keeps_what_the_users_own_startup_files_set_up() {
    let input = "echo \"COUNT=$(printf %s \"$MARKER_PATH\" | tr ':' '\\n' | grep -c '^/opt/marker$')\"\nexit\n";
    for bash in bashes() {
        let integration = Integration::new();
        // A trailing `;` composed to `;;`, which bash refuses, and a bare
        // `trap ... DEBUG` replaced theirs: Atuin and bash-preexec go silent.
        integration.write_home_file(
            ".bashrc",
            "PS1='> '\n\
             MARKER_PATH=\"/opt/marker:$MARKER_PATH\"\n\
             theirs() { echo \"[theirs]\"; }\n\
             trap 'theirs' DEBUG\n\
             PROMPT_COMMAND='history -a;'\n",
        );
        integration.write_home_file(".bash_profile", "[ -f ~/.bashrc ] && . ~/.bashrc\n");
        let environment = in_pane(integration.environment(Terminal::Ghostty), "user-files");
        let output = integration.interactive_output(bash, environment, input);
        assert!(!output.contains("syntax error"), "{bash}: {output:?}");
        assert!(output.contains("[theirs]"), "{bash}: {output:?}");
        assert!(output.contains("COUNT=1"), "{bash}: {output:?}");
        assert!(output.contains(PROMPT_START), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_started_inside_a_pane_inherits_none_of_our_prompt_hooks() {
    let input = "/bin/bash -c 'printf \"CHILD[%s]\\\\n\" \"${PROMPT_COMMAND-}\"'\nexit\n";
    for bash in bashes() {
        let integration = Integration::new();
        integration.write_home_file(".bashrc", "export PROMPT_COMMAND='history -a'\n");
        let environment = in_pane(
            integration.environment(Terminal::Ghostty),
            "exported-prompt-command",
        );
        let output = integration.interactive_output(bash, environment, input);
        assert!(output.contains("CHILD["), "{bash}: {output:?}");
        assert!(!output.contains("CHILD[_multishell"), "{bash}: {output:?}");
    }
}

#[test]
fn a_shell_run_with_nounset_is_not_tripped_by_the_terminal_it_is_not_in() {
    if is_installed(ZSH) {
        let integration = Integration::new();
        integration.write_home_file(".zshrc", "setopt nounset\n");
        let output = integration.interactive_output(
            ZSH,
            integration.environment(Terminal::NotGhostty),
            DEFAULT_INPUT,
        );
        assert!(!output.contains("parameter not set"), "{output:?}");
    }
    // Printed by the hooks' own name, so the echoed line cannot stand in for
    // the answer.
    let input = "declare -F _multishell_precmd >/dev/null && printf 'HOOKS%s\\n' OK\nexit\n";
    for bash in bashes() {
        let integration = Integration::new();
        integration.write_home_file(".bashrc", "set -u\n");
        let environment = in_pane(integration.environment(Terminal::NotGhostty), "nounset");
        let output = integration.interactive_output(bash, environment, input);
        assert!(!output.contains("unbound variable"), "{bash}: {output:?}");
        assert!(output.contains("HOOKSOK"), "{bash}: {output:?}");
    }
}

#[test]
fn a_readonly_prompt_command_is_complained_of_once_at_most() {
    for bash in bashes() {
        let integration = Integration::new();
        integration.write_home_file(
            ".profile",
            "PS1='> '\nreadonly PROMPT_COMMAND='history -a'\n",
        );
        let environment = in_pane(
            integration.environment(Terminal::NotGhostty),
            "readonly-prompt-command",
        );
        let output = integration.interactive_output(bash, environment, "true\ntrue\nexit\n");
        assert!(
            output.matches("readonly variable").count() <= 1,
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn zsh_integration_follows_a_zdotdir_set_by_the_users_zprofile() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    integration.write_home_file(".zprofile", "export ZDOTDIR=\"$HOME/.config/zsh\"\n");
    integration.write_home_file(
        ".config/zsh/.zshrc",
        "export MULTISHELL_USER_RC_LOADED=relocated\n",
    );
    let output = integration.shell_output(
        ZSH,
        &[
            "-l",
            "-i",
            "-c",
            "printf '%s|%s' \"$MULTISHELL_USER_RC_LOADED\" \"$ZDOTDIR\"",
        ],
        integration.environment(Terminal::NotGhostty),
        "",
        Stderr::Discarded,
    );
    let relocated = integration.home().join(".config/zsh").display().to_string();
    assert_eq!(output, format!("relocated|{relocated}"));
}

#[test]
fn a_tabs_zsh_reads_the_zshrc_in_the_users_zdotdir_and_hands_that_zdotdir_back() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let own = scratch_dir("user-zdotdir");
    std::fs::write(
        own.path().join(".zshrc"),
        "export MULTISHELL_USER_RC_LOADED=yes\n",
    )
    .unwrap();
    let mut environment = in_pane(integration.environment(Terminal::NotGhostty), "user-rc");
    environment.insert(
        USER_ZDOTDIR_VARIABLE.to_owned(),
        own.path().display().to_string(),
    );
    let output = integration.shell_output(
        ZSH,
        &[
            "-i",
            "-c",
            "printf 'loaded=%s zdotdir=%s' \"$MULTISHELL_USER_RC_LOADED\" \"$ZDOTDIR\"",
        ],
        environment,
        "",
        Stderr::Discarded,
    );
    assert_eq!(
        output,
        format!("loaded=yes zdotdir={}", own.path().display())
    );
}

fn zsh_history_file(integration: &Integration, user_zdotdir: Option<&Path>) -> String {
    let mut environment = integration.environment(Terminal::NotGhostty);
    if let Some(user_zdotdir) = user_zdotdir {
        environment.insert(
            USER_ZDOTDIR_VARIABLE.to_owned(),
            user_zdotdir.display().to_string(),
        );
    }
    let output = integration.shell_output(
        ZSH,
        &["-l", "-i", "-c", "print -r -- \"$HISTFILE\""],
        environment,
        "",
        Stderr::Discarded,
    );
    output.trim_end_matches('\n').to_owned()
}

#[test]
fn a_tabs_zsh_history_goes_where_the_users_own_shell_would_put_it() {
    if !is_installed(ZSH) {
        return;
    }
    let system_rc_sets_history =
        std::fs::read_to_string("/etc/zshrc").is_ok_and(|text| text.contains("HISTFILE="));

    let plain = Integration::new();
    let plain_file = zsh_history_file(&plain, None);
    let ours = plain.files().zsh_directory().display().to_string();
    assert!(!plain_file.starts_with(&ours), "{plain_file}");
    if system_rc_sets_history {
        assert_eq!(
            plain_file,
            plain.home().join(".zsh_history").display().to_string()
        );
    }

    let relocated = Integration::new();
    let own = scratch_dir("zdot");
    let relocated_file = zsh_history_file(&relocated, Some(own.path()));
    if system_rc_sets_history {
        assert_eq!(
            relocated_file,
            own.path().join(".zsh_history").display().to_string()
        );
    }

    let chosen = Integration::new();
    let chosen_path = chosen.home().join("chosen-history").display().to_string();
    chosen.write_home_file(".zshrc", &format!("HISTFILE='{chosen_path}'\n"));
    assert_eq!(zsh_history_file(&chosen, None), chosen_path);
}
