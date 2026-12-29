//! A shell with the build scripts' functions, and what a script said.

#![allow(dead_code, reason = "no one test file uses it all")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub(crate) fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A shell that sources `libraries` of `scripts/` and then runs `script`, `arguments` as `$1`
/// and on.
pub(crate) fn sourcing(libraries: &[&str], script: &str, arguments: &[&str]) -> Command {
    let sourced: String = libraries
        .iter()
        .map(|library| format!("source \"$0/{library}\"\n"))
        .collect();
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(format!("set -euo pipefail\n{sourced}{script}"))
        .arg(repository().join("scripts"))
        .args(arguments);
    command
}

/// What a command that succeeded printed.
pub(crate) fn said(output: &Output) -> String {
    assert!(output.status.success(), "{}", warned(output));
    String::from_utf8(output.stdout.clone())
        .unwrap()
        .trim_end()
        .to_owned()
}

pub(crate) fn warned(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
