//! What a click on a folder's or a file's row does, and the helper's
//! `files expand`. See docs/design/files/panel.md.

use gpui::Context;
use multishell_platform::beep;

use super::file_tree::FileTreeRow;
use super::panel_page::PanelPage;
use super::{FileOpening, FilesPanel, FilesPanelEvent};

impl FilesPanel {
    /// Opens or shuts a folder row as its chevron does; an ignored folder is
    /// read from disk each time it opens, its last rows shown meanwhile.
    fn toggle_folder(&mut self, row: &FileTreeRow, page: PanelPage, cx: &mut Context<FilesPanel>) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        let path = row.path.clone();
        state.built_rows = None;
        match page {
            PanelPage::Changes => {
                if !state.collapsed.remove(&path) {
                    state.collapsed.insert(path);
                }
            }
            _ => {
                if !state.expanded.remove(&path) {
                    state.expanded.insert(path.clone());
                    if row.is_repository {
                        self.read_repository(worktree.clone(), path.clone(), cx);
                    }
                    if row.is_ignored {
                        self.read_folders_shown_by_opening(&worktree, path, cx);
                    }
                    self.read_owed_folders(cx);
                }
            }
        }
        cx.notify();
    }

    /// The helper's `files expand` and `collapse`; `false` where no folder row
    /// has the path.
    pub(crate) fn set_folder_expanded(
        &mut self,
        path: &str,
        expanded: bool,
        cx: &mut Context<FilesPanel>,
    ) -> bool {
        let Some(page) = Self::shown_page(cx) else {
            return false;
        };
        let rows = self.rows(page, cx);
        let Some(row) = rows.iter().find(|row| row.is_folder && row.path == path) else {
            return false;
        };
        if row.is_expanded != expanded {
            self.toggle_folder(row, page, cx);
        }
        true
    }

    pub(super) fn click_row(
        &mut self,
        row: &FileTreeRow,
        page: PanelPage,
        cx: &mut Context<FilesPanel>,
    ) {
        if row.is_folder {
            self.toggle_folder(row, page, cx);
            return;
        }
        let Some(worktree) = self.worktree.clone() else {
            return;
        };
        if !row.is_openable && page != PanelPage::Changes {
            beep(cx);
            return;
        }
        cx.emit(FilesPanelEvent::OpenFile(FileOpening {
            worktree,
            path: row.path.clone(),
            line: None,
            found: None,
            page,
        }));
    }
}
