//! What a file or folder of a worktree offers, in a Files panel row's menu and
//! a file tab's alike, as Swift's FileActions did.

use std::path::Path;

use gpui::{App, ClipboardItem, Context};
use multishell_core::model::worktree::WorktreeId;

use crate::components::context_menu::ContextMenuItem;
use crate::hosts::host_of_project;
use crate::platform;
use crate::words::t;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileMenuEntry {
    RevealInFileBrowser,
    CopyPath,
    Separator,
}

/// The file browser can show only a path on this machine.
fn file_menu_entries(is_on_this_machine: bool) -> Vec<FileMenuEntry> {
    let mut entries = Vec::new();
    if is_on_this_machine {
        entries.extend([FileMenuEntry::RevealInFileBrowser, FileMenuEntry::Separator]);
    }
    entries.push(FileMenuEntry::CopyPath);
    entries
}

/// The items for `path`, relative to `worktree`, in the menu the view keeps in
/// `menu_of`, which each closes. `None` once the worktree is gone.
pub(crate) fn file_menu_items<V: 'static, M: 'static>(
    worktree: &WorktreeId,
    path: &str,
    menu_of: fn(&mut V) -> &mut Option<M>,
    cx: &Context<V>,
) -> Option<Vec<ContextMenuItem>> {
    let project = &saved_workspace(cx)?.worktree(worktree)?.project_id;
    let is_on_this_machine = host_of_project(project, cx).is_none();
    let absolute = worktree.join(path);
    let item = |label: String, act: fn(&Path, &mut App)| {
        let absolute = absolute.clone();
        ContextMenuItem::new(
            label,
            cx.listener(move |view, _, _, cx| {
                *menu_of(view) = None;
                act(&absolute, cx);
                cx.notify();
            }),
        )
    };
    let items = file_menu_entries(is_on_this_machine)
        .into_iter()
        .map(|entry| match entry {
            FileMenuEntry::Separator => ContextMenuItem::Separator,
            FileMenuEntry::RevealInFileBrowser => item(
                platform::reveal_in_file_browser_label(),
                platform::reveal_in_file_browser,
            ),
            FileMenuEntry::CopyPath => item(t!("action-copy-path"), copy_path),
        })
        .collect();
    Some(items)
}

pub(crate) fn copy_path(path: &Path, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_on_this_machine_offers_its_file_browser_then_copy_path() {
        assert_eq!(
            file_menu_entries(true),
            [
                FileMenuEntry::RevealInFileBrowser,
                FileMenuEntry::Separator,
                FileMenuEntry::CopyPath
            ]
        );
        assert_eq!(file_menu_entries(false), [FileMenuEntry::CopyPath]);
    }
}
