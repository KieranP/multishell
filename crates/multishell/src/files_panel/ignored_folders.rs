//! Reads the open folders git ignores from disk, one level each; see
//! docs/design/files/panel.md.

use std::time::{Duration, Instant};

use gpui::Context;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::ClientError;
use multishell_git::{FolderContents, FolderEntry};

use super::FilesPanel;
use super::followed_folders::FollowedKind;
use crate::app::log_error;
use crate::files::{FilesChanged, one_spelling, path_inside};
use crate::hosts::Hosts;

/// Whether what `folder` holds may have moved. A change is told as the folder holding it,
/// a few names by their own path, so a path that is a folder in it changed further down.
pub(super) fn moves_what_it_holds(
    change: &FilesChanged,
    worktree: &WorktreeId,
    folder: &str,
    linked_path: Option<&str>,
    entries: &[FolderEntry],
) -> bool {
    let is_a_folder_in_it = |name: &str| {
        let mut folders = entries.iter().filter(|it| it.is_folder);
        folders.any(|it| one_spelling(&it.name) == name)
    };
    let is_entry_told_in = |folder: &str, path: &str| {
        path_inside(folder, path)
            .is_some_and(|name| !name.contains('/') && !is_a_folder_in_it(name))
    };
    [Some(folder), linked_path]
        .into_iter()
        .flatten()
        .any(|folder| {
            let folder = &*one_spelling(folder);
            let mut told = change.paths.iter().flatten();
            change.touches(worktree, folder)
                || change.worktree == *worktree && told.any(|path| is_entry_told_in(folder, path))
        })
}

impl FilesPanel {
    /// The folder, and those inside it left open, which nothing followed while it was shut.
    pub(super) fn read_folders_shown_by_opening(
        &mut self,
        worktree: &WorktreeId,
        folder: String,
        cx: &mut Context<FilesPanel>,
    ) {
        let drawn = self
            .worktrees
            .get(worktree)
            .map(|state| state.drawn_folders(FollowedKind::Ignored));
        self.read_folder(worktree.clone(), folder.clone(), cx);
        for shown in drawn
            .into_iter()
            .flatten()
            .filter(|it| path_inside(&folder, it).is_some())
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
        state.ignored_folders.reads.begin(folder, task);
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
        let reads = &mut state.ignored_folders.reads;
        reads.note_answered(&folder, cost, &read);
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

    #[cfg(target_os = "macos")]
    #[test]
    fn a_change_told_by_both_spellings_of_a_folder_inside_does_not_read_the_one_around_it_again() {
        let worktree = WorktreeId::new("/repos/demo");
        let told = ["dist/cafe\u{301}", "dist/caf\u{e9}"].map(str::to_owned);
        let change = FilesChanged::new(worktree.clone(), Some(told.to_vec()));
        let inside = FolderEntry {
            name: "cafe\u{301}".to_owned(),
            is_folder: true,
        };

        let moves = moves_what_it_holds(&change, &worktree, "dist", None, &[inside]);

        assert!(!moves);
    }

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
