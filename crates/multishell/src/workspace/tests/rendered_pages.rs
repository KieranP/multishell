use std::rc::Rc;

use gpui::{Modifiers, MouseButton, VisualTestContext};
use multishell_core::model::settings::FileTabRendering;
use multishell_core::model::tabs::GroupId;
use multishell_webview::{PageEvent, PageLink};

use super::*;
use crate::test_support::scratch_project::{Scratch, scratch};
use multishell_platform::web_page::{FakePage, web_pages_for_test};

/// A terminal in the left group and README.md's page in the right, the left with the keyboard.
struct BesideAPage {
    scratch: Scratch,
    visual: VisualTestContext,
    right: GroupId,
}

impl BesideAPage {
    fn open() -> BesideAPage {
        let mut scratch = scratch();
        std::fs::write(scratch.repository.join("README.md"), "# Title\n").unwrap();
        std::fs::write(scratch.repository.join("a.txt"), "one\n").unwrap();
        let window = show_window_in(&mut scratch.cx);
        let repository = WorktreeId::new(&scratch.repository);
        let mut groups = None;
        scratch.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&repository));
                store.set_file_tab_rendering(FileTabRendering::Rendered);
                let file = store.open_file_tab("README.md", &repository).unwrap();
                let left = store.open_tab(&repository, None, None).unwrap();
                store.set_custom_title(left.id, Some("Left"));
                let right =
                    store.move_tab_to_new_group(file.id, TabPlacement::After, left.group_id);
                store.focus_group(left.group_id);
                groups = right.map(|right| (left.group_id, right));
            });
        });
        let mut visual = VisualTestContext::from_window(window.into(), &scratch.cx);
        visual.simulate_resize(gpui::size(px(1600.0), px(800.0)));
        visual.update(|window, _| window.activate_window());
        let (left, right) = groups.unwrap();
        let mut beside = BesideAPage {
            scratch,
            visual,
            right,
        };
        beside.until(|cx| !web_pages_for_test(cx).is_empty());
        assert_eq!(beside.focused_group(), left);
        beside
    }

    fn until(&mut self, holds: impl Fn(&App) -> bool) {
        self.scratch.until(|cx| cx.read(&holds));
    }

    fn page(&self) -> Rc<FakePage> {
        self.scratch.cx.read(|cx| web_pages_for_test(cx).remove(0))
    }

    fn focused_group(&self) -> GroupId {
        let repository = WorktreeId::new(&self.scratch.repository);
        self.scratch.cx.read(|cx| {
            let saved = saved_workspace(cx).unwrap();
            saved.focused_group(&repository).unwrap().id
        })
    }

    fn center(&mut self, selector: &'static str) -> gpui::Point<Pixels> {
        self.visual.debug_bounds(selector).unwrap().center()
    }
}

#[test]
fn a_click_into_a_page_makes_its_group_the_one_with_the_keyboard() {
    let mut beside = BesideAPage::open();
    let on_the_page = beside.center("web-page");

    beside.visual.simulate_click(on_the_page, Modifiers::none());
    beside.visual.run_until_parked();

    assert_eq!(beside.focused_group(), beside.right);
}

#[test]
fn a_tab_let_go_over_a_page_joins_its_group() {
    let mut beside = BesideAPage::open();
    let tab = beside.center("tab Left");
    let on_the_page = beside.center("web-page");
    let visual = &mut beside.visual;
    visual.simulate_mouse_down(tab, MouseButton::Left, Modifiers::none());
    for to in [tab + gpui::point(px(6.0), px(0.0)), on_the_page] {
        visual.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        visual.run_until_parked();
    }

    visual.simulate_mouse_up(on_the_page, MouseButton::Left, Modifiers::none());
    visual.run_until_parked();

    let right = beside.right;
    let tabs = beside.scratch.cx.read(|cx| {
        let saved = saved_workspace(cx).unwrap();
        saved.tabs_in_group(right).len()
    });
    assert_eq!(tabs, 2);
}

#[test]
fn a_link_to_a_worktree_file_opens_it_in_a_tab_and_one_to_none_beeps() {
    let mut beside = BesideAPage::open();
    let click = |path: &str| PageEvent::LinkClicked(PageLink::WorktreeFile(path.to_owned()));

    beside.page().tell(click("gone.txt"));
    beside.until(|cx| beeps_for_test(cx) == 1);
    beside.page().tell(click("a.txt"));

    beside.until(|cx| {
        let saved = saved_workspace(cx).unwrap();
        saved.file_tabs.iter().any(|tab| tab.path == "a.txt")
    });
}
