//! View > Enable Debug Tools: what measures the app, on for this launch alone.
//! See docs/design/debug-tools.md.

mod activity_meter;
mod cpu_meter;
mod frame_times;
mod frame_watch;
mod history;
mod memory_table;
mod pane_usage;
mod paused_readings;
mod pending_work;
mod run_log;
mod sampler;
mod thread_cpu;

use gpui::{App, Global};

use crate::detail_cover::{DetailCover, dismiss_cover};

pub(crate) use cpu_meter::percent_of_core;
pub(crate) use frame_times::{FrameTimeSummary, FrameTimer};
pub(crate) use frame_watch::note_window_draw;
#[cfg(test)]
pub(crate) use frame_watch::{count_window_draws, window_draws};
pub(crate) use history::{DebugSample, SAMPLES_KEPT};
pub(crate) use memory_table::{AppPart, MemoryTable, TabMemory, location, memory_table};
pub(crate) use pane_usage::LivePane;
pub(crate) use paused_readings::{is_paused, pause, resume, shown_memory_table, shown_samples};
pub(crate) use run_log::{LoggedRun, RunPlace, RunTally};
pub(crate) use sampler::{
    SampleLanded, mark_next_sample, newest_runs, newest_samples, note_state_save,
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
        resume(cx);
        dismiss_cover(DetailCover::DebugInfo, cx);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) use super::history::tests::sample;
    pub(crate) use super::memory_table::FileTabMemory;
    pub(crate) use super::memory_table::tests::{tab, table, weighing};
    pub(crate) use super::run_log::tests::tally_of;
    pub(crate) use super::sampler::tests::{land_samples, read_by_a_fake};
    pub(crate) use super::thread_cpu::tests::{thread_cpu_by_name, thread_cpu_of};
}
