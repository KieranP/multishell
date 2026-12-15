//! Harnesses the test suites share. Dev-only; no test reads or writes the
//! account's own home, history or rc files.
// Test code alone links this crate, so a failed harness step fails the test.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod dead_pid;
pub mod detached;
pub mod rerun;
pub mod scratch;
pub mod shells;
pub mod wait;
pub mod waiting_shell;
