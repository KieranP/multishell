use super::harness::{
    ANY_TITLE, DEFAULT_INPUT, bash_output, bashes, cursor_shape, title, zsh_output,
};

const DEEP_DIRECTORY: &str = "mkdir -p ~/a/b/c/d/e && cd ~/a/b/c/d/e\nexit\n";

#[test]
fn a_real_zsh_titles_the_pane_with_its_directory_and_then_the_command() {
    let Some(output) = zsh_output(Some("title"), "cd\necho hi\nexit\n", None) else {
        return;
    };
    assert!(output.contains(&title("~")), "{output:?}");
    assert!(output.contains(&title("echo hi")), "{output:?}");
}

#[test]
fn a_deep_zsh_directory_is_titled_by_its_last_three_parts() {
    let Some(output) = zsh_output(Some("title"), DEEP_DIRECTORY, None) else {
        return;
    };
    assert!(output.contains(&title("…/c/d/e")), "{output:?}");
}

#[test]
fn a_zsh_title_is_left_alone_when_the_users_features_leave_it_out() {
    let Some(output) = zsh_output(Some("cursor"), DEFAULT_INPUT, None) else {
        return;
    };
    assert!(output.contains(&cursor_shape(5)), "{output:?}");
    assert!(!output.contains(ANY_TITLE), "{output:?}");
}

#[test]
fn a_real_bash_titles_the_pane_with_its_directory() {
    for bash in bashes() {
        let output = bash_output(bash, Some("title"), "cd\nexit\n", "");
        assert!(output.contains(&title("~")), "{bash}: {output:?}");
    }
}

#[test]
fn a_deep_bash_directory_is_titled_by_its_last_three_parts() {
    for bash in bashes() {
        let output = bash_output(bash, Some("title"), DEEP_DIRECTORY, "");
        assert!(output.contains(&title("…/c/d/e")), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_title_is_left_alone_when_the_users_features_leave_it_out() {
    for bash in bashes() {
        let output = bash_output(bash, Some("cursor"), DEFAULT_INPUT, "");
        assert!(!output.contains(ANY_TITLE), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_directory_with_a_control_character_is_titled_without_it() {
    let tabbed = "\"$HOME/x\"$'\\t'\"y\"";
    let input = format!("mkdir -p {tabbed} && cd {tabbed}\nexit\n");
    for bash in bashes() {
        let output = bash_output(bash, Some("title"), &input, "");
        assert!(output.contains(&title("~/xy")), "{bash}: {output:?}");
    }
}

#[test]
fn a_bash_title_shows_no_tilde_where_home_is_empty() {
    for bash in bashes() {
        let output = bash_output(bash, Some("title"), "HOME=; cd /usr/bin\nexit\n", "");
        assert!(output.contains(&title("/usr/bin")), "{bash}: {output:?}");
    }
}
