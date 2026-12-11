//! A file or folder row's context menu, on the Files, Changes and Search pages
//! alike, as Swift's FileActions offered it.

use gpui::{ClipboardItem, Context, Pixels, Point};
use multishell_core::model::worktree::WorktreeId;

use super::FilesPanel;
use crate::components::context_menu::{ContextMenuItem, ViewAction};
use crate::platform;
use crate::words::t;

/// The row whose menu is open, and where the click that opened it fell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowMenu {
    pub(crate) path: String,
    pub(crate) position: Point<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowMenuEntry {
    RevealInFileBrowser,
    CopyPath,
    Separator,
}

/// The file browser can show only a path on this machine.
fn row_menu_entries(is_on_this_machine: bool) -> Vec<RowMenuEntry> {
    let mut entries = Vec::new();
    if is_on_this_machine {
        entries.extend([RowMenuEntry::RevealInFileBrowser, RowMenuEntry::Separator]);
    }
    entries.push(RowMenuEntry::CopyPath);
    entries
}

impl FilesPanel {
    pub(super) fn row_menu_items(
        &self,
        worktree: &WorktreeId,
        path: &str,
        is_on_this_machine: bool,
        cx: &Context<FilesPanel>,
    ) -> Vec<ContextMenuItem> {
        let absolute = worktree.join(path);
        let item = |label: String, act: ViewAction<FilesPanel>| {
            ContextMenuItem::new(
                label,
                cx.listener(move |panel, _, window, cx| {
                    panel.row_menu = None;
                    act(panel, window, cx);
                    cx.notify();
                }),
            )
        };
        row_menu_entries(is_on_this_machine)
            .into_iter()
            .map(|entry| {
                let absolute = absolute.clone();
                match entry {
                    RowMenuEntry::Separator => ContextMenuItem::Separator,
                    RowMenuEntry::RevealInFileBrowser => item(
                        platform::reveal_in_file_browser_label(),
                        Box::new(move |_, _, cx| cx.reveal_path(&absolute)),
                    ),
                    RowMenuEntry::CopyPath => item(
                        t!("action-copy-path"),
                        Box::new(move |_, _, cx| {
                            let text = absolute.display().to_string();
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }),
                    ),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_on_this_machine_offers_its_file_browser_then_copy_path() {
        assert_eq!(
            row_menu_entries(true),
            [
                RowMenuEntry::RevealInFileBrowser,
                RowMenuEntry::Separator,
                RowMenuEntry::CopyPath
            ]
        );
        assert_eq!(row_menu_entries(false), [RowMenuEntry::CopyPath]);
    }
}
