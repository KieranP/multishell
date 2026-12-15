//! What a file shows in place of its text, and whether an editor is offered
//! beside it: for a file that is there but that this app cannot draw.

use gpui::{Div, SharedString, Stateful, prelude::*};
use multishell_core::model::worktree::WorktreeId;

use super::file_tab::byte_size;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::editor_launch::open_file_in_editor;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const OPEN_IN_EDITOR_SELECTOR: &str = "notice-open-in-editor";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Notice {
    pub(super) text: String,
    pub(super) offers_editor: bool,
}

impl Notice {
    pub(super) fn without_editor(text: String) -> Notice {
        Notice {
            text,
            offers_editor: false,
        }
    }

    fn with_editor(text: String) -> Notice {
        Notice {
            text,
            offers_editor: true,
        }
    }

    pub(super) fn binary(bytes: u64) -> Notice {
        Notice::with_editor(t!("file-binary-notice", size = byte_size(bytes)))
    }

    pub(super) fn too_large(bytes: u64) -> Notice {
        Notice::with_editor(t!("file-too-large-notice", size = byte_size(bytes)))
    }

    pub(super) fn unreadable() -> Notice {
        Notice::with_editor(t!("file-unreadable-notice"))
    }

    pub(super) fn missing() -> Notice {
        Notice::without_editor(t!("file-missing-notice"))
    }
}

/// `path` is relative to `worktree`.
pub(super) fn open_in_editor_button(
    id: impl Into<SharedString>,
    worktree: &WorktreeId,
    path: &str,
    theme: &Theme,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
    let colors = BlockButtonColors {
        background: color(InterfaceColorKey::BlockBackground),
        border: color(InterfaceColorKey::Border),
        text: color(InterfaceColorKey::TextSecondary),
        hovered_text: color(InterfaceColorKey::Text),
    };
    let (worktree, file) = (worktree.clone(), worktree.join(path));
    block_button(id, t!("action-open-in-editor"), None, colors)
        .flex_none()
        .debug_selector(|| OPEN_IN_EDITOR_SELECTOR.to_owned())
        .on_click(move |_, _, cx| open_file_in_editor(&worktree, &file, None, cx))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use multishell_core::model::tabs::TabId;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::ChangeKind;
    use tempfile::TempDir;

    use super::super::all_changes::{AllChangesTab, ChangedFile, Content};
    use super::super::file_tab::{FileTab, Shown};
    use super::*;
    use crate::appearance::{Appearance, ui_font_family};
    use crate::files_panel::ListedChange;
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
    use crate::platform::text_editor_opens_for_test;
    use crate::theme::default_theme;
    use crate::workspace_state::set_store_for_test;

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
            assert!(notice.offers_editor, "{}", notice.text);
        }
        assert!(!Notice::missing().offers_editor);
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
}
