use multishell_test_support::shells::{fish, is_installed};

use super::harness::{Terminal, bash_output, bashes, fish_output, zsh_output};

/// Stand-ins on PATH that print the name they ran as, TERM and their arguments.
const RECORDING_COMMANDS: &str = r#"mkdir -p ~/bin
for name in sudo ssh; do
  printf '#!/bin/sh\necho "${0##*/} TERM=$TERM $*"\n' > ~/bin/$name
  chmod +x ~/bin/$name
done
PATH=~/bin:$PATH
export TERMINFO=/bundle/terminfo
"#;

const RECORDING_COMMANDS_FOR_FISH: &str = r#"mkdir -p ~/bin
for name in sudo ssh
  printf '#!/bin/sh\necho "${0##*/} TERM=$TERM $*"\n' > ~/bin/$name
  chmod +x ~/bin/$name
end
set -gx PATH ~/bin $PATH
set -gx TERMINFO /bundle/terminfo
"#;

const SSH_ENV: &str =
    "ssh TERM=xterm-256color -o SendEnv COLORTERM TERM_PROGRAM TERM_PROGRAM_VERSION host";
const SUDO: &str = "sudo vim\nexit\n";
const SUDOEDIT: &str = "sudo -u root -e notes\nexit\n";
const SUDOEDIT_IN_BUNDLES: &str = "sudo -ke notes\nsudo -nu www -e notes\nexit\n";
const SUDO_WITH_AN_E_OF_ITS_OWN: &str = "sudo less -e log\nexit\n";
const SSH: &str = "ssh host\nexit\n";

fn zsh_wrapped(features: &str, input: &str, users_rc_after: &str) -> Option<String> {
    zsh_output(
        Some(features),
        input,
        Some(&format!("{RECORDING_COMMANDS}{users_rc_after}")),
    )
}

fn each_bash_wrapped(
    features: &str,
    input: &str,
    users_rc_after: &str,
) -> Vec<(&'static str, String)> {
    bashes()
        .into_iter()
        .map(|bash| {
            let users_rc = format!("{RECORDING_COMMANDS}{users_rc_after}");
            (bash, bash_output(bash, Some(features), input, &users_rc))
        })
        .collect()
}

fn fish_wrapped(
    terminal: Terminal,
    features: &str,
    input: &str,
    users_config_after: &str,
) -> Option<String> {
    let users_config = format!("{RECORDING_COMMANDS_FOR_FISH}{users_config_after}");
    fish().map(|fish| fish_output(fish, terminal, Some(features), input, &users_config))
}

#[test]
fn zsh_sudo_carries_the_bundled_terminfo_where_the_users_features_ask() {
    let Some(output) = zsh_wrapped("sudo", SUDO, "") else {
        return;
    };
    assert!(output.contains("sudo TERM="), "{output:?}");
    assert!(
        output.contains(" --preserve-env=TERMINFO vim"),
        "{output:?}"
    );
}

#[test]
fn zsh_wrappers_work_under_a_users_strictest_options() {
    let Some(output) = zsh_wrapped(
        "sudo,ssh-env",
        "sudo vim\nssh host\nexit\n",
        "\nsetopt err_exit no_unset ksh_arrays\n",
    ) else {
        return;
    };
    assert!(output.contains("--preserve-env=TERMINFO vim"), "{output:?}");
    assert!(
        output.contains("SendEnv COLORTERM TERM_PROGRAM TERM_PROGRAM_VERSION host"),
        "{output:?}"
    );
}

#[test]
fn zsh_sudoedit_is_passed_on_as_typed() {
    let Some(output) = zsh_wrapped("sudo", SUDOEDIT, "") else {
        return;
    };
    assert!(output.contains(" -u root -e notes"), "{output:?}");
    assert!(!output.contains("--preserve-env"), "{output:?}");
}

#[test]
fn zsh_sudoedit_in_a_bundle_of_flags_is_passed_on_as_typed() {
    let Some(output) = zsh_wrapped("sudo", SUDOEDIT_IN_BUNDLES, "") else {
        return;
    };
    assert!(output.contains(" -ke notes"), "{output:?}");
    assert!(output.contains(" -nu www -e notes"), "{output:?}");
    assert!(!output.contains("--preserve-env"), "{output:?}");
}

#[test]
fn zsh_sudo_is_left_alone_where_the_users_features_leave_it_out() {
    let Some(output) = zsh_wrapped("title", SUDO, "") else {
        return;
    };
    assert!(output.contains("sudo TERM=dumb vim"), "{output:?}");
}

#[test]
fn zsh_keeps_a_users_own_sudo_function() {
    let Some(output) = zsh_wrapped("sudo", SUDO, "\nfunction sudo { echo users-own-sudo }\n")
    else {
        return;
    };
    assert!(output.contains("users-own-sudo"), "{output:?}");
}

#[test]
fn zsh_ssh_env_sends_a_term_every_host_knows_and_the_terminals_colour_and_name() {
    let Some(output) = zsh_wrapped("ssh-env", SSH, "") else {
        return;
    };
    assert!(output.contains(SSH_ENV), "{output:?}");
}

#[test]
fn zsh_ssh_env_keeps_the_set_env_of_the_users_ssh_config() {
    if !is_installed("/usr/bin/ssh") {
        return;
    }
    let real_ssh_printing_its_config = "printf 'Host host\\n  SetEnv LANG=en_GB.UTF-8\\n' > ~/ssh_config\n\
        printf '#!/bin/sh\\nexec /usr/bin/ssh -F ~/ssh_config -G \"$@\"\\n' > ~/bin/ssh\n";
    let Some(output) = zsh_wrapped("ssh-env", SSH, real_ssh_printing_its_config) else {
        return;
    };
    assert!(output.contains("setenv LANG=en_GB.UTF-8"), "{output:?}");
}

#[test]
fn zsh_ssh_terminfo_sends_a_term_every_host_knows() {
    let Some(output) = zsh_wrapped("ssh-terminfo", SSH, "") else {
        return;
    };
    assert!(
        output.contains("ssh TERM=xterm-256color host"),
        "{output:?}"
    );
}

#[test]
fn zsh_ssh_is_left_alone_where_the_users_features_leave_it_out() {
    let Some(output) = zsh_wrapped("sudo", SSH, "") else {
        return;
    };
    assert!(output.contains("ssh TERM=dumb host"), "{output:?}");
}

#[test]
fn zsh_sudo_keeps_the_terminfo_for_a_command_with_an_e_option_of_its_own() {
    let Some(output) = zsh_wrapped("sudo", SUDO_WITH_AN_E_OF_ITS_OWN, "") else {
        return;
    };
    assert!(
        output.contains("--preserve-env=TERMINFO less -e log"),
        "{output:?}"
    );
}

#[test]
fn bash_sudo_carries_the_bundled_terminfo_where_the_users_features_ask() {
    for (bash, output) in each_bash_wrapped("sudo", SUDO, "") {
        assert!(output.contains("sudo TERM="), "{bash}: {output:?}");
        assert!(
            output.contains(" --preserve-env=TERMINFO vim"),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn bash_wrappers_work_under_nounset() {
    for (bash, output) in each_bash_wrapped(
        "sudo,ssh-terminfo",
        "sudo vim\nssh host\nexit\n",
        "set -u\n",
    ) {
        assert!(
            output.contains("--preserve-env=TERMINFO vim"),
            "{bash}: {output:?}"
        );
        assert!(
            output.contains("ssh TERM=xterm-256color host"),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn bash_sudoedit_is_passed_on_as_typed() {
    for (bash, output) in each_bash_wrapped("sudo", SUDOEDIT, "") {
        assert!(output.contains(" -u root -e notes"), "{bash}: {output:?}");
        assert!(!output.contains("--preserve-env"), "{bash}: {output:?}");
    }
}

#[test]
fn bash_sudoedit_in_a_bundle_of_flags_is_passed_on_as_typed() {
    for (bash, output) in each_bash_wrapped("sudo", SUDOEDIT_IN_BUNDLES, "") {
        assert!(output.contains(" -ke notes"), "{bash}: {output:?}");
        assert!(output.contains(" -nu www -e notes"), "{bash}: {output:?}");
        assert!(!output.contains("--preserve-env"), "{bash}: {output:?}");
    }
}

#[test]
fn bash_sudo_is_left_alone_where_the_users_features_leave_it_out() {
    for (bash, output) in each_bash_wrapped("title", SUDO, "") {
        assert!(output.contains("sudo TERM=dumb vim"), "{bash}: {output:?}");
    }
}

#[test]
fn bash_keeps_a_users_own_sudo_function() {
    for (bash, output) in each_bash_wrapped("sudo", SUDO, "sudo() { echo users-own-sudo; }\n") {
        assert!(output.contains("users-own-sudo"), "{bash}: {output:?}");
    }
}

#[test]
fn bash_wraps_sudo_under_a_users_sudo_alias() {
    for (bash, output) in each_bash_wrapped("sudo", SUDO, "alias sudo='sudo '\n") {
        assert!(
            output.contains("--preserve-env=TERMINFO vim"),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn bash_ssh_env_sends_a_term_every_host_knows_and_the_terminals_colour_and_name() {
    for (bash, output) in each_bash_wrapped("ssh-env", SSH, "") {
        assert!(output.contains(SSH_ENV), "{bash}: {output:?}");
    }
}

#[test]
fn bash_ssh_is_left_alone_where_the_users_features_leave_it_out() {
    for (bash, output) in each_bash_wrapped("sudo", SSH, "") {
        assert!(output.contains("ssh TERM=dumb host"), "{bash}: {output:?}");
    }
}

#[test]
fn bash_sudo_keeps_the_terminfo_for_a_command_with_an_e_option_of_its_own() {
    for (bash, output) in each_bash_wrapped("sudo", SUDO_WITH_AN_E_OF_ITS_OWN, "") {
        assert!(
            output.contains("--preserve-env=TERMINFO less -e log"),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn fish_sudo_carries_the_bundled_terminfo_where_the_users_features_ask() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "sudo", SUDO, "") else {
        return;
    };
    assert!(
        output.contains("sudo TERM=dumb --preserve-env=TERMINFO vim"),
        "{output:?}"
    );
}

#[test]
fn fish_sudoedit_is_passed_on_as_typed() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "sudo", SUDOEDIT, "") else {
        return;
    };
    assert!(output.contains(" -u root -e notes"), "{output:?}");
    assert!(!output.contains("--preserve-env"), "{output:?}");
}

#[test]
fn fish_sudoedit_in_a_bundle_of_flags_is_passed_on_as_typed() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "sudo", SUDOEDIT_IN_BUNDLES, "") else {
        return;
    };
    assert!(output.contains(" -ke notes"), "{output:?}");
    assert!(output.contains(" -nu www -e notes"), "{output:?}");
    assert!(!output.contains("--preserve-env"), "{output:?}");
}

#[test]
fn fish_sudo_keeps_the_terminfo_for_a_command_with_an_e_option_of_its_own() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "sudo", SUDO_WITH_AN_E_OF_ITS_OWN, "")
    else {
        return;
    };
    assert!(
        output.contains("--preserve-env=TERMINFO less -e log"),
        "{output:?}"
    );
}

#[test]
fn fish_sudo_is_left_alone_where_the_users_features_leave_it_out() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "title", SUDO, "") else {
        return;
    };
    assert!(output.contains("sudo TERM=dumb vim"), "{output:?}");
}

#[test]
fn fish_keeps_a_users_own_sudo_function() {
    let Some(output) = fish_wrapped(
        Terminal::Ghostty,
        "sudo",
        SUDO,
        "function sudo; echo users-own-sudo; end\n",
    ) else {
        return;
    };
    assert!(output.contains("users-own-sudo"), "{output:?}");
}

#[test]
fn fish_keeps_a_users_sudo_function_file_it_has_not_loaded_yet() {
    let function_file = "mkdir -p ~/.config/fish/functions\n\
        echo 'function sudo; echo users-own-sudo; end' > ~/.config/fish/functions/sudo.fish\n";
    let Some(output) = fish_wrapped(Terminal::Ghostty, "sudo", SUDO, function_file) else {
        return;
    };
    assert!(output.contains("users-own-sudo"), "{output:?}");
}

#[test]
fn fish_ssh_env_sends_a_term_every_host_knows_and_the_terminals_colour_and_name() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "ssh-env", SSH, "") else {
        return;
    };
    assert!(output.contains(SSH_ENV), "{output:?}");
}

#[test]
fn fish_ssh_terminfo_sends_a_term_every_host_knows() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "ssh-terminfo", SSH, "") else {
        return;
    };
    assert!(
        output.contains("ssh TERM=xterm-256color host"),
        "{output:?}"
    );
}

#[test]
fn fish_ssh_is_left_alone_where_the_users_features_leave_it_out() {
    let Some(output) = fish_wrapped(Terminal::Ghostty, "sudo", SSH, "") else {
        return;
    };
    assert!(output.contains("ssh TERM=dumb host"), "{output:?}");
}

#[test]
fn fish_outside_ghostty_wraps_nothing() {
    let Some(output) = fish_wrapped(
        Terminal::NotGhostty,
        "sudo,ssh-env",
        "sudo vim\nssh host\nexit\n",
        "",
    ) else {
        return;
    };
    assert!(output.contains("sudo TERM=dumb vim"), "{output:?}");
    assert!(output.contains("ssh TERM=dumb host"), "{output:?}");
}
