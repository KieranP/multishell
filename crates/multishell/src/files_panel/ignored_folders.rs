//! Reads the open folders git ignores from disk, one level each, and again as
//! files change in them; see docs/design/files/panel.md.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use gpui::{App, Context, Task};
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::ClientError;
use multishell_git::{FolderContents, FolderEntry};

use super::FilesPanel;
use super::pane_toggle::PanelPage;
use super::worktree_panel::WorktreePanel;
use crate::app::log_error;
use crate::files::{FilesChanged, ReadPace};
use crate::git_state;
use crate::hosts::Hosts;

/// The open ignored folders changed since they were read, read again together
/// once a burst has settled and the last read's rest is over.
#[derive(Default)]
pub(super) struct OwedFolders {
    folders: BTreeSet<String>,
    pause: Option<Task<()>>,
    pace: ReadPace,
}

impl OwedFolders {
    /// The pace stays, so forgetting never brings the next read forward.
    pub(super) fn forget(&mut self) {
        self.folders.clear();
        self.pause = None;
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.pause.is_none()
    }
}

/// Whether what `folder` holds may have moved. A change is told as the folder holding it,
/// a few names by their own path, so a path that is a folder in it changed further down.
fn moves_what_it_holds(
    change: &FilesChanged,
    worktree: &WorktreeId,
    folder: &str,
    linked_path: Option<&str>,
    entries: &[FolderEntry],
) -> bool {
    let is_a_folder_in_it = |name: &str| entries.iter().any(|it| it.is_folder && it.name == name);
    let is_entry_told_in = |folder: &str, path: &str| {
        let below = match folder {
            "" => Some(path),
            _ => path
                .strip_prefix(folder)
                .and_then(|it| it.strip_prefix('/')),
        };
        below.is_some_and(|name| !name.contains('/') && !is_a_folder_in_it(name))
    };
    [Some(folder), linked_path]
        .into_iter()
        .flatten()
        .any(|folder| {
            let mut told = change.paths.iter().flatten();
            change.touches(worktree, folder)
                || change.worktree == *worktree && told.any(|path| is_entry_told_in(folder, path))
        })
}

/// Not while the panel is shut or turned to another page, or its window covered.
fn is_files_page_on_screen(cx: &App) -> bool {
    FilesPanel::shown_page(cx) == Some(PanelPage::Files) && git_state::reads_shown_tabs(cx)
}

impl WorktreePanel {
    fn owed_drawn_folders(&self) -> Vec<String> {
        let owed = &self.owed_folders.folders;
        if owed.is_empty() {
            return Vec::new();
        }
        let mut drawn = self.drawn_ignored_folders();
        drawn.retain(|it| owed.contains(it));
        drawn
    }
}

impl FilesPanel {
    pub(super) fn follow_files_changed(
        &mut self,
        change: &FilesChanged,
        cx: &mut Context<FilesPanel>,
    ) {
        let shown = self.shown_state_mut();
        let Some((worktree, state)) = shown.filter(|(shown, _)| *shown == change.worktree) else {
            return;
        };
        for folder in state.followed_ignored_folders() {
            let last_read = state.read_folders.get(&folder);
            let linked_path = state.linked_folders.get(&folder).map(String::as_str);
            let entries = last_read.map_or(&[][..], |it| &it.entries);
            if moves_what_it_holds(change, &worktree, &folder, linked_path, entries) {
                state.owed_folders.folders.insert(folder);
            }
        }
        self.read_owed_folders(cx);
    }

    /// Off screen they stay owed, as does one a shut plain folder hides. One batch is read at a
    /// time, and its landing asks again.
    pub(super) fn read_owed_folders(&mut self, cx: &mut Context<FilesPanel>) {
        let is_on_screen = is_files_page_on_screen(cx);
        let Some((_, state)) = self.shown_state_mut().filter(|_| is_on_screen) else {
            return;
        };
        let owed = &state.owed_folders;
        if owed.pause.is_some()
            || !state.folder_reads.is_empty()
            || state.owed_drawn_folders().is_empty()
        {
            return;
        }
        let wait = owed.pace.wait();
        state.owed_folders.pause = Some(cx.spawn(async move |panel, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = panel.update(cx, |panel, cx| panel.read_owed_after_the_pause(cx));
        }));
    }

    fn read_owed_after_the_pause(&mut self, cx: &mut Context<FilesPanel>) {
        let is_on_screen = is_files_page_on_screen(cx);
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        state.owed_folders.pause = None;
        if !is_on_screen {
            return;
        }
        for folder in state.owed_drawn_folders() {
            self.read_folder(worktree.clone(), folder, cx);
        }
    }

    /// The folder, and those inside it left open, which nothing followed while it was shut.
    pub(super) fn read_folders_shown_by_opening(
        &mut self,
        worktree: &WorktreeId,
        folder: String,
        cx: &mut Context<FilesPanel>,
    ) {
        let inside = format!("{folder}/");
        let drawn = self
            .worktrees
            .get(worktree)
            .map(WorktreePanel::drawn_ignored_folders);
        self.read_folder(worktree.clone(), folder, cx);
        for shown in drawn
            .into_iter()
            .flatten()
            .filter(|it| it.starts_with(&inside))
        {
            self.read_folder(worktree.clone(), shown, cx);
        }
    }

    /// One level of an ignored folder, which git lists as a single entry.
    pub(super) fn read_folder(
        &mut self,
        worktree: WorktreeId,
        folder: String,
        cx: &mut Context<FilesPanel>,
    ) {
        let client = Hosts::of_worktree(&worktree, cx);
        let (Some(client), Some(state)) = (client, self.worktrees.get_mut(&worktree)) else {
            return;
        };
        let reading = client.read_folder(worktree.to_path_buf(), folder.clone());
        let started = Instant::now();
        let read_folder = folder.clone();
        let task = cx.spawn(async move |panel, cx| {
            let read = reading.await;
            let _gone = panel.update(cx, |panel, cx| {
                panel.land_folder(&worktree, read_folder, started.elapsed(), read, cx);
            });
        });
        state.owed_folders.folders.remove(&folder);
        state.folder_reads.insert(folder, task);
    }

    pub(super) fn land_folder(
        &mut self,
        worktree: &WorktreeId,
        folder: String,
        cost: Duration,
        read: Result<FolderContents, ClientError>,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        state.folder_reads.remove(&folder);
        // A host gone takes up to a minute to notice, which is not what its folder costs.
        if !matches!(read, Err(ClientError::Disconnected)) {
            state.owed_folders.pace.note_read(cost);
        }
        match read {
            Ok(contents) => {
                if state.take_folder_contents(folder, contents) {
                    cx.notify();
                }
            }
            Err(error) => log_error("reading an ignored folder", &error),
        }
        self.read_owed_folders(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_the_worktrees_top_follows_the_files_there() {
        let worktree = WorktreeId::new("/repos/demo");
        let moves = |path: &str| {
            let change = FilesChanged {
                worktree: worktree.clone(),
                paths: Some(vec![path.to_owned()]),
            };
            moves_what_it_holds(&change, &worktree, "node_modules/top", Some(""), &[])
        };

        assert!(moves("a.txt"));
        assert!(!moves("src/a.txt"));
    }
}
