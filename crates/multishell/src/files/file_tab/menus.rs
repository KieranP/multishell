//! A file tab's bar menus: its file's actions, and the view options that stand
//! in for the switches where the bar has no room for them.

use gpui::{AnyElement, Context, Hsla, prelude::*};
use multishell_core::model::settings::{ChangeScope, FileTabLayout, FileTabRendering};
use multishell_ui::components::context_menu::{
    ContextMenuColors, ContextMenuItem, MenuAction, dismissing,
};
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::Theme;

use super::super::bar_menu::open_menu;
use super::super::bar_options::BarOption;
use super::FileTab;
use crate::file_actions::file_menu_items;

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

/// A section per switch offered.
fn view_menu_items(
    offered: OfferedSwitches,
    mark_color: Hsla,
    mark_size: f32,
    cx: &Context<FileTab>,
) -> Vec<ContextMenuItem> {
    let scopes = || option_items::<ChangeScope>(false, mark_color, mark_size, cx);
    let layouts =
        || option_items::<FileTabLayout>(offered.is_layout_disabled, mark_color, mark_size, cx);
    let renderings = || option_items::<FileTabRendering>(false, mark_color, mark_size, cx);
    let sections = [
        offered.change_scope.then(scopes),
        offered.layout.then(layouts),
        offered.rendering.then(renderings),
    ];
    let mut items = Vec::new();
    for section in sections.into_iter().flatten() {
        if !items.is_empty() {
            items.push(ContextMenuItem::Separator);
        }
        items.extend(section);
    }
    items
}

/// The options under their heading, the chosen one checked.
fn option_items<O: BarOption>(
    is_disabled: bool,
    mark_color: Hsla,
    mark_size: f32,
    cx: &Context<FileTab>,
) -> Vec<ContextMenuItem> {
    let chosen = O::chosen(cx);
    let options = O::ALL.into_iter().map(|option| {
        let choose = cx.listener(move |view: &mut FileTab, _, _, cx| {
            view.bar_menu = None;
            option.choose(cx);
            cx.notify();
        });
        let action = MenuAction::new(option.name(), choose).with_check(
            option == chosen,
            mark_size,
            mark_color,
        );
        ContextMenuItem::from(action).disabled(is_disabled)
    });
    std::iter::once(ContextMenuItem::Heading(O::heading().into()))
        .chain(options)
        .collect()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::path::Path;
    use std::sync::Arc;

    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};
    use multishell_core::model::tabs::TabId;
    use multishell_core::model::worktree::WorktreeId;
    use multishell_daemon::{DiffLine, LineKind};
    use multishell_ui::appearance::set_default_appearance_for_test;
    use tempfile::TempDir;

    use super::super::super::bar_menu::{MENU_BUTTON_SIDE, menu_right_inset};
    use super::super::super::bar_parts::BAR_HEIGHT;
    use super::super::super::diff::diff_rows::FileRows;
    use super::super::Shown;
    use super::*;
    use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
    use crate::workspace_state::{add_project_for_test, empty_store_for_test, set_store_for_test};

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
        let (folder, mut store) = empty_store_for_test();
        let repository = Path::new(REPOSITORY);
        add_project_for_test(&mut store, repository, None, &[]);
        cx.update(|cx| {
            set_store_for_test(store, cx);
            set_default_appearance_for_test(cx);
            let main = default_branch_for_test("origin/main");
            hear_default_branch_for_test(ProjectId::new(repository), Some(main), cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let path = "src/a.rs".to_owned();
            let mut view = FileTab::new(TabId::new(), WorktreeId::new(repository), path, None, cx);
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

    fn words_of(items: &[ContextMenuItem]) -> Vec<String> {
        let word = |item: &ContextMenuItem| {
            let label = item.label_for_test().unwrap_or("-");
            match item.is_checked_for_test() {
                Some(true) => format!("[x] {label}"),
                Some(false) => format!("[ ] {label}"),
                None => label.to_owned(),
            }
        };
        items.iter().map(word).collect()
    }

    #[gpui::test]
    fn the_view_menu_has_a_section_for_each_switch_offered_its_chosen_option_checked(
        cx: &mut TestAppContext,
    ) {
        let (_folder, view, cx) = tab_as_wide_as(NARROW, cx);
        cx.update(|_, cx| {
            ChangeScope::Branch.choose(cx);
            FileTabRendering::Rendered.choose(cx);
        });
        let every_switch = OfferedSwitches {
            change_scope: true,
            layout: true,
            is_layout_disabled: false,
            rendering: true,
        };
        let layout_alone = OfferedSwitches {
            change_scope: false,
            rendering: false,
            ..every_switch
        };

        let mut words = |offered| {
            view.update(cx, |_, cx| {
                words_of(&view_menu_items(offered, Hsla::default(), 10.0, cx))
            })
        };

        let scopes = [&ChangeScope::heading(), "[ ] Modified", "[x] Branch"];
        let layouts = [&FileTabLayout::heading(), "[x] Unified", "[ ] Split"];
        let renderings = [&FileTabRendering::heading(), "[ ] Source", "[x] Rendered"];
        let every_section = [&scopes[..], &["-"], &layouts, &["-"], &renderings].concat();
        assert_eq!(words(every_switch), every_section);
        assert_eq!(words(layout_alone), layouts);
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
                ChangeScope::chosen(cx),
                FileTabLayout::chosen(cx),
                FileTabRendering::chosen(cx),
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
