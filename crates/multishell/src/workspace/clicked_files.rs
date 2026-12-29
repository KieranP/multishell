//! A text file clicked in a pane's text, opened in the editor or in a file tab. See
//! docs/design/terminals/links.md.

use std::path::{Path, PathBuf};

use gpui::App;
use multishell_core::integrations::editors::FilePlace;
use multishell_core::model::project::HostName;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::id::PaneId;

use super::workspace_window;
use crate::editor_launch::open_file_in_editor;
use crate::files::GoTo;
use crate::workspace_state::{saved_workspace, selected_worktree_id};

/// A text file a click in a pane named, as an editor wants it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClickedFile {
    pub(crate) pane: PaneId,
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
    let session = file.pane;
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
        if selected_worktree_id(cx) != Some(&worktree) {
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
            let is_on_host = saved.host_of(id)?.remote_name() == host;
            (is_on_host && !path.is_empty()).then(|| (id.clone(), path.to_owned()))
        })
        .max_by_key(|(id, _)| id.components().count())
}

#[cfg(test)]
mod tests {
    use multishell_core::store::WorkspaceStore;

    use super::*;

    fn store_with(projects: &[(&str, Option<&str>, &[&str])]) -> WorkspaceStore {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        for (project, host, others) in projects {
            crate::workspace_state::add_project_for_test(
                &mut store,
                Path::new(project),
                *host,
                others,
            );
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
}
