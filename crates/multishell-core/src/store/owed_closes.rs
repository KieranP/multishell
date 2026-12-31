//! The shells that panes closed here leave on other hosts, each owed a close until its host has
//! answered one. See docs/develop/daemon/remote-hosts.md.

use super::WorkspaceStore;
use crate::model::session::{OwedClose, TerminalSession};
use crate::model::workspace::SavedWorkspace;
use crate::shared::id::PaneId;

impl WorkspaceStore {
    /// For a shell that may have started as its pane was closed; whether it was not owed one yet.
    pub fn owe_close(&mut self, host: &str, session: PaneId) -> bool {
        let owed = &mut self.workspace.owed_closes;
        let is_owed = owed.iter().any(|it| it.session_id == session);
        if is_owed || self.workspace.sessions.iter().any(|it| it.id == session) {
            return false;
        }
        owed.push(OwedClose {
            host: host.to_owned(),
            session_id: session,
        });
        true
    }

    pub fn forget_answered_closes(&mut self, answered: &[PaneId]) {
        self.workspace
            .owed_closes
            .retain(|it| !answered.contains(&it.session_id));
    }
}

/// A session leaves the store here or by `replace_session`.
pub(super) fn end_sessions(
    workspace: &mut SavedWorkspace,
    host: Option<&str>,
    is_ending: impl Fn(&TerminalSession) -> bool,
) {
    let ending = workspace.sessions.iter().filter(|it| is_ending(it));
    let ending = ending.map(|it| it.id).collect();
    owe_closes(workspace, host, ending);
    workspace.sessions.retain(|it| !is_ending(it));
}

/// `replacement` where the session `id` was, which ends as one leaving does.
pub(super) fn replace_session(
    workspace: &mut SavedWorkspace,
    host: Option<&str>,
    id: PaneId,
    replacement: TerminalSession,
) {
    let Some(session) = workspace.sessions.iter_mut().find(|it| it.id == id) else {
        return;
    };
    *session = replacement;
    owe_closes(workspace, host, vec![id]);
}

/// None on this machine. One whose program has ended is owed too, as the host's daemon keeps its
/// screen until then.
fn owe_closes(workspace: &mut SavedWorkspace, host: Option<&str>, ending: Vec<PaneId>) {
    let Some(host) = host else {
        return;
    };
    let owed = ending.into_iter().map(|session_id| OwedClose {
        host: host.to_owned(),
        session_id,
    });
    workspace.owed_closes.extend(owed);
}

#[cfg(test)]
mod tests {
    use crate::model::project::ProjectId;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use multishell_test_support::scratch::scratch_dir;

    use super::*;
    use crate::model::tabs::TerminalTab;
    use crate::model::worktree::{Worktree, WorktreeId};
    use crate::shared::layout::SplitAxis;
    use crate::store::StateFile;
    use crate::store::tests::NO_FILE;

    const PROJECT: &str = "/srv/demo";
    const FEATURE: &str = "/srv/feature";
    const HOST: &str = "box";

    fn worktrees(folders: &[&str]) -> Vec<Worktree> {
        let listed = folders.iter().map(Path::new);
        listed
            .map(|it| Worktree::new(it, ProjectId::new(PROJECT), "a".to_owned()))
            .collect()
    }

    /// A tab split in two in the feature worktree.
    fn store_on(host: Option<&str>, file: PathBuf) -> (WorkspaceStore, TerminalTab) {
        let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(file));
        store.add_project(Path::new(PROJECT), host);
        let listed = worktrees(&[PROJECT, FEATURE]);
        store.replace_worktrees(listed, &ProjectId::new(PROJECT), &BTreeSet::new());
        let tab = store
            .open_tab(&WorktreeId::new(FEATURE), None, None)
            .unwrap();
        store.split_focused_pane(tab.id, SplitAxis::Horizontal);
        let tab = store.workspace().tab(tab.id).unwrap().clone();
        (store, tab)
    }

    fn unsaved_store_on(host: Option<&str>) -> (WorkspaceStore, TerminalTab) {
        store_on(host, NO_FILE.into())
    }

    fn owed(sessions: &[PaneId]) -> Vec<OwedClose> {
        let owed = |session: &PaneId| OwedClose {
            host: HOST.to_owned(),
            session_id: *session,
        };
        sessions.iter().map(owed).collect()
    }

    #[test]
    fn each_way_a_pane_leaves_owes_its_host_a_close_and_this_machine_none() {
        type Leaving = fn(&mut WorkspaceStore, &TerminalTab);
        let every_pane: [Leaving; 3] = [
            |store, tab| store.close_tab(tab.id),
            |store, _| drop(store.remove_project(&ProjectId::new(PROJECT))),
            |store, _| {
                let left = worktrees(&[PROJECT]);
                store.replace_worktrees(left, &ProjectId::new(PROJECT), &BTreeSet::new());
            },
        ];
        for leave in every_pane {
            let (mut store, tab) = unsaved_store_on(Some(HOST));
            leave(&mut store, &tab);
            assert!(store.workspace().sessions.is_empty());
            assert_eq!(store.workspace().owed_closes, owed(&tab.session_ids()));

            let (mut store, tab) = unsaved_store_on(None);
            leave(&mut store, &tab);
            assert!(store.workspace().sessions.is_empty());
            assert!(store.workspace().owed_closes.is_empty());
        }

        let (mut store, tab) = unsaved_store_on(Some(HOST));
        store.close_session(tab.focused_session_id);
        let closed = owed(&[tab.focused_session_id]);
        assert_eq!(store.workspace().owed_closes, closed);
    }

    #[test]
    fn an_action_run_again_owes_its_host_a_close_of_the_run_it_replaces() {
        for (host, owes) in [(Some(HOST), true), (None, false)] {
            let (mut store, _) = unsaved_store_on(host);
            let ran_in = store
                .open_action_tab(&WorktreeId::new(FEATURE), "Serve")
                .unwrap();
            let replaced = ran_in.focused_session_id;

            store.replace_action_session(replaced).unwrap();

            let expected = if owes { owed(&[replaced]) } else { Vec::new() };
            assert_eq!(store.workspace().owed_closes, expected);
        }
    }

    #[test]
    fn a_path_a_project_here_lists_too_stays_the_hosts_and_its_close_is_owed_there() {
        let (mut store, tab) = unsaved_store_on(Some(HOST));
        let here = &ProjectId::new("/srv/other");
        store.add_project(here, None);
        let same_path = Worktree::new(Path::new(FEATURE), here.clone(), "b".to_owned());
        store.replace_worktrees(vec![same_path], here, &BTreeSet::new());
        let one_more = worktrees(&[PROJECT, FEATURE, "/srv/third"]);
        store.replace_worktrees(one_more, &ProjectId::new(PROJECT), &BTreeSet::new());

        store.close_tab(tab.id);

        assert_eq!(store.workspace().worktrees_of(here).count(), 0);
        assert_eq!(store.workspace().owed_closes, owed(&tab.session_ids()));
    }

    #[test]
    fn a_tab_moved_to_another_worktree_owes_nothing() {
        let (mut store, tab) = unsaved_store_on(Some(HOST));

        assert!(store.move_tab_to_worktree(tab.id, &WorktreeId::new(PROJECT)));

        assert!(store.workspace().owed_closes.is_empty());
    }

    #[test]
    fn a_close_is_owed_across_a_relaunch_until_it_is_answered() {
        let folder = scratch_dir("owed-closes");
        let file = folder.path().join("state.json");
        let (mut store, tab) = store_on(Some(HOST), file.clone());
        let sessions = tab.session_ids();
        store.remove_project(&ProjectId::new(PROJECT));
        store.save().unwrap();

        let (mut relaunched, _) = WorkspaceStore::restored_from(StateFile::new(file.clone()));
        let owed_then = relaunched.workspace().owed_closes.clone();
        relaunched.forget_answered_closes(&sessions[..1]);
        relaunched.save().unwrap();
        let (last, _) = WorkspaceStore::restored_from(StateFile::new(file));

        assert_eq!(owed_then, owed(&sessions));
        assert_eq!(last.workspace().owed_closes, owed(&sessions[1..]));
    }

    #[test]
    fn a_close_is_owed_once_and_never_for_a_pane_still_open() {
        let (mut store, tab) = unsaved_store_on(Some(HOST));
        let closed = PaneId::new();

        assert!(!store.owe_close(HOST, tab.focused_session_id));
        assert!(store.owe_close(HOST, closed));
        assert!(!store.owe_close(HOST, closed));

        assert_eq!(store.workspace().owed_closes, owed(&[closed]));
    }

    #[test]
    fn a_damaged_files_owed_close_never_ends_the_shell_of_an_open_pane() {
        let folder = scratch_dir("owed-closes");
        let file = folder.path().join("state.json");
        let (mut store, tab) = store_on(Some(HOST), file.clone());
        let closed = PaneId::new();
        store.workspace.owed_closes = owed(&[tab.focused_session_id, closed, closed]);
        store.save().unwrap();

        let (restored, _) = WorkspaceStore::restored_from(StateFile::new(file));

        assert_eq!(restored.workspace().owed_closes, owed(&[closed]));
    }
}
