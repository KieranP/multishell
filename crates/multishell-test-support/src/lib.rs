//! Harnesses the test suites share. Dev-only; no test reads or writes the
//! account's own home, history or rc files.

pub mod dead_pid;
pub mod detached;
pub mod scratch;
pub mod shells;
pub mod wait;
pub mod waiting_shell;
