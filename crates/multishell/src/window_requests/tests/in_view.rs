use std::path::Path;

use gpui::VisualTestContext;
use multishell_core::shared::layout::SplitAxis;
use multishell_daemon::control::{PaneProgramOrder, SplitPaneOrder};

use super::*;
use crate::detail_cover::{DetailCover, cover_detail, uncover_detail};
use crate::dialogs::alert_words::AlertWords;
use crate::dialogs::alerts::show_alert;
use crate::settings;
use crate::window_requests::app_requests::info;
use crate::window_requests::lookups::named_worktree_or_in_view;
use crate::window_requests::worktree_requests::list_worktrees;
use crate::worktrees::{Stage, begin_stage_for_test, dismiss_stage_for_test};

const COVERS: [DetailCover; 2] = [DetailCover::AgentsDashboard, DetailCover::DebugInfo];

fn split_of(tab: Option<Uuid>) -> SplitPaneOrder {
    SplitPaneOrder {
        axis: SplitAxis::Horizontal,
        tab_id: tab,
        pane_id: None,
        program: PaneProgramOrder::default(),
    }
}

fn listed(reply: ControlReply) -> Value {
    serde_json::from_str(&reply.output.unwrap()).unwrap()
}

fn in_view_among(worktrees: &Value) -> Vec<&str> {
    let worktrees = worktrees.as_array().unwrap().iter();
    worktrees
        .filter(|it| it["isInView"] == true)
        .map(|it| it["id"].as_str().unwrap())
        .collect()
}

#[test]
fn a_split_under_a_cover_is_refused_with_no_tab_named_and_moves_no_focus_with_one() {
    let opened = a_pane_in_each_worktree();
    let pane = opened.in_view;
    let focused = |cx: &App| {
        let tab = saved_workspace(cx).unwrap().tab_owning(pane).unwrap();
        (tab.id.uuid(), tab.focused_session_id)
    };
    let (tab, _) = opened.cx.update(|cx| focused(cx));
    for cover in COVERS {
        opened.cx.update(|cx| {
            cover_detail(cover, cx);

            let refused = pane_requests::split_pane(&split_of(None), cx).err();
            assert_eq!(refused, Some(ControlRefusal::NothingInView {}), "{cover:?}");
            pane_requests::split_pane(&split_of(Some(tab)), cx).unwrap();
            assert_eq!(focused(cx), (tab, pane), "{cover:?}");
        });
    }
    opened.cx.update(|cx| {
        uncover_detail(cx);
        let split = pane_requests::split_pane(&split_of(None), cx).unwrap();
        assert_eq!(focused(cx), (tab, split.pane));
    });
}

#[test]
fn the_selected_worktree_is_in_view_to_every_listing_mid_stage_but_not_under_a_cover() {
    let opened = a_pane_in_each_worktree();
    let cx = opened.cx.clone();
    let window = opened.window;
    let repository = &WorktreeId::new(REPOSITORY);
    let id = control_id::worktree(REPOSITORY).to_string();
    let expect_in_view = |expected: &[&str], told: Option<&str>| {
        opened.cx.run_until_parked();
        opened.cx.update(|cx| {
            let sidebar = window.read(cx).unwrap().sidebar().read(cx).record(cx);
            let tabs = listed(tab_descriptions::list_tabs(None, cx).unwrap());
            assert_eq!(
                in_view_among(&listed(list_worktrees(None, cx).unwrap())),
                expected
            );
            assert_eq!(
                in_view_among(&sidebar["projects"][0]["worktrees"]),
                expected
            );
            assert_eq!(in_view_among(&tabs["worktrees"]), expected);
            assert_eq!(tabs["worktreeInView"].as_str(), told);
            assert_eq!(
                named_worktree_or_in_view(None, cx).ok().as_ref(),
                told.map(|_| repository)
            );
        });
    };
    expect_in_view(&[&id], Some(&id));

    for cover in COVERS {
        cx.update(|cx| cover_detail(cover, cx));
        expect_in_view(&[], None);
    }
    cx.update(|cx| {
        uncover_detail(cx);
        worktrees::begin_creation_for_test(repository, &ProjectId::new(REPOSITORY), cx);
    });
    expect_in_view(&[&id], Some(&id));
}

#[test]
fn a_worktree_lists_no_panes_while_a_removals_pane_covers_its_tabs() {
    let opened = a_pane_in_each_worktree();
    let repository = WorktreeId::new(REPOSITORY);
    let expect_panes = |expected: usize| {
        let cx = opened.cx.clone();
        cx.run_until_parked();
        let sidebar = cx.update(|cx| {
            let workspace = opened.window.read(cx).unwrap();
            workspace.sidebar().read(cx).record(cx)
        });
        let worktrees = sidebar["projects"][0]["worktrees"].as_array().unwrap();
        let in_view = worktrees.iter().find(|it| it["isInView"] == true).unwrap();
        assert_eq!(in_view["panes"].as_array().unwrap().len(), expected);
        let drawn = VisualTestContext::from_window(opened.window.into(), &cx)
            .debug_bounds("pane-row 0")
            .is_some();
        assert_eq!(drawn, expected > 0);
    };
    expect_panes(1);

    opened.cx.clone().update(|cx| {
        let stage = Stage::RemovingWorktree {
            moves_to_trash: false,
        };
        begin_stage_for_test(&repository, &ProjectId::new(&repository), stage, cx);
    });
    expect_panes(0);

    opened
        .cx
        .clone()
        .update(|cx| dismiss_stage_for_test(&repository, cx));
    expect_panes(1);
}

#[test]
fn selecting_a_worktree_takes_down_the_cover_over_it() {
    let opened = a_pane_in_each_worktree();
    for cover in COVERS {
        opened.cx.update(|cx| {
            cover_detail(cover, cx);
            let reply = select_worktree(&control_id::worktree(REPOSITORY), cx);
            assert_eq!(reply, Ok(()));
            assert_eq!(
                crate::workspace::worktree_in_view(cx).map(WorktreeId::as_path),
                Some(Path::new(REPOSITORY)),
                "{cover:?}"
            );
        });
    }
}

#[test]
fn info_gives_the_title_of_the_sheet_or_alert_over_each_window() {
    let mut opened = a_pane_in_each_worktree();
    let window = opened.window;
    let sheets = |cx: &mut gpui::TestAppContext| -> Vec<Option<String>> {
        cx.run_until_parked();
        let told = listed(cx.update(info));
        let windows = told["windows"].as_array().unwrap().iter();
        windows
            .map(|it| Some(it.as_object()?.get("sheet")?.as_str()?.to_owned()))
            .collect()
    };
    opened.cx.update(|cx| settings::show(None, cx));
    assert_eq!(sheets(&mut opened.cx), [None, None]);

    window
        .update(&mut opened.cx, |workspace, window, cx| {
            let command = multishell_core::model::settings::ShortcutCommand::NewWorktree;
            workspace.run_menu_command(command, window, cx);
        })
        .unwrap();
    assert_eq!(
        sheets(&mut opened.cx),
        [Some("New Worktree".to_owned()), None]
    );

    let settings = opened.cx.update(|cx| settings::window_handle(cx)).unwrap();
    for (over, title) in [
        (settings, "First"),
        (settings, "Second"),
        (window.into(), "Third"),
    ] {
        over.update(&mut opened.cx, |_, window, cx| {
            let words = AlertWords::new(title.to_owned(), String::new());
            drop(show_alert(&words, window, cx));
        })
        .unwrap();
    }
    assert_eq!(
        sheets(&mut opened.cx),
        [Some("Third".to_owned()), Some("First".to_owned())]
    );
}
