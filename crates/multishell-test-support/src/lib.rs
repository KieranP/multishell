//! Harnesses the test suites share, none touching the account's own home, history or rc files.
// Test code alone links this crate, so a failed harness step fails the test.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod detached;
pub mod random_seeds;
pub mod request_line;
pub mod rerun;
pub mod scratch;
pub mod shells;
pub mod wait;
pub mod waiting_shell;
