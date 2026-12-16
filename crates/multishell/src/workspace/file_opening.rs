//! A file clicked in the Files panel or in a pane's text, opened by the rules
//! its host's daemon applies. See Docs/design/files/file-tabs.md.

use std::path::{Path, PathBuf};

use gpui::{App, Context, Entity, Task, Window};
use multishell_core::model::project::HostName;
use multishell_core::model::review_comment::ReviewCommentId;
use multishell_core::model::tabs::TabId;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::editors::FilePlace;
use multishell_core::shared::id::SessionId;
use multishell_daemon::{ClientError, FileOpening as Opening};
use uuid::Uuid;

use super::{Workspace, workspace_window};
use crate::app::log_error;
use crate::detail_cover::{DetailCover, take_down};
use crate::editor_launch::open_file_in_editor;
use crate::files::{AllChangesTab, FileTab, GoTo, HostsReviewCards};
use crate::files_panel::FileOpening;
use crate::hosts::{Hosts, host_of_project};
use crate::platform::{beep, open_in_default_application};
use crate::projects::set_expanded;
use crate::review_comments::{comments_in, select_comment};
use crate::workspace_state::{change, saved_workspace};

impl Workspace {
    /// A text or image file opens in a tab, at the Search page's line with
    /// what it matched selected; a PDF opens in its default app on this machine.
    /// `false` where no tab opened.
    pub(super) fn open_file(
        &mut self,
        opening: FileOpening,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<bool> {
        let Some(Asking {
            answer: asking,
            is_on_this_machine,
        }) = ask_opening(&opening.worktree, &opening.path, cx)
        else {
            beep(cx);
            return Task::ready(false);
        };
        cx.spawn_in(window, async move |workspace, cx| {
            let answer = asking.await;
            let opened = workspace.update_in(cx, |workspace, window, cx| match answer {
                Ok(Opening::Text { path } | Opening::Image { path }) => {
                    let go_to = opening.line.map(|line| GoTo {
                        line,
                        found: opening.found.clone(),
                    });
                    workspace.show_file_tab(&opening.worktree, &path, go_to, window, cx)
                }
                answer => {
                    open_outside_tabs(answer, is_on_this_machine, cx);
                    false
                }
            });
            opened.unwrap_or(false)
        })
    }

    /// A file chosen in the switcher has its tab: its project is expanded, and
    /// the cover it was chosen over comes down. One raised since stays.
    pub(crate) fn uncover_chosen_file(
        &mut self,
        worktree: &WorktreeId,
        chosen_over: Option<DetailCover>,
        cx: &mut Context<Workspace>,
    ) {
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.reveal(worktree, cx));
        let project = saved_workspace(cx)
            .and_then(|saved| saved.worktree(worktree))
            .map(|it| it.project_id.clone());
        if let Some(project) = project {
            set_expanded(&project, true, cx);
        }
        if let Some(cover) = chosen_over {
            take_down(cover, cx);
        }
    }

    /// A Changes row shows the All changes tab at its file, opening the tab
    /// if closed and the file if collapsed.
    pub(super) fn show_all_changes_at(
        &mut self,
        worktree: &multishell_core::model::worktree::WorktreeId,
        path: &str,
        cx: &mut Context<Workspace>,
    ) {
        let Some(tab) = change(cx, |store| store.open_all_changes_tab(worktree)).flatten() else {
            return;
        };
        let Some(area) = self.tab_area_of(worktree, cx) else {
            return;
        };
        let view = area.update(cx, |area, cx| {
            area.settle_file_tabs(cx);
            area.all_changes_tab(tab.id).cloned()
        });
        if let Some(view) = view {
            view.update(cx, |view, cx| view.reveal(path, cx));
        }
    }

    /// The comment's card, outlined: in the All changes tab where its group
    /// shows it and it has the file's rows, else in the file's own tab.
    pub(super) fn show_review_comment(
        &mut self,
        worktree: &WorktreeId,
        comment: ReviewCommentId,
        cx: &mut Context<Workspace>,
    ) {
        let mut comments = comments_in(worktree, cx).iter();
        let Some(path) = comments
            .find(|it| it.id == comment)
            .map(|it| it.path.clone())
        else {
            return;
        };
        select_comment(worktree, comment, cx);
        let in_all_changes = self
            .shown_all_changes_tab(worktree, cx)
            .filter(|view| view.read(cx).shows_rows_of(&path));
        if let Some(view) = in_all_changes {
            change(cx, |store| store.open_all_changes_tab(worktree));
            view.update(cx, |view, cx| view.reveal_comment(comment, cx));
        } else if let Some(view) = self.open_file_view(worktree, &path, cx) {
            view.update(cx, |view, cx| view.go_to_comment(comment, cx));
        }
    }

    /// The worktree's All changes tab, where it is the tab its group shows.
    fn shown_all_changes_tab(
        &mut self,
        worktree: &WorktreeId,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<AllChangesTab>> {
        let saved = saved_workspace(cx)?;
        let mut tabs = saved.all_changes_tabs.iter();
        let tab = tabs.find(|tab| tab.worktree_id == *worktree)?;
        let is_shown = saved.group(tab.group_id)?.shown_tab_id == Some(tab.id);
        let id = is_shown.then_some(tab.id)?;
        let area = self.tab_area_of(worktree, cx)?;
        area.read(cx).all_changes_tab(id).cloned()
    }

    pub(super) fn show_file_tab(
        &mut self,
        worktree: &multishell_core::model::worktree::WorktreeId,
        path: &str,
        go_to: Option<GoTo>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let Some(view) = self.open_file_view(worktree, path, cx) else {
            return false;
        };
        if let Some(go_to) = go_to {
            view.update(cx, |view, cx| view.go_to(go_to, window, cx));
        }
        true
    }

    /// The file's tab, opened or turned to.
    fn open_file_view(
        &mut self,
        worktree: &WorktreeId,
        path: &str,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<FileTab>> {
        let tab = change(cx, |store| store.open_file_tab(path, worktree)).flatten()?;
        let area = self.tab_area_of(worktree, cx)?;
        area.update(cx, |area, cx| {
            area.settle_file_tabs(cx);
            area.file_tab(tab.id).cloned()
        })
    }
}

/// A text file a click in a pane named, as an editor wants it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClickedFile {
    pub(crate) pane: Uuid,
    /// The pane's; `None` is this machine.
    pub(crate) host: Option<HostName>,
    /// By the name the pane printed, which can go through a symlink.
    pub(crate) path: PathBuf,
    pub(crate) resolved_path: PathBuf,
    pub(crate) line: Option<usize>,
    pub(crate) column: Option<usize>,
}

/// In the chosen editor, or where no editor here can read it, on another host,
/// in a file tab. `false` where nothing opens it.
pub(crate) fn open_clicked_file(file: ClickedFile, cx: &mut App) -> bool {
    match file.host {
        None => open_in_editor(&file, cx),
        Some(_) => open_in_worktrees_tab(&file, cx),
    }
}

fn open_in_editor(file: &ClickedFile, cx: &mut App) -> bool {
    let session = SessionId::from_uuid(file.pane);
    let Some(worktree) = saved_workspace(cx)
        .and_then(|saved| saved.session(session))
        .map(|it| it.worktree_id.clone())
    else {
        return false;
    };
    let in_editor = |number: usize| u32::try_from(number).ok();
    let place = file.line.and_then(in_editor).map(|line| FilePlace {
        line,
        column: file.column.and_then(in_editor),
    });
    open_file_in_editor(&worktree, &file.path, place, cx);
    true
}

/// At its line, showing the worktree it is in; `false` for a file in none.
fn open_in_worktrees_tab(file: &ClickedFile, cx: &mut App) -> bool {
    let place = saved_workspace(cx)
        .and_then(|saved| place_in_worktree(saved, file.host.as_deref(), &file.resolved_path));
    let (Some((worktree, path)), Some(window)) = (place, workspace_window(cx)) else {
        return false;
    };
    let go_to = file.line.map(|line| GoTo { line, found: None });
    let opened = window.update(cx, |workspace, window, cx| {
        let selected = saved_workspace(cx).and_then(|it| it.selected_worktree_id.as_ref());
        if selected != Some(&worktree) {
            workspace.show_worktree(&worktree, cx).alert_if_refused(cx);
        }
        workspace.show_file_tab(&worktree, &path, go_to, window, cx);
    });
    opened.is_ok()
}

/// The innermost of `host`'s worktrees holding `file`, and its path there.
fn place_in_worktree(
    saved: &SavedWorkspace,
    host: Option<&str>,
    file: &Path,
) -> Option<(WorktreeId, String)> {
    saved
        .worktrees
        .iter()
        .filter_map(|worktree| {
            let id = worktree.id();
            let path = file.strip_prefix(id).ok()?.to_str()?;
            let is_on_host = saved.host_of(id)? == host;
            (is_on_host && !path.is_empty()).then(|| (id.clone(), path.to_owned()))
        })
        .max_by_key(|(id, _)| id.components().count())
}

/// The daemon's answer to opening a worktree's file, and where it is asked.
struct Asking<F> {
    answer: F,
    is_on_this_machine: bool,
}

fn ask_opening(
    worktree: &WorktreeId,
    path: &str,
    cx: &App,
) -> Option<Asking<impl Future<Output = Result<Opening, ClientError>> + use<>>> {
    let project = saved_workspace(cx)?.worktree(worktree)?.project_id.clone();
    let client = Hosts::of_project(&project, cx)?;
    Some(Asking {
        answer: client.open_file(worktree.clone(), path.to_owned()),
        is_on_this_machine: host_of_project(&project, cx).is_none(),
    })
}

/// The path a tab showing `path` is kept by, a link's being its target's. The
/// path as given where its host opens no such file, or is away.
pub(crate) fn path_of_tab_showing(
    worktree: &WorktreeId,
    path: &str,
    cx: &App,
) -> impl Future<Output = String> + use<> {
    let asking = ask_opening(worktree, path, cx);
    let asked = path.to_owned();
    async move {
        match asking {
            Some(asking) => match asking.answer.await {
                Ok(Opening::Text { path } | Opening::Image { path }) => path,
                _ => asked,
            },
            None => asked,
        }
    }
}

/// A file opened from a view with no line to go to, by the Files panel's rule:
/// text or an image in its tab, a PDF in its default app on this machine.
pub(crate) fn open_file_in_tab(worktree: &WorktreeId, path: &str, cx: &mut App) {
    open_by_rule(worktree, path, Asker::Click, cx).detach();
}

/// A file the helper names, by the Files panel's rule; a PDF is refused, as
/// no one at the window asked for its app. `None` where no tab opened.
pub(crate) fn open_file_tab_for_helper(
    worktree: &WorktreeId,
    path: &str,
    cx: &mut App,
) -> Task<Option<TabId>> {
    open_by_rule(worktree, path, Asker::Helper, cx)
}

/// Only someone at the window is beeped at, or has another app opened.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asker {
    Click,
    Helper,
}

fn open_by_rule(
    worktree: &WorktreeId,
    path: &str,
    asker: Asker,
    cx: &mut App,
) -> Task<Option<TabId>> {
    let asking = ask_opening(worktree, path, cx);
    let worktree = worktree.clone();
    cx.spawn(async move |cx| {
        let Some(Asking {
            answer,
            is_on_this_machine,
        }) = asking
        else {
            if asker == Asker::Click {
                cx.update(beep);
            }
            return None;
        };
        match answer.await {
            Ok(Opening::Text { path } | Opening::Image { path }) => cx.update(|cx| {
                change(cx, |store| store.open_file_tab(&path, &worktree))
                    .flatten()
                    .map(|tab| tab.id)
            }),
            answer if asker == Asker::Click => {
                cx.update(|cx| open_outside_tabs(answer, is_on_this_machine, cx));
                None
            }
            Ok(Opening::DefaultApplication { .. } | Opening::Refused) => None,
            Err(error) => {
                log_error("opening a file", &error);
                None
            }
        }
    })
}

/// A clicked file no tab shows: a PDF in its default app, and a beep for one
/// that opens nowhere, a PDF on another host among them.
fn open_outside_tabs(answer: Result<Opening, ClientError>, is_on_this_machine: bool, cx: &mut App) {
    match answer {
        Ok(Opening::DefaultApplication { file }) if is_on_this_machine => {
            return open_in_default_application(&file, cx);
        }
        Ok(_) => {}
        Err(error) => log_error("opening a file", &error),
    }
    beep(cx);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};

    use super::*;
    use crate::platform::{beeps_for_test, default_application_opens_for_test};

    fn store_with(projects: &[(&str, Option<&str>, &[&str])]) -> WorkspaceStore {
        let folder = tempfile::tempdir().unwrap();
        let state = StateFile::new(folder.path().join("state.json"));
        let (mut store, _) = WorkspaceStore::restored_from(state);
        for (project, host, others) in projects {
            let project = Path::new(project);
            store.add_project(project, *host);
            let worktrees = [project]
                .into_iter()
                .chain(others.iter().map(Path::new))
                .map(|it| Worktree::new(it, project.to_path_buf(), "main".to_owned()))
                .collect();
            store.replace_worktrees(worktrees, project, &BTreeSet::new());
        }
        store
    }

    #[test]
    fn a_file_is_in_the_innermost_worktree_of_its_own_host() {
        let store = store_with(&[
            ("/srv/app", None, &["/srv/app/.worktrees/fix"]),
            ("/srv/box", Some("box"), &[]),
        ]);
        let place = |host, file: &str| {
            place_in_worktree(store.workspace(), host, Path::new(file))
                .map(|(worktree, path)| format!("{} {path}", worktree.display()))
        };

        assert_eq!(
            place(None, "/srv/app/src/a.rs").as_deref(),
            Some("/srv/app src/a.rs")
        );
        assert_eq!(
            place(None, "/srv/app/.worktrees/fix/a.rs").as_deref(),
            Some("/srv/app/.worktrees/fix a.rs")
        );
        assert_eq!(
            place(Some("box"), "/srv/box/a.rs").as_deref(),
            Some("/srv/box a.rs")
        );
        assert_eq!(place(None, "/srv/box/a.rs"), None);
        assert_eq!(place(Some("box"), "/srv/app/a.rs"), None);
        assert_eq!(place(None, "/srv/application/a.rs"), None);
        assert_eq!(place(None, "/srv/app"), None);
    }

    #[gpui::test]
    fn a_clicked_file_that_opens_nowhere_beeps_and_a_pdf_here_opens_in_its_app(
        cx: &mut gpui::TestAppContext,
    ) {
        let pdf = || {
            Ok(Opening::DefaultApplication {
                file: PathBuf::from("/srv/app/a.pdf"),
            })
        };
        let beeps_after = |answer, is_on_this_machine, cx: &mut gpui::TestAppContext| {
            let before = cx.read(beeps_for_test);
            cx.update(|cx| open_outside_tabs(answer, is_on_this_machine, cx));
            cx.read(beeps_for_test) - before
        };

        assert_eq!(beeps_after(Ok(Opening::Refused), true, cx), 1);
        assert_eq!(beeps_after(Err(ClientError::Disconnected), true, cx), 1);
        assert_eq!(beeps_after(pdf(), false, cx), 1);
        assert_eq!(beeps_after(pdf(), true, cx), 0);
        let opened = cx.read(default_application_opens_for_test);
        assert_eq!(opened, [PathBuf::from("/srv/app/a.pdf")]);
    }

    #[gpui::test]
    fn only_a_click_on_a_file_whose_host_is_not_connected_beeps(cx: &mut gpui::TestAppContext) {
        let worktree = PathBuf::from("/srv/app");
        cx.update(|cx| drop(open_file_tab_for_helper(&worktree, "a.txt", cx)));
        cx.run_until_parked();
        assert_eq!(cx.read(beeps_for_test), 0);

        cx.update(|cx| open_file_in_tab(&worktree, "a.txt", cx));
        cx.run_until_parked();

        assert_eq!(cx.read(beeps_for_test), 1);
    }
}
