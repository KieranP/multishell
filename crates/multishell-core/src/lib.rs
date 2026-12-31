//! The state file's model, the store that loads and saves it, the JSON it and the
//! helper's socket use, and the process's log. No GPUI and no runtime, so every crate may link it.
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        clippy::string_slice,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

pub mod file_write;
pub mod integrations;
pub mod model;
pub mod on_disk;
pub mod process_log;
pub mod shared;
pub mod store;
pub mod trimming;
