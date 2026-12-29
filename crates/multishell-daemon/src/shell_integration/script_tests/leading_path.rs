//! macOS's login profiles run `path_helper`, which puts `/etc/paths` ahead of
//! the PATH a pane was given; the users' files here stand in for it.

use multishell_core::integrations::pane_variables;
use multishell_test_support::detached::Stderr;
use multishell_test_support::shells::{fish, is_installed};

use super::harness::{Environment, Integration, Terminal, ZSH, bashes};

const LEAD: &str = "/lead/helper:/lead/app";

fn with_leading_path(mut environment: Environment) -> Environment {
    environment.insert("PATH".to_owned(), format!("{LEAD}:/usr/bin:/bin"));
    environment.insert(pane_variables::LEADING_PATH.to_owned(), LEAD.to_owned());
    environment
}

/// An interactive shell may draw the line typed again after its output, so what is typed
/// spells `PATH=` in two parts.
fn printed_path(output: &str) -> &str {
    let (_, printed) = output
        .rsplit_once("PATH=")
        .unwrap_or_else(|| panic!("no PATH printed: {output:?}"));
    printed.lines().next().unwrap_or_default()
}

fn assert_leads_once(path: &str) {
    assert!(path.starts_with(&format!("{LEAD}:/opt/first:")), "{path}");
    assert_eq!(path.matches("/lead/helper").count(), 1, "{path}");
}

#[test]
fn zsh_puts_the_apps_entries_back_in_front_of_what_a_login_profile_added() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    integration.write_home_file(".zprofile", "export PATH=\"/opt/first:$PATH\"\n");
    let output = integration.shell_output(
        ZSH,
        &["-l", "-i", "-c", "print -r -- \"PATH=$PATH\""],
        with_leading_path(integration.environment(Terminal::Ghostty)),
        "",
        Stderr::Discarded,
    );
    assert_leads_once(printed_path(&output));
}

#[test]
fn bash_puts_the_apps_entries_back_in_front_of_what_a_login_profile_added() {
    for bash in bashes() {
        let integration = Integration::new();
        let prompt_past_the_width = "p".repeat(80);
        integration.write_home_file(
            ".bash_profile",
            &format!("set -u\nPATH=\"/opt/first:$PATH\"\nPS1='{prompt_past_the_width}$ '\n"),
        );
        let output = integration.interactive_output(
            bash,
            with_leading_path(integration.environment(Terminal::Ghostty)),
            "printf 'PA''TH=%s\\n' \"$PATH\"\nexit\n",
        );
        assert_leads_once(printed_path(&output));
    }
}

#[test]
fn fish_puts_the_apps_entries_back_in_front_of_what_its_config_added() {
    let Some(fish) = fish() else {
        return;
    };
    let integration = Integration::new();
    integration.write_home_file(
        ".config/fish/config.fish",
        "set -gx PATH /opt/first $PATH\n",
    );
    let output = integration.interactive_output(
        fish,
        with_leading_path(integration.environment(Terminal::Ghostty)),
        "echo PA''TH=(string join : $PATH)\nexit\n",
    );
    assert_leads_once(printed_path(&output));
}
