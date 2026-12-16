//! What a file shows in place of its text, and the button beside it: an
//! editor for a file this app cannot draw, its own tab for one All changes does not.

use gpui::{Div, SharedString, Stateful, prelude::*};
use multishell_core::model::worktree::WorktreeId;

use super::file_tab::byte_size;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::filled_button::{FilledButtonColors, filled_button};
use crate::editor_launch::open_file_in_editor;
use crate::metrics::Metrics;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace::open_file_in_tab;

const OPEN_IN_EDITOR_SELECTOR: &str = "notice-open-in-editor";
const OPEN_FILE_SELECTOR: &str = "notice-open-file";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Notice {
    pub(super) text: String,
    pub(super) action: Option<NoticeAction>,
}

/// What a notice's button opens the file in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoticeAction {
    /// Its own tab, for a file All changes holds no rows of but a tab shows.
    Tab,
    Editor,
}

impl Notice {
    pub(super) fn without_action(text: String) -> Notice {
        Notice { text, action: None }
    }

    pub(super) fn opening_a_tab(text: String) -> Notice {
        Notice {
            text,
            action: Some(NoticeAction::Tab),
        }
    }

    fn opening_an_editor(text: String) -> Notice {
        Notice {
            text,
            action: Some(NoticeAction::Editor),
        }
    }

    pub(super) fn binary(bytes: u64) -> Notice {
        Notice::opening_an_editor(t!("file-binary-notice", size = byte_size(bytes)))
    }

    pub(super) fn too_large(bytes: u64) -> Notice {
        Notice::opening_an_editor(t!("file-too-large-notice", size = byte_size(bytes)))
    }

    pub(super) fn unreadable() -> Notice {
        Notice::opening_an_editor(t!("file-unreadable-notice"))
    }

    pub(super) fn missing() -> Notice {
        Notice::without_action(t!("file-missing-notice"))
    }
}

impl NoticeAction {
    /// An editor opens only a file on this machine; a tab reads any host's.
    pub(super) fn is_offered(self, is_on_this_machine: bool) -> bool {
        self == NoticeAction::Tab || is_on_this_machine
    }

    pub(super) fn label(self) -> String {
        match self {
            NoticeAction::Tab => t!("all-changes-open-file"),
            NoticeAction::Editor => t!("action-open-in-editor"),
        }
    }

    /// `button` made to open `path`, relative to `worktree`.
    pub(super) fn opened_by(
        self,
        button: Stateful<Div>,
        worktree: &WorktreeId,
        path: &str,
    ) -> Stateful<Div> {
        let (worktree, path) = (worktree.clone(), path.to_owned());
        let selector = match self {
            NoticeAction::Tab => OPEN_FILE_SELECTOR,
            NoticeAction::Editor => OPEN_IN_EDITOR_SELECTOR,
        };
        button
            .debug_selector(|| selector.to_owned())
            .on_click(move |_, _, cx| match self {
                NoticeAction::Tab => open_file_in_tab(&worktree, &path, cx),
                NoticeAction::Editor => {
                    open_file_in_editor(&worktree, &worktree.join(&path), None, cx);
                }
            })
    }
}

/// The button under what a file tab says in place of its rows.
pub(super) fn file_tab_button(id: &'static str, label: String, theme: &Theme) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let colors = BlockButtonColors {
        background: color(InterfaceColorKey::BlockBackground),
        border: color(InterfaceColorKey::Border),
        text: color(InterfaceColorKey::TextSecondary),
        hovered_text: color(InterfaceColorKey::Text),
    };
    block_button(id, label, None, colors)
}

/// A button beside or under what All changes says in place of rows.
pub(super) fn all_changes_button(
    id: impl Into<SharedString>,
    label: String,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let colors = FilledButtonColors {
        fill: color(InterfaceColorKey::Fill),
        text: color(InterfaceColorKey::Text),
    };
    filled_button(id, label, colors, metrics.secondary(), false)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use multishell_core::model::settings::ChangeScope;
    use multishell_core::model::tabs::TabId;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::{ChangeKind, DefaultBranchName};
    use tempfile::TempDir;

    use super::super::all_changes::{AllChangesTab, ChangedFile, Content};
    use super::super::all_changes_view::SHOW_BRANCH_SELECTOR;
    use super::super::file_tab::{FileTab, Shown};
    use super::*;
    use crate::appearance::{Appearance, ui_font_family};
    use crate::files_panel::ListedChange;
    use crate::git_state::hear_default_branch_for_test;
    use crate::metrics::DEFAULT_UI_FONT_SIZE;
    use crate::platform::text_editor_opens_for_test;
    use crate::theme::default_theme;
    use crate::workspace_state::{saved_workspace, set_store_for_test};

    const REPOSITORY: &str = "/repos/demo";
    const FILE: &str = "assets/a b.bin";

    fn project_on(host: Option<&str>, cx: &mut TestAppContext) -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        let repository = Path::new(REPOSITORY);
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(repository, host);
        let worktree = Worktree::new(repository, repository.to_path_buf(), "main".to_owned());
        store.replace_worktrees(vec![worktree], repository, &BTreeSet::new());
        cx.update(|cx| {
            set_store_for_test(store, cx);
            cx.set_global(Appearance {
                theme: default_theme(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: ui_font_family(cx),
            });
        });
        folder
    }

    fn file_tab_showing(notice: Notice, cx: &mut TestAppContext) -> &mut VisualTestContext {
        let (_, cx) = cx.add_window_view(|_, cx| {
            let worktree = PathBuf::from(REPOSITORY);
            let mut view = FileTab::new(TabId::new(), worktree, FILE.to_owned(), None, cx);
            view.shown = Shown::Notice(notice);
            view
        });
        cx.run_until_parked();
        cx
    }

    fn all_changes_showing(notice: Notice, cx: &mut TestAppContext) -> &mut VisualTestContext {
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(PathBuf::from(REPOSITORY), cx));
        view.update(cx, |view, cx| {
            let change = ListedChange {
                path: FILE.to_owned(),
                kind: ChangeKind::Modified,
                lines: None,
            };
            view.files = vec![ChangedFile {
                change,
                content: Content::Notice(notice),
                is_file_gone: false,
            }];
            view.rebuild(cx);
        });
        cx.run_until_parked();
        cx
    }

    fn click_the_button(cx: &mut VisualTestContext) {
        let button = cx.debug_bounds(OPEN_IN_EDITOR_SELECTOR).unwrap();
        cx.simulate_click(button.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn opened(cx: &mut VisualTestContext) -> Vec<PathBuf> {
        cx.update(|_, cx| text_editor_opens_for_test(cx))
    }

    #[test]
    fn only_a_file_that_is_there_offers_the_editor() {
        for notice in [
            Notice::binary(3),
            Notice::too_large(3),
            Notice::unreadable(),
        ] {
            assert_eq!(notice.action, Some(NoticeAction::Editor), "{}", notice.text);
        }
        assert_eq!(Notice::missing().action, None);
    }

    #[test]
    fn a_binary_files_notice_names_the_button_that_opens_it() {
        assert_eq!(
            Notice::binary(3).text,
            "Binary file, 3 bytes. Open in Editor to view it."
        );
    }

    #[gpui::test]
    fn the_button_under_a_file_tabs_notice_opens_its_file(cx: &mut TestAppContext) {
        let _folder = project_on(None, cx);
        let cx = file_tab_showing(Notice::binary(3), cx);

        click_the_button(cx);

        assert_eq!(opened(cx), [Path::new(REPOSITORY).join(FILE)]);
    }

    #[gpui::test]
    fn the_button_beside_an_all_changes_notice_opens_that_file(cx: &mut TestAppContext) {
        let _folder = project_on(None, cx);
        let cx = all_changes_showing(Notice::unreadable(), cx);

        click_the_button(cx);

        assert_eq!(opened(cx), [Path::new(REPOSITORY).join(FILE)]);
    }

    #[gpui::test]
    fn neither_notice_has_a_button_for_a_missing_file(cx: &mut TestAppContext) {
        let _folder = project_on(None, cx);
        let shown = file_tab_showing(Notice::missing(), cx);
        assert_eq!(shown.debug_bounds(OPEN_IN_EDITOR_SELECTOR), None);
        let listed = all_changes_showing(Notice::missing(), cx);
        assert_eq!(listed.debug_bounds(OPEN_IN_EDITOR_SELECTOR), None);
    }

    #[gpui::test]
    fn neither_notice_has_a_button_for_a_file_on_another_host(cx: &mut TestAppContext) {
        let _folder = project_on(Some("build-box"), cx);
        let shown = file_tab_showing(Notice::binary(3), cx);
        assert_eq!(shown.debug_bounds(OPEN_IN_EDITOR_SELECTOR), None);
        let listed = all_changes_showing(Notice::binary(3), cx);
        assert_eq!(listed.debug_bounds(OPEN_IN_EDITOR_SELECTOR), None);
    }

    #[gpui::test]
    fn a_notice_naming_the_files_tab_offers_it_on_any_host(cx: &mut TestAppContext) {
        let _folder = project_on(Some("build-box"), cx);

        let listed = all_changes_showing(Notice::opening_a_tab("An image.".to_owned()), cx);

        assert!(listed.debug_bounds(OPEN_FILE_SELECTOR).is_some());
        assert_eq!(listed.debug_bounds(OPEN_IN_EDITOR_SELECTOR), None);
    }

    fn empty_all_changes(cx: &mut TestAppContext) -> &mut VisualTestContext {
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(PathBuf::from(REPOSITORY), cx));
        view.update(cx, |view, cx| {
            view.has_listed = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx
    }

    #[gpui::test]
    fn an_empty_modified_tab_shows_the_branch_where_the_project_has_a_base(
        cx: &mut TestAppContext,
    ) {
        let _folder = project_on(None, cx);
        let shown = empty_all_changes(cx);
        assert_eq!(shown.debug_bounds(SHOW_BRANCH_SELECTOR), None);
        shown.update(|window, cx| {
            let base = DefaultBranchName {
                short_name: "origin/main".to_owned(),
                name_without_remote: "main".to_owned(),
            };
            hear_default_branch_for_test(PathBuf::from(REPOSITORY), Some(base), cx);
            window.refresh();
        });
        shown.run_until_parked();

        let button = shown.debug_bounds(SHOW_BRANCH_SELECTOR).unwrap();
        shown.simulate_click(button.center(), Modifiers::none());
        shown.run_until_parked();

        let scope = shown.update(|_, cx| saved_workspace(cx).unwrap().change_scope);
        assert_eq!(scope, ChangeScope::Branch);
        assert_eq!(shown.debug_bounds(SHOW_BRANCH_SELECTOR), None);
    }
}
