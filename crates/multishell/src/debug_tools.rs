//! View > Enable Debug Tools: what measures the app, on for this launch alone.
//! See Docs/design/debug-tools.md.

mod activity_meter;
mod cpu_meter;
mod frame_watch;
mod history;
mod memory_table;
mod pending_work;
mod run_log;
mod sampler;
mod thread_cpu;

use gpui::{App, Global};

pub(crate) use frame_watch::note_window_draw;
pub(crate) use history::DebugSample;
pub(crate) use memory_table::{AppPart, MemoryTable, memory_table};
pub(crate) use run_log::{LoggedRun, RunTally};
pub(crate) use sampler::{
    LivePane, mark_next_sample, newest_runs, newest_samples, note_state_save,
};
pub(crate) use thread_cpu::{ThreadCpu, ThreadGroup};

/// Never saved, as measuring costs something every second it is on.
#[derive(Default)]
pub(crate) struct DebugToolsSwitch {
    is_on: bool,
}

impl Global for DebugToolsSwitch {}

pub(crate) fn are_debug_tools_on(cx: &App) -> bool {
    cx.try_global::<DebugToolsSwitch>()
        .is_some_and(|switch| switch.is_on)
}

pub(crate) fn set_debug_tools_on(is_on: bool, cx: &mut App) {
    if are_debug_tools_on(cx) == is_on {
        return;
    }
    cx.set_global(DebugToolsSwitch { is_on });
    if is_on {
        sampler::start(cx);
    } else {
        sampler::stop_and_clear(cx);
    }
}
