use std::process::Command;

use crate::detached::{Stderr, detached_output};

const RERUN_VARIABLE: &str = "MULTISHELL_TEST_RERUN";

/// Whether this process is a test's second run, which `rerun_holding` or a test
/// of its own with `rerun_arguments` and `rerun_environment` started.
pub fn is_rerun() -> bool {
    std::env::var_os(RERUN_VARIABLE).is_some()
}

/// What the test binary is given to run `test` alone.
pub fn rerun_arguments(test: &str) -> [&str; 3] {
    ["--exact", test, "--nocapture"]
}

/// What tells the second run that it is one.
pub fn rerun_environment() -> Vec<(String, String)> {
    vec![(RERUN_VARIABLE.to_owned(), "1".to_owned())]
}

/// Runs `test` again in a process of its own holding `variables`, as setting one
/// in a running process is unsafe, and fails if that run does.
pub fn rerun_holding(variables: &[(&str, &str)], test: &str) {
    let output = Command::new(std::env::current_exe().expect("the test binary's path"))
        .args(rerun_arguments(test))
        .envs(variables.iter().copied())
        .envs(rerun_environment())
        .output()
        .expect("the test binary ran again");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{test} run again: {said}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// As `rerun_holding`, away from any terminal and from this process's group. `shell` is run by
/// `/bin/sh` first, and ends with the test binary and its arguments as `"$@"`.
pub fn rerun_detached(shell: &str, test: &str) {
    let program = std::env::current_exe().expect("the test binary's path");
    let mut arguments = vec![
        "-c",
        shell,
        "sh",
        program.to_str().expect("a path in UTF-8"),
    ];
    arguments.extend(rerun_arguments(test));
    let environment = rerun_environment();
    let said = detached_output("/bin/sh", &arguments, &environment, "", Stderr::WithOutput)
        .expect("the test binary ran again");
    assert!(said.contains("1 passed"), "{test} run again: {said}");
}
