use multishell_test_support::shells::fish;

use super::harness::{
    ANY_TITLE, DEFAULT_INPUT, Terminal, cursor_shape, fish_output, zle_output, zsh_output,
};

const KEYMAP_CHANGES: &str = "KEYMAP=vicmd _multishell_keymap_cursor; print -n '|'; \
    KEYMAP=viins _multishell_keymap_cursor; print -n '|'\nexit\n";
const VI_COMMAND_MODE: &str = "KEYMAP=vicmd _multishell_keymap_cursor; print -n '|'";
const FISH_PROMPT_THEN_COMMAND: &str = "emit fish_prompt; emit fish_preexec true\nexit\n";

#[test]
fn the_zsh_cursor_is_a_bar_at_the_prompt_and_the_users_shape_while_a_command_runs() {
    let Some(blinking) = zsh_output(Some("cursor:blink"), DEFAULT_INPUT, None) else {
        return;
    };
    assert!(blinking.contains(&cursor_shape(5)), "{blinking:?}");
    assert!(blinking.contains(&cursor_shape(0)), "{blinking:?}");

    let steady = zsh_output(Some("cursor:steady"), DEFAULT_INPUT, None).unwrap();
    assert!(steady.contains(&cursor_shape(6)), "{steady:?}");

    let none = zsh_output(Some("title"), DEFAULT_INPUT, None).unwrap();
    assert!(none.contains(ANY_TITLE), "{none:?}");
    assert!(!none.contains(&cursor_shape(5)), "{none:?}");
    assert!(!none.contains(&cursor_shape(0)), "{none:?}");
}

#[test]
fn zsh_vi_command_mode_shows_a_block_and_insert_mode_a_bar() {
    let Some(blinking) = zsh_output(Some("cursor:blink"), KEYMAP_CHANGES, None) else {
        return;
    };
    let blinking_shapes = format!("{}|{}|", cursor_shape(1), cursor_shape(5));
    assert!(blinking.contains(&blinking_shapes), "{blinking:?}");

    let steady = zsh_output(Some("cursor:steady"), KEYMAP_CHANGES, None).unwrap();
    let steady_shapes = format!("{}|{}|", cursor_shape(2), cursor_shape(6));
    assert!(steady.contains(&steady_shapes), "{steady:?}");

    let none = zsh_output(Some("title"), KEYMAP_CHANGES, None).unwrap();
    assert!(none.contains("||"), "{none:?}");
}

#[test]
fn the_zsh_cursor_follows_every_keymap_change_not_only_each_prompt() {
    let after = "zstyle -L zle-keymap-select; zstyle -L zle-line-init";
    let Some(output) = zle_output("cursor", after, "") else {
        return;
    };
    assert!(
        output.contains("zle-keymap-select widgets 1:_multishell_keymap_cursor"),
        "{output:?}"
    );
    assert!(
        output.contains("zle-line-init widgets 1:_multishell_keymap_cursor"),
        "{output:?}"
    );
}

#[test]
fn a_zsh_cursor_widget_of_the_users_own_keeps_the_cursor() {
    let Some(alone) = zle_output("cursor:blink", VI_COMMAND_MODE, "") else {
        return;
    };
    assert!(
        alone.ends_with(&format!("{}|", cursor_shape(1))),
        "{alone:?}"
    );

    let theirs = "theirs() { print -n theirs }; zle -N zle-keymap-select theirs";
    let beside = zle_output("cursor:blink", VI_COMMAND_MODE, theirs).unwrap();
    assert!(beside.ends_with('|'), "{beside:?}");
    assert!(!beside.contains(&cursor_shape(1)), "{beside:?}");
}

#[test]
fn a_users_ksh_arrays_still_leaves_a_zsh_cursor_widget_added_after_ours_alone() {
    let after = format!(
        "theirs() {{ print -n theirs }}; add-zle-hook-widget keymap-select theirs; {VI_COMMAND_MODE}"
    );
    let Some(output) = zle_output("cursor:blink", &after, "setopt ksh_arrays") else {
        return;
    };
    assert!(output.ends_with('|'), "{output:?}");
    assert!(!output.contains(&cursor_shape(1)), "{output:?}");
}

#[test]
fn a_users_err_return_still_gets_the_zsh_keymap_cursor() {
    let Some(output) = zle_output(
        "cursor:blink",
        "zstyle -L zle-keymap-select",
        "setopt err_return",
    ) else {
        return;
    };
    assert!(output.contains("_multishell_keymap_cursor"), "{output:?}");
}

#[test]
fn fish_shows_a_bar_at_the_prompt_and_the_users_shape_while_a_command_runs() {
    let Some(fish) = fish() else {
        return;
    };
    let output = |features| {
        fish_output(
            fish,
            Terminal::Ghostty,
            Some(features),
            FISH_PROMPT_THEN_COMMAND,
            "",
        )
    };
    let blinking = output("cursor:blink");
    assert!(blinking.contains(&cursor_shape(5)), "{blinking:?}");
    assert!(blinking.contains(&cursor_shape(0)), "{blinking:?}");

    let steady = output("cursor:steady");
    assert!(steady.contains(&cursor_shape(6)), "{steady:?}");

    let none = output("title");
    assert!(!none.contains(&cursor_shape(5)), "{none:?}");
    assert!(!none.contains(&cursor_shape(0)), "{none:?}");
}

#[test]
fn fishs_own_vi_mode_cursor_keeps_the_cursor() {
    let Some(fish) = fish() else {
        return;
    };
    let input = format!(
        "functions -q fish_vi_cursor_handle; and echo vi-cursor-handled\n{FISH_PROMPT_THEN_COMMAND}"
    );
    let output = fish_output(
        fish,
        Terminal::Ghostty,
        Some("cursor"),
        &input,
        "fish_vi_key_bindings\n",
    );
    // fish 3's vi bindings install no cursor handler where stdin is not a
    // tty, so a piped fish has none of its own for ours to stand back for.
    if !output.contains("vi-cursor-handled") {
        return;
    }
    assert!(!output.contains(&cursor_shape(5)), "{output:?}");
    assert!(!output.contains(&cursor_shape(0)), "{output:?}");
}
