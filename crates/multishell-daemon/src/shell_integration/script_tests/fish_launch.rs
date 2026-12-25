use std::fs;

use multishell_core::integrations::shells::any_shell_quoted;
use multishell_test_support::detached::Stderr;
use multishell_test_support::scratch::scratch_dir;
use multishell_test_support::shells::fish;

use super::harness::{output, scratch_environment};

#[test]
fn fish_sources_an_init_file_whose_path_holds_a_space_a_quote_and_a_backslash() {
    let Some(fish) = fish() else {
        return;
    };
    let directory = scratch_dir("fish init");
    let init = directory.path().join("it's a \\ init.fish");
    fs::write(&init, "echo multishell-init-ran\n").unwrap();
    let source = format!("source {}", any_shell_quoted(&init.display().to_string()));
    let printed = output(
        fish,
        &["-C", &source, "-c", "true"],
        &scratch_environment(directory.path()),
        "",
        Stderr::WithOutput,
    );
    assert!(printed.contains("multishell-init-ran"), "{printed:?}");
}
