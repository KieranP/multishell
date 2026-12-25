//! The helper's requests about the Settings window: shown, hidden, at a page,
//! and pictured.

use gpui::App;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlSettingsPage, ProjectControlId,
};
use multishell_platform::when_capturable;

use super::app_requests::png_reply;
use super::pending_answer::PendingAnswer;
use super::project_requests::named_project;
use crate::app::log_error;
use crate::settings::{
    SettingsLocation, SettingsScope, SettingsSection, close, current_location,
    section_for_control_page, show, window_handle,
};
use crate::workspace_state::saved_workspace;

/// `ui show settings`, on All Projects at the page it was on; `ui hide settings` closes it.
pub(super) fn show_settings(is_shown: bool, cx: &mut App) -> ControlReply {
    if is_shown {
        let location = current_location(cx).moved_to(SettingsScope::AllProjects);
        show(Some(location), cx);
    } else {
        close(cx);
    }
    ControlReply::done()
}

/// `ui show project-settings [PROJECT_ID]`; hiding closes the window only
/// while it shows a project. docs/design/agents/command-line.md.
pub(super) fn show_project_settings(
    is_shown: bool,
    project: Option<&ProjectControlId>,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let shown = current_location(cx);
    if !is_shown {
        if shown.scope != SettingsScope::AllProjects {
            close(cx);
        }
        return Ok(());
    }
    let scope = scope_asked(true, project, cx)?;
    // A project named opens as its menu item does; none brings the window up as it is.
    if project.is_some() || scope != shown.scope {
        let section = SettingsSection::General;
        show(Some(SettingsLocation { scope, section }), cx);
    } else {
        show(None, cx);
    }
    Ok(())
}

/// As a sidebar row's click, on the scope the request names; nothing moves on a refusal.
pub(super) fn show_page(
    page: ControlSettingsPage,
    is_in_project: bool,
    project: Option<&ProjectControlId>,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    let scope = scope_asked(is_in_project, project, cx)?;
    let section = section_for_control_page(page, &scope)
        .map_err(|pages| ControlRefusal::NoSettingsPage { page, pages })?;
    show(Some(SettingsLocation { scope, section }), cx);
    Ok(())
}

/// Whose settings a request asks for: a project named, else the one shown,
/// else the selection's or the only project.
fn scope_asked(
    is_in_project: bool,
    project: Option<&ProjectControlId>,
    cx: &App,
) -> Result<SettingsScope, ControlRefusal> {
    if !is_in_project {
        return Ok(SettingsScope::AllProjects);
    }
    if let Some(id) = project {
        return named_project(id, cx).map(SettingsScope::Project);
    }
    let shown = current_location(cx).scope;
    if shown != SettingsScope::AllProjects {
        return Ok(shown);
    }
    saved_workspace(cx)
        .and_then(|workspace| {
            let selected = workspace
                .selected_worktree_id
                .as_ref()
                .and_then(|id| workspace.worktree(id))
                .map(|worktree| worktree.project_id.clone());
            let only = (workspace.projects.len() == 1).then(|| workspace.projects[0].id().clone());
            selected.or(only)
        })
        .map(SettingsScope::Project)
        .ok_or(ControlRefusal::NoProjectChosen {})
}

/// `debug screenshot --settings`, replied once the window has drawn.
pub(super) fn screenshot(pending: PendingAnswer, cx: &mut App) {
    let Some(handle) = window_handle(cx) else {
        return pending.refuse(ControlRefusal::ScreenshotFailed {});
    };
    let pending = pending.refusing_if_dropped(ControlRefusal::ScreenshotFailed {});
    let _window_closed = handle.update(cx, |_, window, cx| {
        when_capturable(window, log_error, cx, move |window, cx| {
            pending.answer(png_reply(window, None, cx));
        });
    });
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_core::model::worktree::WorktreeId;
    use std::path::PathBuf;

    use gpui::TestAppContext;
    use multishell_daemon::control::control_id;

    use super::*;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::{change, set_store_for_test};

    #[test]
    fn hiding_settings_never_opened_is_done_and_opens_none() {
        let (_folder, store) = store_with_one_project();
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));

        let reply = cx.update(|cx| show_settings(false, cx));
        cx.run_until_parked();

        assert_eq!(reply.refusal, None);
        assert!(cx.windows().is_empty());
    }

    #[test]
    fn a_projects_page_is_of_the_one_named_else_shown_else_selected_else_the_only_one() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = window_over(store);
        let (demo, other) = (PathBuf::from("/repos/demo"), PathBuf::from("/repos/other"));
        let other_id = control_id::project("/repos/other");
        let scope = |named: Option<&ProjectControlId>, cx: &App| scope_asked(true, named, cx);
        let of = |project: &ProjectId| Ok(SettingsScope::Project(project.clone()));
        let nosuch: ProjectControlId = "nosuch".into();

        cx.update(|cx| {
            assert_eq!(scope(None, cx), of(&ProjectId::new(&demo)));

            change(cx, |store| store.add_project(&other, None));
            assert_eq!(scope(None, cx), Err(ControlRefusal::NoProjectChosen {}));
            assert_eq!(scope(Some(&other_id), cx), of(&ProjectId::new(&other)));
            let unknown = Err(ControlRefusal::NoProject { id: nosuch.clone() });
            assert_eq!(scope(Some(&nosuch), cx), unknown);
            let everyones = scope_asked(false, Some(&nosuch), cx);
            assert_eq!(everyones, Ok(SettingsScope::AllProjects));

            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(&demo)))
            });
            assert_eq!(scope(None, cx), of(&ProjectId::new(&demo)));
            show_project_settings(true, Some(&other_id), cx).unwrap();
        });
        cx.run_until_parked();

        assert_eq!(cx.update(|cx| scope(None, cx)), of(&ProjectId::new(&other)));
    }
}
