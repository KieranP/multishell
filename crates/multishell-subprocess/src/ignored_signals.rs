//! The signals this process was started ignoring, as under `nohup`, which every program it starts
//! would ignore too. See docs/develop/starting-programs.md.

use std::sync::Once;

use tokio::signal::unix::{SignalKind, signal};

#[cfg(target_os = "macos")]
use crate::kernel_values::own_ignored_signals;
#[cfg(target_os = "linux")]
use crate::proc_files::own_ignored_signals;

/// An exec puts a handled signal back to its default and leaves an ignored one ignored, so each
/// gets a handler that does nothing. tokio keeps one for good once asked for it.
pub(crate) fn handle_ignored_signals() {
    static HANDLED: Once = Once::new();
    HANDLED.call_once(|| {
        let ignored = own_ignored_signals().unwrap_or(0);
        for kind in [
            SignalKind::hangup(),
            SignalKind::interrupt(),
            SignalKind::quit(),
        ] {
            if ignored & (1 << (kind.as_raw_value() - 1)) != 0 {
                let _still_ignored_on_error = signal(kind);
            }
        }
    });
}
