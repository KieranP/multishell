//! Finding a program and running it: away from this process's terminal, to its end, a bound or a
//! stop. It knows none of what a caller runs one for.
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        reason = "a panic is how a test fails, and what it leaves behind goes with its folder"
    )
)]

pub mod bounded_run;
mod controlling_terminal;
pub mod executable;
pub mod exit_usage;
mod ignored_signals;
pub mod inherited_variables;
#[cfg(target_os = "macos")]
pub mod kernel_values;
pub mod launch;
#[cfg(target_os = "macos")]
mod libnotify_setup;
pub mod login_shell;
pub mod open_file_limit;
#[cfg(any(target_os = "linux", test))]
pub mod proc_files;
pub mod process_group;
pub mod process_table;
pub mod program_exit;
pub mod program_output;
pub mod pty;
pub mod recordings;
pub mod run_recording;
pub mod running_program;
