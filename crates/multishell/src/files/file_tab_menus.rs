//! A file tab's bar menus: its file's actions, and the view options that stand
//! in for the switches where the bar has no room for them.

use gpui::{AnyElement, Context, Hsla, prelude::*};
use multishell_core::model::settings::{ChangeScope, FileTabLayout, FileTabRendering};

use super::bar_menu::open_menu;
use super::file_tab::FileTab;
use super::file_tab_view::{
    CHANGE_SCOPES, FILE_TAB_LAYOUTS, FILE_TAB_RENDERINGS, change_scope_name, chosen_change_scope,
    chosen_layout, chosen_rendering, layout_name, rendering_name,
};
use crate::components::context_menu::{ContextMenuColors, ContextMenuItem, dismissing};
use crate::file_actions::file_menu_items;
use crate::metrics::Metrics;
use crate::theme::Theme;
use crate::words::t;
use crate::workspace_state::change;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileTabMenu {
    Actions,
    ViewOptions,
}

/// The switches a file tab's bar offers, side by side or as a menu's sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OfferedSwitches {
    pub(super) change_scope: bool,
    pub(super) layout: bool,
    /// Shown greyed, as over a page.
    pub(super) is_layout_disabled: bool,
    pub(super) rendering: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMenuEntry {
    ChangeScopeHeading,
    ChangeScope {
        scope: ChangeScope,
        is_chosen: bool,
    },
    LayoutHeading,
    Layout {
        layout: FileTabLayout,
        is_chosen: bool,
    },
    RenderingHeading,
    Rendering {
        rendering: FileTabRendering,
        is_chosen: bool,
    },
    Separator,
}

/// A section per switch offered, each with its chosen option given.
fn view_menu_entries(
    chosen_scope: Option<ChangeScope>,
    chosen_layout: Option<FileTabLayout>,
    chosen_rendering: Option<FileTabRendering>,
) -> Vec<ViewMenuEntry> {
    let scopes = chosen_scope.map(|chosen| {
        let options = CHANGE_SCOPES.map(|scope| ViewMenuEntry::ChangeScope {
            scope,
            is_chosen: scope == chosen,
        });
        [&[ViewMenuEntry::ChangeScopeHeading][..], &options].concat()
    });
    let layouts = chosen_layout.map(|chosen| {
        let options = FILE_TAB_LAYOUTS.map(|layout| ViewMenuEntry::Layout {
            layout,
            is_chosen: layout == chosen,
        });
        [&[ViewMenuEntry::LayoutHeading][..], &options].concat()
    });
    let renderings = chosen_rendering.map(|chosen| {
        let options = FILE_TAB_RENDERINGS.map(|rendering| ViewMenuEntry::Rendering {
            rendering,
            is_chosen: rendering == chosen,
        });
        [&[ViewMenuEntry::RenderingHeading][..], &options].concat()
    });
    let sections: Vec<Vec<ViewMenuEntry>> = scopes
        .into_iter()
        .chain(layouts)
        .chain(renderings)
        .collect();
    sections.join(&ViewMenuEntry::Separator)
}

impl FileTab {
    pub(super) fn toggle_bar_menu(&mut self, menu: FileTabMenu, cx: &mut Context<FileTab>) {
        self.bar_menu = match self.bar_menu {
            Some(open) if open == menu => None,
            _ => Some(menu),
        };
        cx.notify();
    }

    pub(super) fn open_bar_menu(
        &self,
        offered: OfferedSwitches,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<FileTab>,
    ) -> Option<AnyElement> {
        let open = self.bar_menu?;
        let menu_of: fn(&mut FileTab) -> &mut Option<FileTabMenu> = |view| &mut view.bar_menu;
        let (items, buttons_after) = match open {
            FileTabMenu::Actions => (file_menu_items(&self.worktree, &self.path, menu_of, cx)?, 0),
            FileTabMenu::ViewOptions => {
                let mark_color = ContextMenuColors::of(theme).text;
                (view_menu_items(offered, mark_color, metrics.small(), cx), 1)
            }
        };
        let dismiss = dismissing(open, menu_of, cx);
        Some(open_menu(items, buttons_after, theme, metrics, dismiss).into_any_element())
    }
}

fn view_menu_items(
    offered: OfferedSwitches,
    mark_color: Hsla,
    mark_size: f32,
    cx: &Context<FileTab>,
) -> Vec<ContextMenuItem> {
    view_menu_entries(
        offered.change_scope.then(|| chosen_change_scope(cx)),
        offered.layout.then(|| chosen_layout(cx)),
        offered.rendering.then(|| chosen_rendering(cx)),
    )
    .into_iter()
    .map(|entry| match entry {
        ViewMenuEntry::Separator => ContextMenuItem::Separator,
        ViewMenuEntry::ChangeScopeHeading => {
            ContextMenuItem::Heading(t!("files-panel-change-scope").into())
        }
        ViewMenuEntry::LayoutHeading => ContextMenuItem::Heading(t!("file-layout").into()),
        ViewMenuEntry::RenderingHeading => ContextMenuItem::Heading(t!("file-rendering").into()),
        ViewMenuEntry::ChangeScope { scope, is_chosen } => ContextMenuItem::new(
            change_scope_name(scope),
            cx.listener(move |view, _, _, cx| {
                view.bar_menu = None;
                change(cx, |store| store.set_change_scope(scope));
                cx.notify();
            }),
        )
        .with_check(is_chosen, mark_size, mark_color),
        ViewMenuEntry::Layout { layout, is_chosen } => ContextMenuItem::new(
            layout_name(layout),
            cx.listener(move |view, _, _, cx| {
                view.bar_menu = None;
                change(cx, |store| store.set_file_tab_layout(layout));
                cx.notify();
            }),
        )
        .with_check(is_chosen, mark_size, mark_color)
        .disabled(offered.is_layout_disabled),
        ViewMenuEntry::Rendering {
            rendering,
            is_chosen,
        } => ContextMenuItem::new(
            rendering_name(rendering),
            cx.listener(move |view, _, _, cx| {
                view.bar_menu = None;
                change(cx, |store| store.set_file_tab_rendering(rendering));
                cx.notify();
            }),
        )
        .with_check(is_chosen, mark_size, mark_color),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::sync::Arc;

    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};
    use multishell_core::model::tabs::TabId;
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};
    use multishell_daemon::{DefaultBranchName, DiffLine, LineKind};
    use tempfile::TempDir;

    use super::super::bar_menu::{MENU_BUTTON_SIDE, menu_right_inset};
    use super::super::diff_rows::FileRows;
    use super::super::file_tab::Shown;
    use super::super::file_tab_view::BAR_HEIGHT;
    use super::*;
    use crate::appearance::{Appearance, ui_font_family};
    use crate::git_state::hear_default_branch_for_test;
    use crate::metrics::DEFAULT_UI_FONT_SIZE;
    use crate::theme::default_theme;
    use crate::workspace_state::set_store_for_test;

    const SCOPE_SECTION: [ViewMenuEntry; 3] = [
        ViewMenuEntry::ChangeScopeHeading,
        ViewMenuEntry::ChangeScope {
            scope: ChangeScope::Modified,
            is_chosen: false,
        },
        ViewMenuEntry::ChangeScope {
            scope: ChangeScope::Branch,
            is_chosen: true,
        },
    ];
    const LAYOUT_SECTION: [ViewMenuEntry; 3] = [
        ViewMenuEntry::LayoutHeading,
        ViewMenuEntry::Layout {
            layout: FileTabLayout::Unified,
            is_chosen: true,
        },
        ViewMenuEntry::Layout {
            layout: FileTabLayout::Split,
            is_chosen: false,
        },
    ];

    const RENDERING_SECTION: [ViewMenuEntry; 3] = [
        ViewMenuEntry::RenderingHeading,
        ViewMenuEntry::Rendering {
            rendering: FileTabRendering::Source,
            is_chosen: false,
        },
        ViewMenuEntry::Rendering {
            rendering: FileTabRendering::Rendered,
            is_chosen: true,
        },
    ];

    #[test]
    fn the_view_menu_checks_what_each_switch_has_chosen_in_a_section_of_its_own() {
        let entries = view_menu_entries(
            Some(ChangeScope::Branch),
            Some(FileTabLayout::Unified),
            Some(FileTabRendering::Rendered),
        );

        assert_eq!(entries[..3], SCOPE_SECTION);
        assert_eq!(entries[3], ViewMenuEntry::Separator);
        assert_eq!(entries[4..7], LAYOUT_SECTION);
        assert_eq!(entries[7], ViewMenuEntry::Separator);
        assert_eq!(entries[8..], RENDERING_SECTION);
    }

    #[test]
    fn a_switch_the_bar_does_not_offer_has_no_section_in_the_view_menu() {
        assert_eq!(
            view_menu_entries(Some(ChangeScope::Branch), None, None),
            SCOPE_SECTION
        );
        assert_eq!(
            view_menu_entries(None, Some(FileTabLayout::Unified), None),
            LAYOUT_SECTION
        );
    }

    const REPOSITORY: &str = "/repos/demo";
    const NARROW: f32 = 320.0;
    const WIDE: f32 = 900.0;

    fn rows_with_a_changed_line() -> FileRows {
        let line = |kind, old, new| DiffLine::new(kind, old, new, "line");
        let lines = [
            line(LineKind::Removed, Some(1), None),
            line(LineKind::Added, None, Some(1)),
        ];
        FileRows::build(&lines, true, true)
    }

    fn tab_as_wide_as(
        width: f32,
        cx: &mut TestAppContext,
    ) -> (TempDir, Entity<FileTab>, &mut VisualTestContext) {
        let folder = tempfile::tempdir().unwrap();
        let repository = Path::new(REPOSITORY);
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.add_project(repository, None);
        let worktree = Worktree::new(repository, repository.to_path_buf(), "main".to_owned());
        store.replace_worktrees(vec![worktree], repository, &BTreeSet::new());
        cx.update(|cx| {
            set_store_for_test(store, cx);
            cx.set_global(Appearance {
                theme: default_theme(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: ui_font_family(cx),
            });
            let main = DefaultBranchName {
                short_name: "origin/main".to_owned(),
                name_without_remote: "main".to_owned(),
            };
            hear_default_branch_for_test(repository.to_path_buf(), Some(main), cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let path = "src/a.rs".to_owned();
            let mut view = FileTab::new(TabId::new(), repository.to_path_buf(), path, None, cx);
            view.shown = Shown::Text(Arc::new(rows_with_a_changed_line()));
            view.set_width(width);
            view
        });
        cx.simulate_resize(size(px(width), px(400.0)));
        cx.run_until_parked();
        (folder, view, cx)
    }

    /// The middle of the menu button with `buttons_after` between it and the
    /// bar's end.
    fn press_button(buttons_after: usize, cx: &mut VisualTestContext) {
        let width = cx.update(|window, _| window.viewport_size().width);
        let button = width - px(menu_right_inset(buttons_after) - MENU_BUTTON_SIDE / 2.0);
        cx.simulate_click(point(button, px(BAR_HEIGHT / 2.0)), Modifiers::none());
        cx.run_until_parked();
    }

    fn open_menu_of(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> Option<FileTabMenu> {
        view.read_with(cx, |view, _| view.bar_menu)
    }

    #[gpui::test]
    fn a_narrow_bar_opens_one_menu_at_a_time_and_a_second_press_closes_it(cx: &mut TestAppContext) {
        let (_folder, view, cx) = tab_as_wide_as(NARROW, cx);

        press_button(1, cx);
        assert_eq!(open_menu_of(&view, cx), Some(FileTabMenu::ViewOptions));
        press_button(0, cx);
        assert_eq!(open_menu_of(&view, cx), Some(FileTabMenu::Actions));
        press_button(0, cx);
        assert_eq!(open_menu_of(&view, cx), None);
    }

    #[gpui::test]
    fn the_view_menu_closes_as_the_bar_widens_and_takes_the_switches_back(cx: &mut TestAppContext) {
        let (_folder, view, cx) = tab_as_wide_as(NARROW, cx);
        press_button(1, cx);
        assert_eq!(open_menu_of(&view, cx), Some(FileTabMenu::ViewOptions));

        view.update(cx, |view, cx| {
            view.set_width(WIDE);
            cx.notify();
        });
        cx.run_until_parked();

        assert_eq!(open_menu_of(&view, cx), None);
    }

    #[gpui::test]
    fn the_view_menus_items_write_the_settings_the_switches_write(cx: &mut TestAppContext) {
        let (_folder, view, cx) = tab_as_wide_as(NARROW, cx);
        let offered = OfferedSwitches {
            change_scope: true,
            layout: true,
            is_layout_disabled: false,
            rendering: true,
        };
        for label in ["Branch", "Split", "Rendered"] {
            press_button(1, cx);
            let items = view.update(cx, |_, cx| {
                view_menu_items(offered, Hsla::default(), 10.0, cx)
            });
            let item = items
                .iter()
                .find(|item| item.label_for_test() == Some(label))
                .unwrap();
            cx.update(|window, cx| item.click_for_test(window, cx));
            assert_eq!(open_menu_of(&view, cx), None);
        }

        let chosen = cx.update(|_, cx| {
            (
                chosen_change_scope(cx),
                chosen_layout(cx),
                chosen_rendering(cx),
            )
        });
        assert_eq!(
            chosen,
            (
                ChangeScope::Branch,
                FileTabLayout::Split,
                FileTabRendering::Rendered
            )
        );
    }

    #[gpui::test]
    fn a_tab_put_behind_another_closes_its_menu(cx: &mut TestAppContext) {
        let (_folder, view, cx) = tab_as_wide_as(NARROW, cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        press_button(0, cx);
        assert_eq!(open_menu_of(&view, cx), Some(FileTabMenu::Actions));

        view.update(cx, |view, cx| view.set_in_front(false, cx));

        assert_eq!(open_menu_of(&view, cx), None);
    }
}
