//! Reads the open folders the worktree's own list says nothing of again as files change in them:
//! those git ignores, and repositories of their own. See docs/design/files/panel.md.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Task};
use multishell_daemon::ClientError;

use super::FilesPanel;
use super::file_tree::folder_and_those_above;
use super::ignored_folders::moves_what_it_holds;
use super::panel_page::PanelPage;
use super::worktree_panel::WorktreePanel;
use crate::files::{FilesChanged, ReadPace};
use crate::workspace::reads_shown_tabs;

/// The open folders of one kind, and what each was last read to hold.
pub(super) struct FollowedFolders<Contents> {
    pub(super) contents: HashMap<String, Arc<Contents>>,
    pub(super) reads: FolderReads,
}

impl<Contents> Default for FollowedFolders<Contents> {
    fn default() -> FollowedFolders<Contents> {
        FollowedFolders {
            contents: HashMap::new(),
            reads: FolderReads::default(),
        }
    }
}

impl<Contents> FollowedFolders<Contents> {
    pub(super) fn forget(&mut self) {
        self.contents.clear();
        self.reads.forget();
    }
}

/// Those under way, and the folders changed since theirs, read again together
/// once a burst has settled and the last read's rest is over.
#[derive(Default)]
pub(super) struct FolderReads {
    /// Each dropped as its folder is read again.
    pub(super) under_way: HashMap<String, Task<()>>,
    owed: BTreeSet<String>,
    /// Left to the next list or a change in them, or one that keeps failing is read without end.
    failed: BTreeSet<String>,
    pause: Option<Task<()>>,
    pace: ReadPace,
}

impl FolderReads {
    /// The pace stays, so forgetting never brings the next read forward.
    pub(super) fn forget(&mut self) {
        self.under_way.clear();
        self.owed.clear();
        self.failed.clear();
        self.pause = None;
    }

    pub(super) fn keep_only(&mut self, is_kept: impl Fn(&String) -> bool) {
        self.under_way.retain(|folder, _| is_kept(folder));
        self.owed.retain(&is_kept);
        self.failed.retain(is_kept);
    }

    pub(super) fn is_out_of_date(&self, folder: &str) -> bool {
        self.owed.contains(folder) || self.failed.contains(folder)
    }

    pub(super) fn out_of_date(&self) -> impl Iterator<Item = &String> {
        self.owed.iter().chain(&self.failed)
    }

    fn owe(&mut self, folder: String) {
        self.owed.insert(folder);
    }

    pub(super) fn begin(&mut self, folder: String, read: Task<()>) {
        self.owed.remove(&folder);
        self.failed.remove(&folder);
        self.under_way.insert(folder, read);
    }

    pub(super) fn note_answered<T>(
        &mut self,
        folder: &str,
        cost: Duration,
        read: &Result<T, ClientError>,
    ) {
        self.under_way.remove(folder);
        if read.is_err() {
            self.failed.insert(folder.to_owned());
        }
        self.pace.note_answered(cost, read);
    }

    #[cfg(test)]
    pub(super) fn is_not_paused(&self) -> bool {
        self.pause.is_none()
    }

    #[cfg(test)]
    pub(super) fn has_none_left(&self) -> bool {
        self.under_way.is_empty() && self.owed.is_empty() && self.pause.is_none()
    }
}

/// Each kind keeps its own pace, a repository costing git a status and an ignored folder one
/// level of the disk.
#[derive(Clone, Copy)]
pub(super) enum FollowedKind {
    Ignored,
    Repository,
}

/// Not while the panel is shut or turned to another page, or its window covered.
fn is_files_page_on_screen(cx: &App) -> bool {
    FilesPanel::shown_page(cx) == Some(PanelPage::Files) && reads_shown_tabs(cx)
}

impl WorktreePanel {
    fn reads(&mut self, kind: FollowedKind) -> &mut FolderReads {
        match kind {
            FollowedKind::Ignored => &mut self.ignored_folders.reads,
            FollowedKind::Repository => &mut self.repositories.reads,
        }
    }

    pub(super) fn is_reading_folders(&self) -> bool {
        !self.ignored_folders.reads.under_way.is_empty()
            || !self.repositories.reads.under_way.is_empty()
    }

    /// Those followed whose files the Files page lists now.
    pub(super) fn drawn_folders(&self, kind: FollowedKind) -> Vec<String> {
        let mut drawn = match kind {
            FollowedKind::Ignored => self.followed_ignored_folders(),
            FollowedKind::Repository => self.followed_repositories(),
        };
        if self.filter.is_empty() {
            drawn.retain(|it| folder_and_those_above(it).all(|it| self.expanded.contains(it)));
        }
        drawn
    }

    fn owed_drawn_folders(&mut self, kind: FollowedKind) -> Vec<String> {
        if self.reads(kind).owed.is_empty() {
            return Vec::new();
        }
        let mut drawn = self.drawn_folders(kind);
        let owed = &self.reads(kind).owed;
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
            let last_read = state.ignored_folders.contents.get(&folder);
            let linked_path = state.linked_folders.get(&folder).map(String::as_str);
            let entries = last_read.map_or(&[][..], |it| &it.entries);
            if moves_what_it_holds(change, &worktree, &folder, linked_path, entries) {
                state.ignored_folders.reads.owe(folder);
            }
        }
        for folder in state.followed_repositories() {
            if change.touches_any_file_in(&worktree, &folder) {
                state.repositories.reads.owe(folder);
            }
        }
        self.read_owed_folders(cx);
    }

    /// Off screen they stay owed, as does one a shut plain folder hides. One batch of a kind is
    /// read at a time, and its landing asks again.
    pub(super) fn read_owed_folders(&mut self, cx: &mut Context<FilesPanel>) {
        let is_on_screen = is_files_page_on_screen(cx);
        let Some((_, state)) = self.shown_state_mut().filter(|_| is_on_screen) else {
            return;
        };
        for kind in [FollowedKind::Ignored, FollowedKind::Repository] {
            let reads = state.reads(kind);
            if reads.pause.is_some()
                || !reads.under_way.is_empty()
                || state.owed_drawn_folders(kind).is_empty()
            {
                continue;
            }
            let reads = state.reads(kind);
            let wait = reads.pace.wait();
            reads.pause = Some(cx.spawn(async move |panel, cx| {
                cx.background_executor().timer(wait).await;
                let _gone = panel.update(cx, |panel, cx| panel.read_owed_after_the_pause(kind, cx));
            }));
        }
    }

    fn read_owed_after_the_pause(&mut self, kind: FollowedKind, cx: &mut Context<FilesPanel>) {
        let is_on_screen = is_files_page_on_screen(cx);
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        state.reads(kind).pause = None;
        if !is_on_screen {
            return;
        }
        for folder in state.owed_drawn_folders(kind) {
            match kind {
                FollowedKind::Ignored => self.read_folder(worktree.clone(), folder, cx),
                FollowedKind::Repository => self.read_repository(worktree.clone(), folder, cx),
            }
        }
    }
}
