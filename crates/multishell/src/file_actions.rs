//! What a file or folder of a worktree offers, in a Files panel row's menu and
//! a file tab's alike.

use std::path::Path;

use gpui::{App, Context};
use multishell_core::model::worktree::WorktreeId;
use multishell_ui::clipboard::copy_text;
use multishell_ui::components::context_menu::ContextMenuItem;

use crate::editor_launch::open_file_in_editor;
use crate::hosts::is_on_this_machine;
use crate::words::t;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileMenuEntry {
    OpenInEditor,
    RevealInFileBrowser,
    CopyPath,
    Separator,
}

/// An editor and the file browser can open only a path on this machine.
fn file_menu_entries(is_on_this_machine: bool) -> Vec<FileMenuEntry> {
    let mut entries = Vec::new();
    if is_on_this_machine {
        entries.extend([
            FileMenuEntry::OpenInEditor,
            FileMenuEntry::RevealInFileBrowser,
            FileMenuEntry::Separator,
        ]);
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
    saved_workspace(cx)?.worktree(worktree)?;
    let absolute = worktree.join(path);
    let item = |label: String, act: fn(&WorktreeId, &Path, &mut App)| {
        let (worktree, absolute) = (worktree.clone(), absolute.clone());
        ContextMenuItem::new(
            label,
            cx.listener(move |view, _, _, cx| {
                *menu_of(view) = None;
                act(&worktree, &absolute, cx);
                cx.notify();
            }),
        )
    };
    let items = file_menu_entries(is_on_this_machine(worktree, cx))
        .into_iter()
        .map(|entry| match entry {
            FileMenuEntry::Separator => ContextMenuItem::Separator,
            FileMenuEntry::OpenInEditor => {
                item(t!("action-open-in-editor"), |worktree, path, cx| {
                    open_file_in_editor(worktree, path, None, cx);
                })
            }
            FileMenuEntry::RevealInFileBrowser => {
                item(reveal_in_file_browser_label(), |_, path, cx| {
                    multishell_platform::reveal_in_file_browser(path, cx)
                })
            }
            FileMenuEntry::CopyPath => {
                item(t!("action-copy-path"), |_, path, cx| copy_path(path, cx))
            }
        })
        .collect();
    Some(items)
}

/// Reveal's menu label, named for the system's file browser.
pub(crate) fn reveal_in_file_browser_label() -> String {
    if cfg!(target_os = "macos") {
        t!("action-reveal-in-finder")
    } else {
        t!("action-reveal-in-file-manager")
    }
}

pub(crate) fn copy_path(path: &Path, cx: &mut App) {
    copy_text(path.display().to_string(), cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_on_this_machine_offers_the_editor_and_its_file_browser_before_copy_path() {
        assert_eq!(
            file_menu_entries(true),
            [
                FileMenuEntry::OpenInEditor,
                FileMenuEntry::RevealInFileBrowser,
                FileMenuEntry::Separator,
                FileMenuEntry::CopyPath
            ]
        );
        assert_eq!(file_menu_entries(false), [FileMenuEntry::CopyPath]);
    }
}
