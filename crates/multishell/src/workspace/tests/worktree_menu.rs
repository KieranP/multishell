use gpui::VisualTestContext;
use multishell_core::shared::id::PaneId;
use multishell_git::{UpdateMethod, WorktreeStatus};
use multishell_ui::components::context_menu::ContextMenuItem;

use super::*;
use crate::test_support::drawn_elements::click;
use crate::workspace::PLAY_BUTTON;
use crate::workspace::header_buttons::WORKTREE_MENU_BUTTON;

const FIRST_ITEM: &str = "context-menu-item 0";

struct Opened {
    _folder: TempDir,
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    pane: PaneId,
}

fn opened(prepare: impl FnOnce(&mut WorkspaceStore)) -> Opened {
    let (folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(FEATURE)));
    store.set_shows_all_terminals(true);
    prepare(&mut store);
    let (cx, window) = window_over(store);
    let cx = VisualTestContext::from_window(window.into(), &cx);
    cx.run_until_parked();
    Opened {
        _folder: folder,
        cx,
        window,
        pane,
    }
}

fn labels(items: &[ContextMenuItem]) -> Vec<Option<String>> {
    let label = |item: &ContextMenuItem| item.label_for_test().map(str::to_owned);
    items.iter().map(label).collect()
}

impl Opened {
    fn click(&mut self, selector: &str) {
        click(selector, &mut self.cx);
    }

    fn renaming(&mut self) -> Option<WorktreeId> {
        self.window
            .read_with(&self.cx, |workspace, cx| {
                workspace.sidebar.read(cx).worktree_being_renamed().cloned()
            })
            .unwrap()
    }

    fn row_menu_labels(&mut self) -> Vec<Option<String>> {
        self.window
            .read_with(&self.cx, |workspace, cx| {
                let sidebar = &workspace.sidebar;
                let items =
                    sidebar
                        .read(cx)
                        .worktree_menu_items(sidebar, &WorktreeId::new(FEATURE), cx);
                labels(&items.unwrap())
            })
            .unwrap()
    }

    fn card_menu_items(&mut self) -> Vec<ContextMenuItem> {
        let pane = self.pane;
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                workspace.update_board(cx);
                workspace.board.update(cx, |board, cx| {
                    board.open_menu_for_test(pane, cx);
                    board.menu_items_for_test(cx).unwrap()
                })
            })
            .unwrap()
    }

    fn is_card_menu_open(&mut self) -> bool {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let board = workspace.board.clone();
                board.update(cx, |board, cx| board.menu_items_for_test(cx).is_some())
            })
            .unwrap()
    }
}

#[test]
fn the_headers_button_opens_the_selected_worktrees_menu_and_its_rename_starts_on_the_row() {
    let mut opened = opened(|store| {
        store.set_expanded(&ProjectId::new(REPOSITORY), false);
        store.set_shows_files_panel(false);
    });
    assert_eq!(opened.cx.debug_bounds(FIRST_ITEM), None);

    opened.click(WORKTREE_MENU_BUTTON);
    opened.click(FIRST_ITEM);

    assert_eq!(opened.renaming(), Some(WorktreeId::new(FEATURE)));
    assert_eq!(opened.cx.debug_bounds(FIRST_ITEM), None);
    let field = crate::sidebar::NAME_FIELD_SELECTOR;
    assert!(opened.cx.debug_bounds(field).is_some());
}

#[test]
fn a_second_press_on_the_headers_button_closes_its_menu() {
    let mut opened = opened(|_| {});
    opened.click(WORKTREE_MENU_BUTTON);
    assert!(opened.cx.debug_bounds(FIRST_ITEM).is_some());
    opened.click(WORKTREE_MENU_BUTTON);
    assert_eq!(opened.cx.debug_bounds(FIRST_ITEM), None);
}

#[test]
fn the_headers_menus_stay_closed_once_what_covered_the_worktree_has_gone() {
    use crate::detail_cover::{DetailCover, cover_detail, uncover_detail};
    let mut opened = opened(|_| {});
    for cover in [DetailCover::AgentsDashboard, DetailCover::DebugInfo] {
        for button in [WORKTREE_MENU_BUTTON, PLAY_BUTTON] {
            opened.click(button);
            assert!(opened.cx.debug_bounds(FIRST_ITEM).is_some());
            opened.cx.update(|_, cx| cover_detail(cover, cx));
            opened.cx.run_until_parked();
            opened.cx.update(|_, cx| uncover_detail(cx));
            opened.cx.run_until_parked();
            let first_item = opened.cx.debug_bounds(FIRST_ITEM);
            assert_eq!(first_item, None, "{button} under {cover:?}");
        }
    }
}

#[test]
fn the_headers_menu_goes_once_another_worktree_is_in_view() {
    let mut opened = opened(|_| {});
    opened.click(WORKTREE_MENU_BUTTON);
    for worktree in [REPOSITORY, FEATURE] {
        opened.cx.update(|_, cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(worktree)));
            });
        });
        opened.cx.run_until_parked();
        assert_eq!(opened.cx.debug_bounds(FIRST_ITEM), None, "{worktree}");
    }
}

#[test]
fn a_cards_menu_ends_in_its_worktrees_own_under_the_worktrees_name() {
    let mut opened = opened(|store| {
        store.set_custom_name(&WorktreeId::new(FEATURE), Some("API rework"));
    });
    let row = opened.row_menu_labels();
    let items = opened.card_menu_items();
    let mut expected = vec![
        Some("Go to Terminal".to_owned()),
        None,
        Some("API rework".to_owned()),
    ];
    expected.extend(row);
    assert_eq!(labels(&items), expected);

    let use_branch_name = expected
        .iter()
        .position(|label| label.as_deref() == Some("Use Branch Name"))
        .unwrap();
    opened
        .cx
        .update(|window, cx| items[use_branch_name].click_for_test(window, cx));
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| {
        assert!(
            saved_workspace(cx)
                .unwrap()
                .custom_worktree_names
                .is_empty()
        );
    });
    assert!(!opened.is_card_menu_open());
}

#[test]
fn a_cards_menu_stays_down_once_its_card_or_the_dashboard_has_gone_and_is_back() {
    use crate::detail_cover::{DetailCover, cover_detail, uncover_detail};
    let mut opened = opened(|_| {});
    opened
        .cx
        .update(|_, cx| cover_detail(DetailCover::AgentsDashboard, cx));
    let list_plain_shells = |are_listed: bool, cx: &mut App| {
        change(cx, |store| store.set_shows_all_terminals(are_listed));
    };

    assert!(!opened.card_menu_items().is_empty());
    opened.cx.update(|_, cx| list_plain_shells(false, cx));
    opened.cx.run_until_parked();
    opened.cx.update(|_, cx| list_plain_shells(true, cx));
    opened.cx.run_until_parked();
    assert!(!opened.is_card_menu_open());

    assert!(!opened.card_menu_items().is_empty());
    opened.cx.update(|_, cx| uncover_detail(cx));
    opened.cx.run_until_parked();
    opened
        .cx
        .update(|_, cx| cover_detail(DetailCover::AgentsDashboard, cx));
    opened.cx.run_until_parked();
    assert!(!opened.is_card_menu_open());
}

fn stop_on_a_conflict(worktree: &str, cx: &mut App) {
    let stopped = WorktreeStatus {
        unfinished_update: Some(UpdateMethod::Rebase),
        conflicted: 1,
        ..WorktreeStatus::default()
    };
    git_state::hear_status_for_test(WorktreeId::new(worktree), stopped, cx);
}

#[test]
fn a_stop_lists_the_agents_its_conflicts_can_go_to_then_a_new_tab_greyed_with_no_agent() {
    let mut sending = crate::handoff::tests::one_comment_for("claude");
    sending.cx.update(|cx| stop_on_a_conflict(REPOSITORY, cx));
    let submenu = |sending: &mut crate::handoff::tests::Sending| {
        let read = |workspace: &Workspace, cx: &App| {
            let sidebar = &workspace.sidebar;
            let items = sidebar
                .read(cx)
                .worktree_menu_items(sidebar, &WorktreeId::new(REPOSITORY), cx)
                .unwrap();
            let sends = items
                .iter()
                .find(|item| item.label_for_test() == Some("Send Conflicts To"))
                .unwrap();
            let items = sends.submenu_items_for_test().unwrap();
            (labels(items), items.last().unwrap().is_disabled_for_test())
        };
        sending.window.read_with(&sending.cx, read).unwrap()
    };

    let (listed, is_new_tab_greyed) = submenu(&mut sending);

    let agent = listed[0].clone().unwrap();
    assert!(agent.ends_with(" · Claude Code"), "{agent}");
    assert_eq!(listed[1..], [None, Some("New Agent Tab".to_owned())]);
    assert!(is_new_tab_greyed);

    sending.run_agent(None);
    sending.cx.update(|cx| {
        change(cx, |store| store.set_preferred_agent(Some("codex")));
    });
    let (listed, is_new_tab_greyed) = submenu(&mut sending);
    assert_eq!(listed, [Some("New Agent Tab".to_owned())]);
    assert!(!is_new_tab_greyed);
}

#[test]
fn a_press_on_the_headers_send_conflicts_row_opens_its_submenu_and_keeps_the_menu() {
    let mut opened = opened(|store| store.set_preferred_agent(None));
    opened.cx.update(|_, cx| stop_on_a_conflict(FEATURE, cx));
    opened.cx.run_until_parked();
    opened.click(WORKTREE_MENU_BUTTON);
    let sends = opened
        .window
        .read_with(&opened.cx, |workspace, cx| {
            let sidebar = &workspace.sidebar;
            let items = sidebar
                .read(cx)
                .worktree_menu_items(sidebar, &WorktreeId::new(FEATURE), cx)
                .unwrap();
            items
                .iter()
                .position(|item| item.label_for_test() == Some("Send Conflicts To"))
                .unwrap()
        })
        .unwrap();

    opened.click(&format!("context-menu-item {sends}"));

    assert!(opened.cx.debug_bounds("submenu-item 0").is_some());
    assert!(opened.cx.debug_bounds(FIRST_ITEM).is_some());
}
