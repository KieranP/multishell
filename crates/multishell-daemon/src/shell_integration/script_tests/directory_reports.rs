use super::harness::{
    DIRECTORY_REPORT_START, INPUT_START, UNKNOWN_DIRECTORY, bash_output, bashes, terminal_output,
    zsh_output,
};

/// `/etc/bashrc`'s PS1 holds the host name, which on a CI runner fills 80
/// columns, and readline then drops the input mark on its end.
const SHORT_PROMPT: &str = "PS1='> '\n";

fn started_in() -> String {
    std::env::current_dir().unwrap().display().to_string()
}

fn bash_directory_output(bash: &str, input: &str) -> String {
    bash_output(bash, None, input, SHORT_PROMPT)
}

#[test]
fn each_zsh_prompt_reports_the_directory_it_starts_in() {
    let Some(output) = zsh_output(None, "exit\n", None) else {
        return;
    };
    assert!(output.contains(DIRECTORY_REPORT_START), "{output:?}");
    assert!(
        output.contains(&format!("{}\x07", started_in())),
        "{output:?}"
    );
}

#[test]
fn a_zsh_directory_change_is_reported_before_the_rest_of_the_line_runs() {
    let Some(output) = zsh_output(None, "cd /usr && print -n '|'\nexit\n", None) else {
        return;
    };
    assert!(output.contains("/usr\x07|"), "{output:?}");
}

#[test]
fn a_zsh_directory_is_reported_as_it_is_without_encoding() {
    let input = "mkdir -p \"$HOME/a b%é\" && cd \"$HOME/a b%é\"\nexit\n";
    let Some(output) = zsh_output(None, input, None) else {
        return;
    };
    assert!(output.contains("/a b%é\x07"), "{output:?}");
}

#[test]
fn a_zsh_directory_with_a_control_character_is_reported_as_unknown() {
    let input = "mkdir -p \"$HOME/x\ty\" && cd \"$HOME/x\ty\" && print -rn -- \"<$PWD>\"\nexit\n";
    let Some(output) = zsh_output(None, input, None) else {
        return;
    };
    assert!(output.contains("x\ty>"), "{output:?}");
    assert!(output.contains(DIRECTORY_REPORT_START), "{output:?}");
    assert!(!output.contains("x\ty\x07"), "{output:?}");
    assert!(output.contains(UNKNOWN_DIRECTORY), "{output:?}");
}

#[test]
fn a_zsh_cd_inside_a_command_substitution_reports_nothing_into_it() {
    let input = "x=$(cd /usr; pwd); print -rn -- \"<$x>\"\nexit\n";
    let Some(output) = zsh_output(None, input, None) else {
        return;
    };
    assert!(output.contains("</usr>"), "{output:?}");
}

#[test]
fn a_zsh_cd_under_a_redirect_reports_to_the_terminal_not_the_file() {
    let Some(output) =
        terminal_output("{ cd /usr; print hi; } > ~/out.txt; print -rn -- \"<$(<~/out.txt)>\"")
    else {
        return;
    };
    assert!(output.contains("<hi>"), "{output:?}");
    assert!(output.contains(DIRECTORY_REPORT_START), "{output:?}");
}

#[test]
fn each_bash_prompt_reports_the_directory_it_starts_in() {
    for bash in bashes() {
        let output = bash_directory_output(bash, "exit\n");
        assert!(
            output.contains(DIRECTORY_REPORT_START),
            "{bash}: {output:?}"
        );
        assert!(
            output.contains(&format!("{}\x07", started_in())),
            "{bash}: {output:?}"
        );
    }
}

#[test]
fn a_bash_directory_change_is_reported_before_the_rest_of_the_line_runs() {
    for bash in bashes() {
        let output = bash_directory_output(bash, "cd /usr && printf '|'\nexit\n");
        assert!(output.contains("/usr\x07|"), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_directory_is_reported_as_it_is_without_encoding() {
    let accented = "\"$HOME/a b%\"$'\\303\\251'";
    let input = format!("mkdir -p {accented} && cd {accented}\nexit\n");
    for bash in bashes() {
        let output = bash_directory_output(bash, &input);
        assert!(output.contains("/a b%é\x07"), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_directory_with_a_control_character_is_reported_as_unknown() {
    let tabbed = "\"$HOME/x\"$'\\t'\"y\"";
    let input = format!("mkdir -p {tabbed} && cd {tabbed} && printf '<%s>' \"$PWD\"\nexit\n");
    for bash in bashes() {
        let output = bash_directory_output(bash, &input);
        assert!(output.contains("x\ty>"), "{bash}: {output:?}");
        assert!(!output.contains("x\ty\x07"), "{bash}: {output:?}");
        assert!(output.contains(UNKNOWN_DIRECTORY), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_cd_inside_a_command_substitution_reports_nothing_into_it() {
    let input = "x=$(cd /usr; pwd); printf '<%s>' \"$x\"\nexit\n";
    for bash in bashes() {
        let output = bash_directory_output(bash, input);
        assert!(output.contains("/usr>"), "{bash}: {output:?}");
        assert!(!output.contains("/usr\x07/usr>"), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_cd_under_a_redirect_reports_to_the_terminal_not_the_file() {
    let input = "{ cd /usr; echo hi; } > ~/out.txt; printf '<%s>' \"$(cat ~/out.txt)\"\nexit\n";
    for bash in bashes() {
        let output = bash_directory_output(bash, input);
        assert!(output.contains("hi>"), "{bash}: {output:?}");
        assert!(
            !output.contains(&format!("<{DIRECTORY_REPORT_START}")),
            "{bash}: {output:?}"
        );
        assert!(output.contains("/usr\x07"), "{bash}: {output:?}");
    }
}

#[test]
fn bashs_only_directory_report_before_its_first_input_is_its_first_prompts() {
    for bash in bashes() {
        let output = bash_directory_output(bash, "exit\n");
        let first_input = output
            .find(INPUT_START)
            .unwrap_or_else(|| panic!("{bash}: {output:?}"));
        let reports = output[..first_input]
            .matches(DIRECTORY_REPORT_START)
            .count();
        assert_eq!(reports, 1, "{bash}: {output:?}");
    }
}
