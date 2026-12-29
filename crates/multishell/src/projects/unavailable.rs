//! Which projects are drawn dimmed, their folders gone or git unable to read them.

use std::collections::BTreeSet;

use gpui::{App, Global};
use multishell_core::model::project::ProjectId;

/// Projects drawn dimmed: those whose folder is not there, as the daemon's
/// watch says, and those git could not list when last asked.
#[derive(Default)]
pub(crate) struct UnavailableProjects {
    missing: BTreeSet<ProjectId>,
    unreadable: BTreeSet<ProjectId>,
}

impl UnavailableProjects {
    fn contains(&self, id: &ProjectId) -> bool {
        self.missing.contains(id) || self.unreadable.contains(id)
    }
}

impl Global for UnavailableProjects {}

pub(crate) fn is_unavailable(id: &ProjectId, cx: &App) -> bool {
    cx.try_global::<UnavailableProjects>()
        .is_some_and(|unavailable| unavailable.contains(id))
}

pub(crate) fn unreadable_projects(cx: &App) -> BTreeSet<ProjectId> {
    cx.try_global::<UnavailableProjects>()
        .map(|unavailable| unavailable.unreadable.clone())
        .unwrap_or_default()
}

/// Whether the project's folder came back.
pub(crate) fn set_missing(id: &ProjectId, is_missing: bool, cx: &mut App) -> bool {
    let missing = &mut cx.default_global::<UnavailableProjects>().missing;
    if is_missing {
        missing.insert(id.clone());
        false
    } else {
        missing.remove(id)
    }
}

/// Whether that is news, which the user is told once.
pub(crate) fn mark_unreadable(id: &ProjectId, cx: &mut App) -> bool {
    let is_news = cx
        .default_global::<UnavailableProjects>()
        .unreadable
        .insert(id.clone());
    cx.refresh_windows();
    is_news
}

/// git listed it, or the user asked for an answer again.
pub(crate) fn clear_unreadable(id: &ProjectId, cx: &mut App) {
    if unreadable_projects(cx).contains(id) {
        cx.default_global::<UnavailableProjects>()
            .unreadable
            .remove(id);
        cx.refresh_windows();
    }
}

/// Off the list, or added again.
pub(super) fn forget_unavailable(id: &ProjectId, cx: &mut App) {
    if cx.has_global::<UnavailableProjects>() {
        let unavailable = cx.global_mut::<UnavailableProjects>();
        unavailable.missing.remove(id);
        unavailable.unreadable.remove(id);
    }
}
