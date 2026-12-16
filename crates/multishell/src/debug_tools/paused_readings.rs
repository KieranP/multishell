//! What Debug Info draws while it is paused, held still for reading as the
//! sampling and the command line go on.

use gpui::{App, Global};

use super::history::DebugSample;
use super::memory_table::{MemoryTable, memory_table};
use super::sampler::newest_samples;

#[derive(Default)]
struct PausedReadings(Option<HeldReadings>);

struct HeldReadings {
    /// Oldest first.
    samples: Vec<DebugSample>,
    memory_table: Option<MemoryTable>,
}

impl Global for PausedReadings {}

fn held_readings(cx: &App) -> Option<&HeldReadings> {
    cx.try_global::<PausedReadings>()?.0.as_ref()
}

pub(crate) fn is_paused(cx: &App) -> bool {
    held_readings(cx).is_some()
}

/// `memory_table` is the panel's own, as the window cannot be read for another
/// while it answers the click that pauses.
pub(crate) fn pause(memory_table: Option<MemoryTable>, cx: &mut App) {
    let held = HeldReadings {
        samples: newest_samples(usize::MAX, cx).cloned().collect(),
        memory_table,
    };
    cx.set_global(PausedReadings(Some(held)));
}

pub(crate) fn resume(cx: &mut App) {
    cx.set_global(PausedReadings(None));
}

pub(crate) fn shown_memory_table(cx: &App) -> Option<MemoryTable> {
    match held_readings(cx) {
        Some(held) => held.memory_table.clone(),
        None => memory_table(cx),
    }
}

/// The newest `count` Debug Info draws, oldest first.
pub(crate) fn shown_samples(count: usize, cx: &App) -> Vec<&DebugSample> {
    match held_readings(cx) {
        Some(held) => {
            let skipped = held.samples.len().saturating_sub(count);
            held.samples.iter().skip(skipped).collect()
        }
        None => newest_samples(count, cx).collect(),
    }
}
