//! The earlier runs the CI page has open, whose workflows the services read
//! while they are.

use std::collections::BTreeSet;

use gpui::{App, Global};

/// By the run's id, in an order of its own so the same runs make the same order.
#[derive(Default)]
pub(crate) struct OpenedCiRuns(BTreeSet<String>);

impl Global for OpenedCiRuns {}

pub(crate) fn opened_ci_runs(cx: &App) -> Vec<String> {
    let opened = cx.try_global::<OpenedCiRuns>();
    opened.map_or_else(Vec::new, |it| it.0.iter().cloned().collect())
}

pub(crate) fn is_ci_run_opened(run: &str, cx: &App) -> bool {
    cx.try_global::<OpenedCiRuns>()
        .is_some_and(|it| it.0.contains(run))
}

pub(crate) fn toggle_opened_ci_run(run: &str, cx: &mut App) {
    let opened = &mut cx.default_global::<OpenedCiRuns>().0;
    if !opened.remove(run) {
        opened.insert(run.to_owned());
    }
}

pub(crate) fn close_ci_runs(cx: &mut App) {
    if !opened_ci_runs(cx).is_empty() {
        cx.set_global(OpenedCiRuns::default());
    }
}
