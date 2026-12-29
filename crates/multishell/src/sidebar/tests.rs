use std::path::Path;

use gpui::{App, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, size};
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::SessionState;
use multishell_git::MergeState;
use multishell_ui::autoscroll::AUTOSCROLL_INTERVAL;
use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};
use multishell_ui::nodes_for_test::SpokenNodes;

use super::worktree_row_look::row_git_state;
use super::*;
use crate::services;
use crate::tabs::sample_pane_row;
use crate::test_support::drawn_elements::{bounds_of, click};
use crate::workspace::tests::{store_with_one_project, window_over};
use crate::workspace_state::change;

const PROJECT: &str = "/repos/demo";
const FEATURE: &str = "/repos/feature";

struct Opened {
    _folder: tempfile::TempDir,
    sidebar: Entity<Sidebar>,
    cx: VisualTestContext,
}

fn opened(prepare: impl FnOnce(&mut WorkspaceStore)) -> Opened {
    let (folder, mut store) = store_with_one_project();
    prepare(&mut store);
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar().clone())
        .unwrap();
    let cx = VisualTestContext::from_window(window.into(), &cx);
    cx.run_until_parked();
    Opened {
        _folder: folder,
        sidebar,
        cx,
    }
}

#[gpui::test]
fn the_sidebar_is_redrawn_by_its_clock_only_while_a_row_shows_a_time(cx: &mut TestAppContext) {
    let panes = cx.new(|_| OpenPanes::default());
    let sidebar = cx.new(|cx| Sidebar::new(panes, cx));
    let redraws = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = redraws.clone();
    let _observing =
        cx.update(|cx| cx.observe(&sidebar, move |_, _| counted.set(counted.get() + 1)));
    let idle = PaneRow {
        is_focused: true,
        ..sample_pane_row("zsh")
    };
    let running = PaneRow {
        state: Some(SessionState::Running),
        since: Some(ContinuousInstant::now()),
        ..idle.clone()
    };
    let mut redraws_in_two_ticks_of = |rows: Vec<PaneRow>| {
        sidebar.update(cx, |it, cx| it.set_worktree_tabs(HashMap::new(), rows, cx));
        let before = redraws.get();
        for _ in 0..2 {
            cx.executor().advance_clock(agents::ELAPSED_TICK);
            cx.run_until_parked();
        }
        redraws.get() - before
    };

    assert_eq!(redraws_in_two_ticks_of(Vec::new()), 0);
    assert_eq!(redraws_in_two_ticks_of(vec![idle.clone()]), 0);
    assert_eq!(redraws_in_two_ticks_of(vec![idle.clone(), running]), 2);
    assert_eq!(redraws_in_two_ticks_of(vec![idle]), 0);
}

impl Opened {
    fn open_menu_of(&mut self, selector: &'static str) {
        let place = self.cx.debug_bounds(selector).unwrap().center();
        let right = MouseButton::Right;
        self.cx.simulate_mouse_down(place, right, Modifiers::none());
        self.cx.simulate_mouse_up(place, right, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn is_menu_drawn(&mut self) -> bool {
        self.cx.debug_bounds("context-menu-item 0").is_some()
    }

    fn right_click(&mut self, selector: &'static str) -> Option<MenuRow> {
        self.open_menu_of(selector);
        self.sidebar.update(&mut self.cx, |sidebar, cx| {
            cx.notify();
            sidebar.menu.take().map(|menu| menu.row)
        })
    }

    fn has_drag_after_pulling(&mut self, selector: &'static str) -> bool {
        let place = self.cx.debug_bounds(selector).unwrap().center();
        let left = MouseButton::Left;
        self.cx.simulate_mouse_down(place, left, Modifiers::none());
        self.cx
            .simulate_mouse_move(place + point(px(0.0), px(9.0)), left, Modifiers::none());
        let has_drag = self.cx.update(|_, cx| cx.has_active_drag());
        self.cx.simulate_mouse_up(place, left, Modifiers::none());
        has_drag
    }

    fn drag_onto(&mut self, place: Point<Pixels>) {
        let left = MouseButton::Left;
        self.cx.simulate_mouse_move(place, left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn has_insertion(&self) -> bool {
        self.sidebar
            .read_with(&self.cx, |sidebar, _| sidebar.insertion.is_some())
    }
}

#[test]
fn a_dragged_projects_line_goes_as_the_pointer_leaves_the_blocks_in_view() {
    for (window_height, up_from_the_foot) in [(600.0, 100.0), (170.0, 6.0)] {
        let mut app = opened(|_| {});
        app.cx.simulate_resize(size(px(1000.0), px(window_height)));
        app.cx.run_until_parked();
        let project = app.cx.debug_bounds("project-row /repos/demo").unwrap();
        let outside = point(px(100.0), px(window_height - up_from_the_foot));
        let feature = app.cx.debug_bounds("worktree-row /repos/feature").unwrap();
        assert_eq!(feature.bottom() > outside.y, window_height == 170.0);
        let left = MouseButton::Left;
        app.cx
            .simulate_mouse_down(project.center(), left, Modifiers::none());
        for down in [9.0, 10.0] {
            app.drag_onto(project.center() + point(px(0.0), px(down)));
        }
        assert!(app.has_insertion());

        app.drag_onto(outside);

        assert!(!app.has_insertion(), "{window_height}");
    }
}

const MANY: usize = 40;

fn opened_with_many_projects() -> Opened {
    opened(|store| {
        for index in 0..MANY {
            store.add_project(Path::new(&format!("/repos/other-{index:02}")), None);
        }
    })
}

impl Opened {
    fn hold_the_first_project(&mut self, place: impl Fn(gpui::Bounds<Pixels>) -> Point<Pixels>) {
        let project = self.cx.debug_bounds("project-row /repos/demo").unwrap();
        let list = self.list();
        self.cx
            .simulate_mouse_down(project.center(), MouseButton::Left, Modifiers::none());
        self.drag_onto(project.center() + point(px(0.0), px(9.0)));
        self.drag_onto(place(list));
    }

    fn list(&self) -> gpui::Bounds<Pixels> {
        self.sidebar
            .read_with(&self.cx, |sidebar, _| sidebar.list_scroll.bounds())
    }

    fn scrolled_by(&self) -> f32 {
        self.sidebar.read_with(&self.cx, |sidebar, _| {
            -f32::from(sidebar.list_scroll.offset().y)
        })
    }

    fn wait_out_scroll_steps(&mut self, count: usize) {
        for _ in 0..count {
            self.cx.executor().advance_clock(AUTOSCROLL_INTERVAL);
            self.cx.run_until_parked();
        }
    }
}

fn at_the_foot(list: gpui::Bounds<Pixels>) -> Point<Pixels> {
    point(list.center().x, list.bottom() - px(20.0))
}

#[test]
fn a_project_held_still_at_the_lists_foot_scrolls_to_the_last_one_and_drops_below_it() {
    let mut app = opened_with_many_projects();
    app.hold_the_first_project(at_the_foot);

    app.wait_out_scroll_steps(1500);

    let last = format!("project-row /repos/other-{:02}", MANY - 1);
    let last_row = bounds_of(&last, &mut app.cx).unwrap();
    let held_at = at_the_foot(app.list());
    assert!(last_row.contains(&held_at), "{last_row:?} {held_at:?}");
    let left = MouseButton::Left;
    app.cx.simulate_mouse_up(held_at, left, Modifiers::none());
    let moved_last = app.cx.update(|_, cx| {
        let projects = &saved_workspace(cx).unwrap().projects;
        projects.last().unwrap().id().clone()
    });
    assert_eq!(moved_last, ProjectId::new(PROJECT));
}

#[test]
fn a_held_project_scrolls_the_list_back_up_at_its_head() {
    let mut app = opened_with_many_projects();
    app.hold_the_first_project(at_the_foot);
    app.wait_out_scroll_steps(50);
    assert!(app.scrolled_by() > 0.0);

    let list = app.list();
    app.drag_onto(point(list.center().x, list.top() + px(2.0)));
    app.wait_out_scroll_steps(1500);

    assert_eq!(app.scrolled_by(), 0.0);
}

#[test]
fn the_list_stops_scrolling_as_a_held_project_leaves_its_ends_or_is_let_go() {
    type LetGo = fn(&mut Opened);
    let to_the_middle: LetGo = |app| app.drag_onto(app.list().center());
    let off_the_side: LetGo = |app| {
        let list = app.list();
        app.drag_onto(point(list.right() + px(40.0), list.bottom() - px(20.0)));
    };
    let escaped: LetGo = |app| app.cx.simulate_keystrokes("escape");
    let dropped: LetGo = |app| {
        let place = at_the_foot(app.list());
        app.cx
            .simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
    };
    for let_go in [to_the_middle, off_the_side, escaped, dropped] {
        let mut app = opened_with_many_projects();
        app.hold_the_first_project(at_the_foot);
        app.wait_out_scroll_steps(20);
        let_go(&mut app);
        let scrolled_by = app.scrolled_by();
        assert!(scrolled_by > 0.0);

        app.wait_out_scroll_steps(20);

        assert_eq!(app.scrolled_by(), scrolled_by);
    }
}

#[test]
fn a_dragged_project_is_drawn_as_its_whole_row_at_the_rows_own_size() {
    let mut app = opened(|_| {});
    let row = app.cx.debug_bounds("project-row /repos/demo").unwrap();
    let picked_up = row.center();
    app.cx
        .simulate_mouse_down(picked_up, MouseButton::Left, Modifiers::none());
    let drag_began = picked_up + point(px(0.0), px(9.0));
    app.drag_onto(drag_began);

    let by = point(px(30.0), px(40.0));
    app.drag_onto(drag_began + by);

    let dragged = app.cx.debug_bounds("dragged-project-row").unwrap();
    assert_eq!(dragged.size, row.size);
    assert_eq!(dragged.origin, row.origin + by);
}

#[test]
fn a_dragged_project_moves_where_it_is_dropped_unless_escape_lets_go_of_it_first() {
    const OTHER: &str = "/repos/other";
    for (presses_escape, order) in [(false, [OTHER, PROJECT]), (true, [PROJECT, OTHER])] {
        let mut app = opened(|store| {
            store.add_project(Path::new(OTHER), None);
        });
        let from = app.cx.debug_bounds("project-row /repos/demo").unwrap();
        let onto = app.cx.debug_bounds("project-row /repos/other").unwrap();
        let below = onto.center() + point(px(0.0), px(6.0));
        let left = MouseButton::Left;
        app.cx
            .simulate_mouse_down(from.center(), left, Modifiers::none());
        for place in [from.center() + point(px(0.0), px(9.0)), below, below] {
            app.drag_onto(place);
        }

        if presses_escape {
            app.cx.simulate_keystrokes("escape");
        }
        app.drag_onto(below);
        app.cx.simulate_mouse_up(below, left, Modifiers::none());

        let projects = app.cx.update(|_, cx| {
            let projects = &saved_workspace(cx).unwrap().projects;
            projects
                .iter()
                .map(|it| it.id().clone())
                .collect::<Vec<_>>()
        });
        assert_eq!(projects, order.map(ProjectId::new), "{presses_escape}");
    }
}

#[test]
fn a_worktree_being_created_has_no_row_until_git_lists_it() {
    let mut opened = opened(|store| {
        store.add_project(Path::new("/repos/other"), None);
    });
    let before = opened.cx.debug_bounds("project-row /repos/other").unwrap();

    opened.cx.update(|_, cx| {
        worktrees::begin_stage_for_test(
            &WorktreeId::new("/repos/creating"),
            &ProjectId::new(PROJECT),
            worktrees::Stage::AddingWorktree,
            cx,
        );
    });
    opened.cx.run_until_parked();

    let after = opened.cx.debug_bounds("project-row /repos/other").unwrap();
    assert_eq!(after, before);
}

#[test]
fn only_a_projects_own_row_opens_its_menu_and_a_worktrees_row_opens_the_worktrees() {
    let mut opened = opened(|store| {
        store.open_tab(&WorktreeId::new(PROJECT), None, None);
        store.select_worktree(Some(&WorktreeId::new(PROJECT)));
        store.set_shows_all_terminals(true);
        store.set_hidden(&WorktreeId::new(FEATURE), true);
    });
    opened.cx.run_until_parked();

    let project = MenuRow::Project(ProjectId::new(PROJECT));
    let worktree = MenuRow::Worktree(WorktreeRowId {
        project: ProjectId::new(PROJECT),
        worktree: WorktreeId::new(PROJECT),
    });
    assert!(opened.right_click("project-row /repos/demo") == Some(project));
    assert!(opened.right_click("worktree-row /repos/demo") == Some(worktree));
    assert!(opened.right_click("pane-row 0").is_none());
    assert!(opened.right_click("hidden-section /repos/demo").is_none());
}

#[test]
fn a_click_on_a_projects_hidden_row_shows_its_hidden_worktrees_and_another_puts_them_away() {
    let mut opened = opened(|store| store.set_hidden(&WorktreeId::new(FEATURE), true));
    let mut is_feature_drawn_after_a_click = || {
        click("hidden-section /repos/demo", &mut opened.cx);
        bounds_of("worktree-row /repos/feature", &mut opened.cx).is_some()
    };

    assert!(is_feature_drawn_after_a_click());
    assert!(!is_feature_drawn_after_a_click());
}

const COPY: &str = "/repos/copy";

/// `FEATURE` as the project at `project` lists it, on a branch.
fn feature_in(project: &str) -> Worktree {
    let mut feature = Worktree::new(Path::new(FEATURE), ProjectId::new(project), "a1".to_owned());
    feature.branch = Some("feature".to_owned());
    feature
}

fn opened_beside_its_copy() -> Opened {
    opened(|store| {
        store.add_project(Path::new(COPY), None);
        for project in [PROJECT, COPY] {
            let listed = vec![feature_in(project)];
            store.replace_worktrees(listed, &ProjectId::new(project), &Default::default());
        }
    })
}

#[test]
fn each_row_of_a_folder_two_projects_list_offers_its_own_projects_base_and_agent() {
    let mut opened = opened_beside_its_copy();
    for (project, base, agent) in [
        (PROJECT, "origin/main", Some("claude")),
        (COPY, "origin/develop", None),
    ] {
        let id = ProjectId::new(project);
        opened.cx.update(|_, cx| {
            let base = git_state::default_branch_for_test(base);
            git_state::hear_default_branch_for_test(id.clone(), Some(base), cx);
            let set_agent = |it: &mut multishell_core::model::settings::ProjectSettings| {
                it.preferred_agent_id = agent.map(str::to_owned);
            };
            crate::workspace_state::change_project_settings(&id, set_agent, cx);
        });
    }

    let mut offered = |project| {
        let sidebar = opened.sidebar.clone();
        let row = feature_in(project).row_id();
        let items = opened
            .cx
            .update(|_, cx| sidebar.read(cx).row_menu_items(&sidebar, &row, cx))
            .unwrap();
        let labels = items.iter().filter_map(ContextMenuItem::label_for_test);
        let labels: Vec<String> = labels.map(str::to_owned).collect();
        [
            "Merge from origin/main",
            "Merge from origin/develop",
            "New Agent Tab",
        ]
        .map(|label| labels.iter().any(|it| it == label))
    };

    assert_eq!(offered(PROJECT), [true, false, true]);
    assert_eq!(offered(COPY), [false, true, false]);
}

#[test]
fn a_copys_menu_goes_with_its_row_though_the_original_still_lists_the_folder() {
    let mut opened = opened_beside_its_copy();
    let copys_row = MenuRow::Worktree(feature_in(COPY).row_id());
    opened.open_menu_of("worktree-row /repos/feature");
    let menu_row = |it: &Sidebar, _: &App| it.menu.as_ref().map(|menu| menu.row.clone());
    assert!(opened.sidebar.read_with(&opened.cx, menu_row) == Some(copys_row));
    assert!(opened.is_menu_drawn());

    for listed in [vec![], vec![feature_in(COPY)]] {
        opened.cx.update(|_, cx| {
            let copy = &ProjectId::new(COPY);
            change(cx, |store| {
                store.replace_worktrees(listed, copy, &Default::default());
            });
        });
        opened.cx.run_until_parked();
        assert!(!opened.is_menu_drawn());
    }
}

#[test]
fn a_menu_whose_row_went_stays_closed_though_the_row_comes_back() {
    for row in ["worktree-row /repos/feature", "project-row /repos/demo"] {
        let mut opened = opened(|_| {});
        opened.open_menu_of(row);
        assert!(opened.is_menu_drawn(), "{row}");
        let listed = opened
            .cx
            .update(|_, cx| saved_workspace(cx).unwrap().worktrees.clone());
        let project = &ProjectId::new(PROJECT);

        opened.cx.update(|_, cx| {
            change(cx, |store| match row.starts_with("project") {
                true => drop(store.remove_project(project)),
                false => {
                    let kept = listed.iter().filter(|it| it.folder() != Path::new(FEATURE));
                    let kept = kept.cloned().collect();
                    drop(store.replace_worktrees(kept, project, &Default::default()));
                }
            });
        });
        opened.cx.run_until_parked();
        opened.cx.update(|_, cx| {
            change(cx, |store| {
                store.add_project(project, None);
                store.replace_worktrees(listed, project, &Default::default());
            });
        });
        opened.cx.run_until_parked();

        assert!(opened.cx.debug_bounds(row).is_some(), "{row}");
        assert!(!opened.is_menu_drawn(), "{row}");
    }
}

#[test]
fn a_project_is_dragged_by_its_own_row_and_not_by_the_rows_under_it() {
    let mut opened = opened(|_| {});
    assert!(opened.has_drag_after_pulling("project-row /repos/demo"));
    assert!(!opened.has_drag_after_pulling("worktree-row /repos/feature"));
}

#[test]
fn a_list_longer_than_the_sidebar_has_a_scroll_bar_that_moves_it_and_a_short_one_none() {
    let Opened {
        _folder, mut cx, ..
    } = opened(|_| {});
    let last_row_top = |cx: &mut VisualTestContext| {
        cx.debug_bounds("worktree-row /repos/feature")
            .unwrap()
            .top()
    };
    assert!(!is_thumb_drawn_for_test(LIST_SCROLL_BAR, &mut cx));

    cx.simulate_resize(size(px(900.0), px(150.0)));
    cx.run_until_parked();
    assert!(is_thumb_drawn_for_test(LIST_SCROLL_BAR, &mut cx));

    let before = last_row_top(&mut cx);
    drag_thumb_for_test(LIST_SCROLL_BAR, 200.0, &mut cx);
    assert!(last_row_top(&mut cx) < before);
}

#[test]
fn a_list_with_no_projects_to_show_has_its_message_and_no_scroll_bar() {
    let mut opened = opened(|_| {});
    opened.sidebar.update(&mut opened.cx, |sidebar, cx| {
        sidebar
            .listing
            .set_filter_text("no such project".to_owned());
        cx.notify();
    });
    opened.cx.run_until_parked();

    assert!(opened.cx.debug_bounds("empty-list-message").is_some());
    assert!(!is_thumb_drawn_for_test(LIST_SCROLL_BAR, &mut opened.cx));
}

#[test]
fn a_click_on_a_row_leaves_the_failed_auto_rename_on_its_badge() {
    let mut opened = opened(|_| {});
    let feature = WorktreeId::new(FEATURE);
    let failed = worktrees::AutoRenameState::Failed("no reply".to_owned());
    let state = failed.clone();
    opened
        .cx
        .update(|_, cx| worktrees::set_auto_rename_state_for_test(&feature, state, cx));
    opened.cx.run_until_parked();
    let row = opened
        .cx
        .debug_bounds("worktree-row /repos/feature")
        .unwrap();

    opened
        .cx
        .simulate_click(row.origin + point(px(40.0), px(8.0)), Modifiers::none());
    opened.cx.run_until_parked();

    let (selected, state) = opened.cx.update(|_, cx| {
        let selected = saved_workspace(cx).unwrap().selected_worktree_id.clone();
        let state = worktrees::auto_rename_state(&feature, cx).cloned();
        (selected, state)
    });
    assert_eq!(selected, Some(WorktreeId::new(&feature)));
    assert_eq!(state, Some(failed));
}

#[test]
fn a_merged_row_reads_out_where_it_landed_without_the_tooltips_advice() {
    use std::collections::BTreeSet;

    use multishell_git::MergeEvidence;

    let mut feature = Worktree::new(
        Path::new(FEATURE),
        ProjectId::new(PROJECT),
        "abc".to_owned(),
    );
    feature.branch = Some("feature".to_owned());
    let listed = vec![feature.clone()];
    let mut opened = opened(|store| {
        store.replace_worktrees(listed, &ProjectId::new(PROJECT), &BTreeSet::new());
    });
    let merged = MergeState::Merged {
        evidence: MergeEvidence::Ancestor,
        into: "origin/main".to_owned(),
    };
    opened
        .cx
        .update(|_, cx| git_state::hear_merge_for_test(&feature, merged, cx));
    opened.sidebar.update(&mut opened.cx, |_, cx| cx.notify());

    let spoken = SpokenNodes::of(&mut opened.cx);

    let rows = spoken.labels("Button");
    let row = rows.iter().find(|it| it.contains("Merged into")).unwrap();
    assert!(row.ends_with(", Merged into origin/main"), "{row}");
}

#[test]
fn a_merged_branchs_badge_gives_way_to_its_pull_request_even_a_closed_one() {
    use multishell_git::MergeEvidence;
    use multishell_services::{BranchServices, PullRequestState};

    let mut worktree = Worktree::new(
        Path::new("/repos/feature"),
        ProjectId::new(PROJECT),
        "abc".to_owned(),
    );
    worktree.branch = Some("feature".to_owned());
    let merged = MergeState::Merged {
        evidence: MergeEvidence::Ancestor,
        into: "main".to_owned(),
    };
    let shows_merged = |cx: &App| {
        let services = services::marks_of(&worktree, cx);
        let merge_state = git_state::merge_state_of(&worktree, cx);
        row_git_state(&worktree, services, merge_state.as_deref(), cx).shows_merged
    };
    let cx = TestAppContext::single();
    cx.update(|cx| {
        git_state::hear_merge_for_test(&worktree, merged, cx);
        assert!(shows_merged(cx));

        let services = BranchServices {
            pull_request: Some(services::samples::pull_request(
                44,
                PullRequestState::Closed,
            )),
            ..BranchServices::default()
        };
        services::hear_branch_for_test(&worktree, services, cx);

        assert!(!shows_merged(cx));
    });
}
