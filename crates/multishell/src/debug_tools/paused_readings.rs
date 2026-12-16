//! What Debug Info draws while it is paused, held still for reading as the
//! sampling and the command line go on.

use gpui::{App, Global};

use super::history::DebugSample;
use super::sampler::newest_samples;

#[derive(Default)]
struct PausedReadings(Option<HeldReadings>);

struct HeldReadings {
    /// Oldest first.
    samples: Vec<DebugSample>,
}

impl Global for PausedReadings {}

fn held_readings(cx: &App) -> Option<&HeldReadings> {
    cx.try_global::<PausedReadings>()?.0.as_ref()
}

pub(crate) fn is_paused(cx: &App) -> bool {
    held_readings(cx).is_some()
}

pub(crate) fn set_paused(is_paused: bool, cx: &mut App) {
    let held = is_paused.then(|| HeldReadings {
        samples: newest_samples(usize::MAX, cx).cloned().collect(),
    });
    cx.set_global(PausedReadings(held));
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
