//! `tabs list` and `tabs show`: each tab and pane, a field with no
//! value left out. Neither starts a saved tab's shells.

use gpui::App;
use multishell_core::model::tabs::{PaneNode, TabId, TabRef, TerminalTab, weights_of};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::PaneId;
use multishell_core::shared::layout::split_sizes;
use multishell_daemon::control::{ControlRefusal, ControlReply, WorktreeControlId, control_id};
use serde_json::{Value, json};
use uuid::Uuid;

use super::json_reply;
use super::lookups::named_worktree;
use crate::agents::agent_at_prompt;
use crate::find::FindBarReport;
use crate::json_record::{with_fields, without_missing};
use crate::tabs::{OpenPanes, TabArea, raw_pane_title};
use crate::words::t;
use crate::workspace::{PanePlace, Workspace, open_workspace, uncovered_selected_worktree};
use crate::workspace_state::saved_workspace;

/// Every worktree's tabs, or those of the one named.
pub(super) fn list_tabs(
    worktree: Option<&WorktreeControlId>,
    cx: &App,
) -> Result<ControlReply, ControlRefusal> {
    let saved = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    let listed: Vec<&Worktree> = match worktree {
        None => saved.worktrees.iter().collect(),
        Some(id) => vec![named_worktree(id, cx)?],
    };
    let window = open_workspace(cx);
    let worktrees: Vec<Value> = listed
        .into_iter()
        .map(|worktree| worktree_listing(saved, worktree, window, cx))
        .collect();
    Ok(json_reply(&without_missing(json!({
        "worktrees": worktrees,
        "worktreeInView": uncovered_selected_worktree(cx).map(control_id::worktree),
    }))))
}

pub(super) fn show_tab(id: Uuid, cx: &App) -> Result<ControlReply, ControlRefusal> {
    let window = open_workspace(cx);
    describe_tab(id, window, cx).map(|description| json_reply(&description))
}

/// `window` is passed in, since it cannot be read through its handle while
/// a request is updating it.
pub(super) fn describe_tab(
    id: Uuid,
    window: Option<&Workspace>,
    cx: &App,
) -> Result<Value, ControlRefusal> {
    let no_tab = ControlRefusal::NoTab { id };
    let saved = saved_workspace(cx).ok_or_else(|| no_tab.clone())?;
    let tab = saved.tab_ref(TabId::from_uuid(id)).ok_or(no_tab)?;
    let layout = tab
        .terminal()
        .map(|tab| layout(&tab.root, &|pane| pane_frame(pane, window, cx)));
    let find = find_bar(tab, window, cx);
    let added = json!({
        "worktree": control_id::worktree(tab.worktree_id()),
        "layout": layout,
        "find": find.as_ref().map(find_description),
    });
    Ok(with_fields(tab_entry(saved, tab, window, cx), added))
}

fn worktree_listing(
    saved: &SavedWorkspace,
    worktree: &Worktree,
    window: Option<&Workspace>,
    cx: &App,
) -> Value {
    let id = worktree.id();
    let weights: Vec<f64> = saved.groups_in(id).map(|group| group.weight).collect();
    let tabs: Vec<Value> = saved
        .tabs_in_strip_order(id)
        .map(|tab| {
            let panes = tab
                .terminal()
                .map(|tab| pane_entries(saved, tab, window, cx));
            with_fields(tab_entry(saved, tab, window, cx), json!({ "panes": panes }))
        })
        .collect();
    let active = saved
        .focused_group(id)
        .and_then(|group| saved.shown_tab_ref(group));
    without_missing(json!({
        "id": control_id::worktree(id),
        "name": saved.display_name_of(worktree),
        "isInView": uncovered_selected_worktree(cx) == Some(id),
        "groupShares": split_sizes(&weights, 1.0),
        "tabs": tabs,
        "activeTab": active.map(|tab| tab.id().to_string()),
    }))
}

/// What `tabs list` and `tabs show` both say of a tab.
fn tab_entry(saved: &SavedWorkspace, tab: TabRef, window: Option<&Workspace>, cx: &App) -> Value {
    let (kind, title) = match tab {
        TabRef::Terminal(tab) => {
            let panes = window.map(|window| window.panes().read(cx));
            let focused = tab.focused_session_id;
            ("terminal", pane_title(saved, tab, focused, panes))
        }
        TabRef::File(tab) => ("file", saved.file_tab_title(tab)),
        TabRef::AllChanges(_) => ("all-changes", t!("all-changes-tab-title")),
    };
    let of_its_kind = match tab {
        TabRef::Terminal(tab) => {
            let state = window.and_then(|window| window.panes().read(cx).state_of_tab(tab));
            json!({
                "focusedPane": tab.focused_session_id.to_string(),
                "state": state.map(|state| state.word()),
            })
        }
        TabRef::File(tab) => {
            let view = tab_area(&tab.worktree_id, window, cx).and_then(|it| it.file_tab(tab.id));
            json!({
                "path": tab.path,
                "isDeleted": view.is_some_and(|view| view.read(cx).is_file_gone()),
            })
        }
        TabRef::AllChanges(_) => json!({}),
    };
    let entry = json!({
        "id": tab.id().to_string(),
        "kind": kind,
        "title": title,
        "isShown": saved.is_shown_in_group(tab.id(), tab.group_id()),
    });
    with_fields(entry, of_its_kind)
}

fn tab_area<'a>(
    worktree: &WorktreeId,
    window: Option<&'a Workspace>,
    cx: &'a App,
) -> Option<&'a TabArea> {
    Some(window?.made_tab_area(worktree)?.read(cx))
}

fn find_bar(tab: TabRef, window: Option<&Workspace>, cx: &App) -> Option<FindBarReport> {
    let area = tab_area(tab.worktree_id(), window, cx)?;
    area.file_view(tab.id())?.find_bar_report(cx)
}

pub(super) fn find_description(find: &FindBarReport) -> Value {
    without_missing(json!({
        "text": find.text,
        "total": find.total,
        "selected": find.selected,
    }))
}

fn pane_title(
    saved: &SavedWorkspace,
    tab: &TerminalTab,
    pane: PaneId,
    panes: Option<&OpenPanes>,
) -> String {
    raw_pane_title(
        tab,
        saved.session(pane),
        panes.and_then(|panes| panes.summary(pane)),
    )
}

fn pane_entries(
    saved: &SavedWorkspace,
    tab: &TerminalTab,
    window: Option<&Workspace>,
    cx: &App,
) -> Value {
    let panes = window.map(|window| window.panes().read(cx));
    tab.session_ids()
        .into_iter()
        .map(|pane| pane_entry(saved, tab, pane, panes))
        .collect()
}

/// What `tabs list` and a pane's own description both say of a pane.
pub(super) fn pane_entry(
    saved: &SavedWorkspace,
    tab: &TerminalTab,
    pane: PaneId,
    panes: Option<&OpenPanes>,
) -> Value {
    let summary = panes.and_then(|panes| panes.summary(pane));
    without_missing(json!({
        "id": pane.to_string(),
        "title": pane_title(saved, tab, pane, panes),
        "isLive": panes.is_some_and(|panes| panes.has_shell(pane)),
        "agent": agent_at_prompt(summary, saved.session(pane)),
        "state": summary.and_then(|summary| summary.state).map(|state| state.word()),
    }))
}

/// In points from the window's top left; `None` for a pane not on screen.
fn pane_frame(pane: PaneId, window: Option<&Workspace>, cx: &App) -> Option<Value> {
    let PanePlace::Shown(Some(bounds)) = window?.place_of_pane(pane, cx) else {
        return None;
    };
    Some(json!({
        "x": f64::from(bounds.origin.x),
        "y": f64::from(bounds.origin.y),
        "width": f64::from(bounds.size.width),
        "height": f64::from(bounds.size.height),
    }))
}

/// A pane, or a split of others with the share of it each takes, summing to 1.
fn layout(node: &PaneNode, frame: &impl Fn(PaneId) -> Option<Value>) -> Value {
    match node {
        PaneNode::Terminal(pane) => without_missing(json!({
            "pane": pane.to_string(),
            "frame": frame(*pane),
        })),
        PaneNode::Split { axis, sides } => json!({
            "axis": axis,
            "shares": split_sizes(&weights_of(sides), 1.0),
            "children": sides.iter().map(|side| layout(&side.pane, frame)).collect::<Vec<_>>(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, WindowHandle};
    use multishell_core::shared::layout::{SplitAxis, TabPlacement};
    use multishell_core::store::WorkspaceStore;
    use multishell_daemon::{SessionState, SessionSummary};

    use super::*;
    use crate::workspace::tests::{
        FEATURE, REPOSITORY, hear_summary_in, store_with_one_project, window_over,
    };

    fn main_window_over(store: WorkspaceStore) -> (TestAppContext, WindowHandle<Workspace>) {
        let (cx, window) = window_over(store);
        cx.run_until_parked();
        (cx, window)
    }

    fn printed(reply: &ControlReply) -> Value {
        serde_json::from_str(reply.output.as_deref().unwrap()).unwrap()
    }

    #[test]
    fn a_split_tab_is_shown_with_each_splits_shares_and_the_frame_of_each_pane_on_screen() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new(REPOSITORY);
        let tab = store.open_tab(repository, None, None).unwrap();
        let first = tab.focused_session_id;
        let second = store
            .split_pane(first, SplitAxis::Horizontal, None, false)
            .unwrap();
        store.set_split_weights(&[3.0, 1.0], &[], tab.id);
        store.select_worktree(Some(repository));
        let (cx, _window) = main_window_over(store);

        let shown = printed(&cx.update(|cx| show_tab(tab.id.uuid(), cx)).unwrap());

        assert_eq!(shown["kind"], "terminal");
        assert_eq!(shown["worktree"], json!(control_id::worktree(REPOSITORY)));
        assert_eq!(shown["isShown"], true);
        assert_eq!(shown["focusedPane"], first.to_string());
        let layout = &shown["layout"];
        assert_eq!(layout["axis"], "horizontal");
        assert_eq!(layout["shares"], json!([0.75, 0.25]));
        assert_eq!(layout["children"][0]["pane"], first.to_string());
        assert_eq!(layout["children"][1]["pane"], second.to_string());
        let width = |child: usize| {
            layout["children"][child]["frame"]["width"]
                .as_f64()
                .unwrap()
        };
        assert!((width(0) - 3.0 * width(1)).abs() < 1.0, "{layout}");
        let x = |child: usize| layout["children"][child]["frame"]["x"].as_f64().unwrap();
        assert!(x(1) > x(0) + width(0), "{layout}");
    }

    #[test]
    fn a_tab_of_a_worktree_not_opened_is_shown_with_no_frame_and_starts_no_shell() {
        let (_folder, mut store) = store_with_one_project();
        let tab = store
            .open_tab(&WorktreeId::new(FEATURE), None, None)
            .unwrap();
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
        let (mut cx, window) = main_window_over(store);

        let shown = printed(&cx.update(|cx| show_tab(tab.id.uuid(), cx)).unwrap());
        let listed = printed(
            &cx.update(|cx| list_tabs(Some(&control_id::worktree(FEATURE)), cx))
                .unwrap(),
        );
        cx.run_until_parked();

        assert!(shown["layout"].get("frame").is_none());
        assert_eq!(
            listed["worktrees"][0]["tabs"][0]["panes"][0]["isLive"],
            false
        );
        let has_shell = window
            .update(&mut cx, |workspace, _, cx| {
                let panes = workspace.panes().read(cx);
                panes.pane(tab.focused_session_id).is_some()
            })
            .unwrap();
        assert!(!has_shell);
    }

    #[test]
    fn every_worktree_is_listed_with_its_groups_shares_and_its_tabs_in_strip_order() {
        let (_folder, mut store) = store_with_one_project();
        let repository = &WorktreeId::new(REPOSITORY);
        let left = store.open_tab(repository, None, None).unwrap();
        let right = store.open_tab(repository, None, None).unwrap();
        store
            .move_tab_to_new_group(right.id, TabPlacement::After, right.group_id)
            .unwrap();
        store.set_group_weights(&[1.0, 3.0], &WorktreeId::new(REPOSITORY));
        store.open_file_tab("src/main.rs", repository);
        store.select_worktree(Some(repository));
        let file = store.workspace().file_tabs[0].id;
        let (mut cx, window) = main_window_over(store);
        let summary = SessionSummary {
            state: Some(SessionState::Waiting),
            title: Some("make".to_owned()),
            agent: Some("claude".to_owned()),
            ..SessionSummary::default()
        };
        hear_summary_in(window, left.focused_session_id, summary, &mut cx);

        let listing = printed(&cx.update(|cx| list_tabs(None, cx)).unwrap());

        assert_eq!(
            listing["worktreeInView"],
            json!(control_id::worktree(REPOSITORY))
        );
        let [main, feature] = listing["worktrees"].as_array().unwrap().as_slice() else {
            panic!("{listing}");
        };
        assert_eq!(main["isInView"], true);
        assert_eq!(main["groupShares"], json!([0.25, 0.75]));
        assert_eq!(main["activeTab"], file.to_string());
        let tabs = main["tabs"].as_array().unwrap();
        let ids: Vec<&Value> = tabs.iter().map(|tab| &tab["id"]).collect();
        assert_eq!(*ids[0], left.id.to_string());
        assert_eq!(ids.len(), 3, "{listing}");
        assert_eq!(
            tabs[0],
            json!({
                "id": left.id.to_string(),
                "kind": "terminal",
                "title": "make",
                "isShown": true,
                "focusedPane": left.focused_session_id.to_string(),
                "state": "attention",
                "panes": [{
                    "id": left.focused_session_id.to_string(),
                    "title": "make",
                    "isLive": false,
                    "agent": "claude",
                    "state": "attention",
                }],
            })
        );
        let file_entry = tabs.iter().find(|tab| tab["kind"] == "file").unwrap();
        assert_eq!(
            file_entry,
            &json!({
                "id": file.to_string(),
                "kind": "file",
                "title": "main.rs",
                "isShown": true,
                "path": "src/main.rs",
                "isDeleted": false,
            })
        );
        assert_eq!(feature["tabs"], json!([]));
        assert!(feature.get("activeTab").is_none());
        assert_eq!(feature["isInView"], false);
    }

    #[test]
    fn a_worktree_or_tab_not_there_is_refused_by_its_id() {
        let (_folder, store) = store_with_one_project();
        let (cx, _window) = main_window_over(store);
        let missing = Uuid::from_u128(9);

        let listed = cx.update(|cx| list_tabs(Some(&"w-00000000".into()), cx));
        let shown = cx.update(|cx| show_tab(missing, cx));

        assert_eq!(
            listed.err(),
            Some(ControlRefusal::NoWorktree {
                id: "w-00000000".into()
            })
        );
        assert_eq!(shown, Err(ControlRefusal::NoTab { id: missing }));
    }

    #[test]
    fn an_all_changes_tab_is_shown_with_no_path_panes_or_find_bar_that_is_down() {
        let (_folder, mut store) = store_with_one_project();
        let repository = WorktreeId::new(REPOSITORY);
        let tab = store.open_all_changes_tab(&repository).unwrap().id;
        store.select_worktree(Some(&repository));
        let (cx, _window) = main_window_over(store);

        let shown = printed(&cx.update(|cx| show_tab(tab.uuid(), cx)).unwrap());

        assert_eq!(
            shown,
            json!({
                "id": tab.to_string(),
                "kind": "all-changes",
                "title": t!("all-changes-tab-title"),
                "isShown": true,
                "worktree": control_id::worktree(REPOSITORY),
            })
        );
    }

    #[test]
    fn a_find_bar_is_described_with_its_matches_and_left_uncounted_where_they_are_not_known() {
        let counted = FindBarReport {
            text: "new".to_owned(),
            total: Some(2),
            selected: Some(0),
        };
        assert_eq!(
            find_description(&counted),
            json!({ "text": "new", "total": 2, "selected": 0 })
        );
        let uncounted = FindBarReport {
            total: None,
            selected: None,
            ..counted
        };
        assert_eq!(find_description(&uncounted), json!({ "text": "new" }));
    }
}
