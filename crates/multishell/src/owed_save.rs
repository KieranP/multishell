//! When a change is written to disk: once none has followed it for a moment,
//! so a drag's steps or a script's burst are one write.

use std::time::Duration;

use gpui::{App, Task};

pub(crate) const PAUSE_BEFORE_SAVE: Duration = Duration::from_millis(300);

/// The save is owed for as long as the task is kept: a later change drops it
/// for its own. Each caller also saves at quit, which waits for no pause.
pub(crate) fn once_changes_pause(save: impl FnOnce(&mut App) + 'static, cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(PAUSE_BEFORE_SAVE).await;
        cx.update(save);
    })
}

/// How often `file` is written over 60 changes at a drag's pace and the pause
/// after them. Each write but the last is removed as it is counted.
#[cfg(test)]
pub(crate) fn count_saves_over_a_drag(
    file: &std::path::Path,
    cx: &gpui::TestAppContext,
    mut change: impl FnMut(u16, &mut App),
) -> usize {
    let mut saves = 0;
    for step in 1..=60 {
        cx.update(|cx| change(step, cx));
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
        if file.exists() {
            saves += 1;
            std::fs::remove_file(file).unwrap();
        }
    }
    cx.executor().advance_clock(PAUSE_BEFORE_SAVE);
    cx.run_until_parked();
    saves + usize::from(file.exists())
}
