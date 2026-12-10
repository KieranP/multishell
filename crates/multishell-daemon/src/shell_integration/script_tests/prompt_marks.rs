use multishell_test_support::detached::Stderr;
use multishell_test_support::shells::is_installed;

use super::harness::{
    ANY_COMMAND_END, DEFAULT_INPUT, INPUT_START, Integration, OUTPUT_START, PROMPT_START, Terminal,
    ZSH, bash_output, bashes, command_end, with_features, zsh_output, zsh_tab_environment,
};
use crate::shell_integration::NO_HELPER;

const MARKS: [&str; 3] = [PROMPT_START, INPUT_START, OUTPUT_START];

#[test]
fn a_real_zsh_writes_the_prompt_marks_under_ghostty_and_none_elsewhere() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let output = |terminal| {
        integration.interactive_output(ZSH, integration.environment(terminal), DEFAULT_INPUT)
    };
    let marked = output(Terminal::Ghostty);
    for mark in MARKS {
        assert!(marked.contains(mark), "{mark:?} in {marked:?}");
    }
    let plain = output(Terminal::NotGhostty);
    for mark in MARKS {
        assert!(!plain.contains(mark), "{mark:?} in {plain:?}");
    }
}

#[test]
fn a_real_bash_writes_every_mark_under_ghostty_and_none_elsewhere_with_no_tab_or_helper() {
    for bash in bashes() {
        let integration = Integration::with_helper(NO_HELPER);
        integration.write_home_file(".bashrc", "PS1='> '\n");
        let output = |terminal| {
            integration.interactive_output(bash, integration.environment(terminal), DEFAULT_INPUT)
        };
        let marked = output(Terminal::Ghostty);
        assert!(marked.contains(PROMPT_START), "{bash}: {marked:?}");
        assert!(
            marked.contains(&format!("> {INPUT_START}")),
            "{bash}: {marked:?}"
        );
        assert!(marked.contains(OUTPUT_START), "{bash}: {marked:?}");
        assert!(marked.contains(&command_end(0)), "{bash}: {marked:?}");
        let plain = output(Terminal::NotGhostty);
        for mark in MARKS.into_iter().chain([ANY_COMMAND_END]) {
            assert!(!plain.contains(mark), "{bash}: {mark:?} in {plain:?}");
        }
    }
}

#[test]
fn a_zsh_prompt_ending_in_a_percent_keeps_it_and_still_gets_the_input_mark() {
    let Some(output) = zsh_output(None, DEFAULT_INPUT, Some("PS1='ready%'\n")) else {
        return;
    };
    assert!(
        output.contains(&format!("ready%{INPUT_START}")),
        "{output:?}"
    );
    assert!(!output.contains("%{"), "{output:?}");
}

#[test]
fn a_zsh_prompt_hook_added_after_ours_still_gets_the_marks() {
    let users_rc = "PS1='> '\n\
        theme() { PS1='themed> ' }\n\
        late() { precmd_functions=(${precmd_functions:#late} theme) }\n\
        precmd_functions+=(late)\n";
    let Some(output) = zsh_output(None, "true\ntrue\ntrue\nexit\n", Some(users_rc)) else {
        return;
    };
    assert!(
        output.contains(&format!("{PROMPT_START}themed> {INPUT_START}")),
        "{output:?}"
    );
}

#[test]
fn a_users_ksh_arrays_keeps_every_zsh_prompt_hook_and_the_marks() {
    let users_rc = "setopt ksh_arrays\n\
        PS1='> '\n\
        mine() { print -r -- mine-ran }\n\
        precmd_functions+=(mine)\n";
    let Some(output) = zsh_output(None, "true\ntrue\nexit\n", Some(users_rc)) else {
        return;
    };
    assert!(output.contains(&format!("{PROMPT_START}> ")), "{output:?}");
    assert!(output.matches("mine-ran").count() >= 2, "{output:?}");
}

#[test]
fn a_zsh_running_one_command_writes_no_escape_into_its_output() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let environment = with_features(
        integration.environment(Terminal::Ghostty),
        Some("cursor:blink,title"),
    );
    let output = integration.shell_output(
        ZSH,
        &["-l", "-i", "-c", "cd /tmp; echo starting"],
        environment,
        "",
        Stderr::WithOutput,
    );
    assert!(output.contains("starting"), "{output:?}");
    assert!(!output.contains('\x1b'), "{output:?}");
}

#[test]
fn a_script_run_in_an_interactive_zsh_carries_no_escapes() {
    if !is_installed(ZSH) {
        return;
    }
    let integration = Integration::new();
    let input = "true\nprint -r done\n";
    integration.write_home_file("script.zsh", input);
    let script = integration.home().join("script.zsh").display().to_string();
    let output = integration.shell_output(
        ZSH,
        &["-i", &script],
        zsh_tab_environment(&integration, Some("cursor,title")),
        input,
        Stderr::WithOutput,
    );
    assert!(output.contains("done"), "{output:?}");
    assert!(!output.contains('\x1b'), "{output:?}");
}

#[test]
fn the_users_own_prompt_command_entries_keep_their_place_between_ours() {
    for bash in bashes() {
        let output = bash_output(
            bash,
            None,
            "declare -p PROMPT_COMMAND\nexit\n",
            "PROMPT_COMMAND=(theirs_first theirs_second)\n",
        );
        let declared = output
            .find("declare -a PROMPT_COMMAND=")
            .unwrap_or_else(|| panic!("{bash}: {output:?}"));
        let listing = &output[declared..];
        let order = [
            "_multishell_precmd",
            "theirs_first",
            "_multishell_prompt_marks",
            "_multishell_arm",
        ];
        let places: Vec<usize> = order.iter().filter_map(|it| listing.find(it)).collect();
        assert_eq!(places.len(), order.len(), "{bash}: {listing:?}");
        assert!(places.is_sorted(), "{bash}: {listing:?}");
        assert!(listing.contains("theirs_second"), "{bash}: {listing:?}");
    }
}

#[test]
fn an_array_prompt_command_still_runs_our_hooks_on_a_bash_that_runs_only_its_first_element() {
    for bash in bashes() {
        let output = bash_output(
            bash,
            None,
            DEFAULT_INPUT,
            "PS1='> '\nPROMPT_COMMAND=(theirs_first theirs_second)\n",
        );
        assert!(output.contains(PROMPT_START), "{bash}: {output:?}");
        assert!(
            output.contains(&format!("> {INPUT_START}")),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn a_bash_prompt_ending_in_a_backslash_keeps_it_and_still_gets_the_input_mark() {
    for bash in bashes() {
        let output = bash_output(bash, None, DEFAULT_INPUT, "PS1='ready\\'\n");
        assert!(
            output.contains(&format!("ready\\{INPUT_START}")),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn a_bash_block_redirected_to_a_file_gets_no_mark_in_it() {
    let input = "{ echo hi; } > ~/out.txt; printf '<%s>' \"$(cat ~/out.txt)\"\nexit\n";
    for bash in bashes() {
        let output = bash_output(bash, None, input, "");
        assert!(output.contains("hi>"), "{bash}: {output:?}");
        assert!(
            !output.contains(&format!("<{OUTPUT_START}")),
            "{bash}: {output:?}"
        );
        assert!(output.contains(OUTPUT_START), "{bash}: {output:?}");
    }
}

#[test]
fn a_real_zsh_and_bash_tell_the_terminal_a_command_ended_and_with_what_status() {
    let input = "false\ntrue\nexit\n";
    let mut outputs: Vec<String> = zsh_output(None, input, None).into_iter().collect();
    outputs.extend(
        bashes()
            .into_iter()
            .map(|bash| bash_output(bash, None, input, "PS1='> '\n")),
    );
    for output in outputs {
        assert!(output.contains(&command_end(1)), "{output:?}");
        assert!(output.contains(&command_end(0)), "{output:?}");
    }
}

#[test]
fn a_prompt_with_no_command_before_it_reports_no_end() {
    let input = "\nexit\n";
    let mut outputs: Vec<String> = zsh_output(None, input, None).into_iter().collect();
    outputs.extend(
        bashes()
            .into_iter()
            .map(|bash| bash_output(bash, None, input, "PS1='> '\n")),
    );
    for output in outputs {
        assert!(output.contains(INPUT_START), "{output:?}");
        assert!(!output.contains(ANY_COMMAND_END), "{output:?}");
    }
}
