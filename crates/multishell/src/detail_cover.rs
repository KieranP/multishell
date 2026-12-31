//! What stands in for the selected worktree's tabs, whose shells stay live
//! under it: the Agents Dashboard or Debug Info.

use gpui::{App, Global};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DetailCover {
    AgentsDashboard,
    DebugInfo,
}

/// Apart from other state, so what follows it wakes for this alone.
#[derive(Default)]
pub(crate) struct ShownCover(Option<DetailCover>);

impl Global for ShownCover {}

pub(crate) fn shown_cover(cx: &App) -> Option<DetailCover> {
    cx.try_global::<ShownCover>().and_then(|shown| shown.0)
}

pub(crate) fn is_detail_covered(cx: &App) -> bool {
    shown_cover(cx).is_some()
}

pub(crate) fn cover_detail(cover: DetailCover, cx: &mut App) {
    show_cover(Some(cover), cx);
}

/// Whichever is up, as the worktree is to be seen.
pub(crate) fn uncover_detail(cx: &mut App) {
    show_cover(None, cx);
}

/// Where it is `cover` that is up.
pub(crate) fn dismiss_cover(cover: DetailCover, cx: &mut App) {
    if shown_cover(cx) == Some(cover) {
        uncover_detail(cx);
    }
}

fn show_cover(cover: Option<DetailCover>, cx: &mut App) {
    if shown_cover(cx) != cover {
        cx.set_global(ShownCover(cover));
    }
}
