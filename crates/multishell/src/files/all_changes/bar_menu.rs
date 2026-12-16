//! The menu the All changes bar ends in, as a file tab's bar ends in its
//! file's: it collapses or expands every file. See
//! Docs/design/files/all-changes-tab.md.

use std::collections::HashSet;

use gpui::Context;

use super::{AllChangesTab, ChangedFile};

/// The bar's menu, open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenBarMenu;

/// Every file is collapsed, so the menu's item expands them all; with no
/// file it has nothing to do.
fn is_every_file_collapsed(files: &[ChangedFile], collapsed: &HashSet<String>) -> bool {
    !files.is_empty()
        && files
            .iter()
            .all(|file| collapsed.contains(&file.change.path))
}

impl AllChangesTab {
    pub(crate) fn expands_all(&self) -> bool {
        is_every_file_collapsed(&self.files, &self.collapsed)
    }

    pub(crate) fn toggle_bar_menu(&mut self, cx: &mut Context<AllChangesTab>) {
        self.bar_menu = match self.bar_menu {
            Some(_) => None,
            None => Some(OpenBarMenu),
        };
        cx.notify();
    }

    /// Expands every file once all are collapsed, else collapses them all.
    pub(crate) fn toggle_every_file_collapsed(&mut self, cx: &mut Context<AllChangesTab>) {
        if self.expands_all() {
            self.collapsed.clear();
        } else {
            self.collapsed = self
                .files
                .iter()
                .map(|file| file.change.path.clone())
                .collect();
        }
        self.bar_menu = None;
        self.stepped = None;
        self.rebuild(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Content;
    use super::*;
    use crate::files_panel::ListedChange;
    use multishell_daemon::ChangeKind;

    fn files(paths: &[&str]) -> Vec<ChangedFile> {
        paths
            .iter()
            .map(|path| ChangedFile {
                change: ListedChange {
                    path: (*path).to_owned(),
                    kind: ChangeKind::Modified,
                    lines: None,
                },
                content: Content::Unread,
                is_file_gone: false,
            })
            .collect()
    }

    #[test]
    fn the_menu_expands_only_once_every_file_is_collapsed() {
        let files = files(&["a.rs", "b.rs"]);
        let some: HashSet<String> = ["a.rs".to_owned()].into();
        let all: HashSet<String> = ["a.rs".to_owned(), "b.rs".to_owned()].into();

        assert!(!is_every_file_collapsed(&files, &some));
        assert!(is_every_file_collapsed(&files, &all));
    }

    #[test]
    fn with_no_file_the_menu_offers_collapse() {
        assert!(!is_every_file_collapsed(&[], &HashSet::new()));
    }
}
