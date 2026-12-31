//! Harnesses the test suites share, none touching the account's own home, history or rc files.
// Test code alone links this crate, so a failed harness step fails the test.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::let_underscore_must_use,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

pub mod detached;
pub mod random_seeds;
pub mod request_line;
pub mod rerun;
pub mod sample_pictures;
pub mod scratch;
pub mod shells;
pub mod wait;
pub mod waiting_shell;
