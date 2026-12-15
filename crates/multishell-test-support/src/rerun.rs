use std::process::Command;

const RERUN_VARIABLE: &str = "MULTISHELL_TEST_RERUN";

/// Whether this is the test's second run, in a process of its own holding
/// `variables`: setting one in a running process is unsafe. Else it makes that run.
pub fn is_rerun_holding(variables: &[(&str, &str)], test: &str) -> bool {
    if std::env::var_os(RERUN_VARIABLE).is_some() {
        return true;
    }
    let output = Command::new(std::env::current_exe().expect("the test binary's path"))
        .args(["--exact", test, "--nocapture"])
        .envs(variables.iter().copied())
        .env(RERUN_VARIABLE, "1")
        .output()
        .expect("the test binary ran again");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{test} run again: {said}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}
