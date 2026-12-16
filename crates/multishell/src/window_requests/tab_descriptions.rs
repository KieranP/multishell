//! `tabs list` and `tabs show`: each tab and pane as the Swift app printed
//! it, a field it had no value for left out. Neither starts a saved tab's shells.

use gpui::App;
use multishell_core::model::tabs::{PaneNode, TabId, TabRef, TerminalTab};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::id::SessionId;
use multishell_daemon::SessionState;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id, wire_uuid};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{json_reply, main_window, no_window};
use crate::agents::agent_at_prompt;
use crate::find::FindBarReport;
use crate::tabs::{OpenPanes, PanePlace, TabArea, raw_pane_title, split_sizes};
use crate::words::t;
use crate::workspace::{Workspace, worktree_in_view};
use crate::workspace_state::saved_workspace;
use crate::worktrees::{display_name, state_word, worktree_with_control_id};

/// Every worktree's tabs, or those of the one named.
pub(super) fn list_tabs(worktree: Option<&str>, cx: &App) -> ControlReply {
    let Some(saved) = saved_workspace(cx) else {
        return no_window();
    };
    let listed: Vec<&Worktree> = match worktree {
        None => saved.worktrees.iter().collect(),
        Some(id) => match worktree_with_control_id(saved, id) {
            Some(worktree) => vec![worktree],
            None => return ControlReply::refused(ControlRefusal::NoWorktree { id: id.to_owned() }),
        },
    };
    let window = main_window(cx).and_then(|handle| handle.read(cx).ok());
    let worktrees: Vec<Value> = listed
        .into_iter()
        .map(|worktree| worktree_listing(saved, worktree, window, cx))
        .collect();
    let mut listing = json!({ "worktrees": worktrees });
    if let Some(shown) = worktree_in_view(cx) {
        listing["worktreeInView"] = json!(worktree_control_id(shown));
    }
    json_reply(&listing)
}

pub(super) fn show_tab(id: Uuid, cx: &App) -> ControlReply {
    let window = main_window(cx).and_then(|handle| handle.read(cx).ok());
    match describe_tab(id, window, cx) {
        Ok(description) => json_reply(&description),
        Err(refusal) => ControlReply::refused(refusal),
    }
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
    let mut description = tab_entry(saved, tab, window, cx);
    description["worktree"] = json!(worktree_control_id(tab.worktree_id()));
    match tab {
        TabRef::Terminal(tab) => {
            description["layout"] = layout(&tab.root, &|pane| pane_frame(pane, window, cx));
        }
        TabRef::File(_) | TabRef::AllChanges(_) => {
            if let Some(find) = find_bar(tab, window, cx) {
                description["find"] = find_description(&find);
            }
        }
    }
    Ok(description)
}

fn worktree_control_id(id: &WorktreeId) -> String {
    control_id::worktree(&id.display().to_string())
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
        .groups_in(id)
        .flat_map(|group| saved.tabs_in_group(group.id))
        .map(|tab| {
            let mut entry = tab_entry(saved, tab, window, cx);
            if let TabRef::Terminal(tab) = tab {
                entry["panes"] = pane_entries(saved, tab, window, cx);
            }
            entry
        })
        .collect();
    let mut listing = json!({
        "id": worktree_control_id(id),
        "name": display_name(saved, worktree),
        "isInView": worktree_in_view(cx) == Some(id),
        "groupShares": split_sizes(&weights, 1.0),
        "tabs": tabs,
    });
    let active = saved
        .focused_group(id)
        .and_then(|group| saved.shown_tab_ref(group));
    if let Some(active) = active {
        listing["activeTab"] = json!(wire_uuid::text(active.id().uuid()));
    }
    listing
}

/// What `tabs list` and `tabs show` both say of a tab.
fn tab_entry(saved: &SavedWorkspace, tab: TabRef, window: Option<&Workspace>, cx: &App) -> Value {
    let (kind, title) = match tab {
        TabRef::Terminal(tab) => {
            let panes = window.map(|window| window.panes().read(cx));
            let focused = tab.focused_session_id;
            ("terminal", pane_title(saved, tab, focused, panes, cx))
        }
        TabRef::File(tab) => ("file", saved.file_tab_title(tab)),
        TabRef::AllChanges(_) => ("all-changes", t!("all-changes-tab-title")),
    };
    let is_shown = saved
        .group(tab.group_id())
        .is_some_and(|group| group.shown_tab_id == Some(tab.id()));
    let mut entry = json!({
        "id": wire_uuid::text(tab.id().uuid()),
        "kind": kind,
        "title": title,
        "isShown": is_shown,
    });
    match tab {
        TabRef::Terminal(tab) => {
            entry["focusedPane"] = json!(wire_uuid::text(tab.focused_session_id.uuid()));
            let state = window.and_then(|window| window.panes().read(cx).state_of_tab(tab, cx));
            set_state(&mut entry, state);
        }
        TabRef::File(tab) => {
            entry["path"] = json!(tab.path);
            entry["isDeleted"] = json!(
                tab_area(&tab.worktree_id, window, cx)
                    .and_then(|area| area.file_tab(tab.id))
                    .is_some_and(|view| view.read(cx).is_file_gone())
            );
        }
        TabRef::AllChanges(_) => {}
    }
    entry
}

fn set_state(entry: &mut Value, state: Option<SessionState>) {
    if let Some(state) = state {
        entry["state"] = json!(state_word(state));
    }
}

fn tab_area<'a>(
    worktree: &WorktreeId,
    window: Option<&'a Workspace>,
    cx: &'a App,
) -> Option<&'a TabArea> {
    let (_, area) = window?.tab_areas().find(|(id, _)| *id == worktree)?;
    Some(area.read(cx))
}

fn find_bar(tab: TabRef, window: Option<&Workspace>, cx: &App) -> Option<FindBarReport> {
    let area = tab_area(tab.worktree_id(), window, cx)?;
    match tab {
        TabRef::Terminal(_) => None,
        TabRef::File(tab) => area.file_tab(tab.id)?.read(cx).find_bar_report(),
        TabRef::AllChanges(tab) => area.all_changes_tab(tab.id)?.read(cx).find_bar_report(),
    }
}

pub(super) fn find_description(find: &FindBarReport) -> Value {
    let mut description = json!({ "text": find.text });
    if let Some(total) = find.total {
        description["total"] = json!(total);
    }
    if let Some(selected) = find.selected {
        description["selected"] = json!(selected);
    }
    description
}

fn pane_title(
    saved: &SavedWorkspace,
    tab: &TerminalTab,
    pane: SessionId,
    panes: Option<&OpenPanes>,
    cx: &App,
) -> String {
    raw_pane_title(
        tab,
        saved.session(pane).map(|session| session.title.as_str()),
        panes.and_then(|panes| panes.summary(pane, cx)),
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
        .map(|pane| pane_entry(saved, tab, pane, panes, cx))
        .collect()
}

/// What `tabs list` and a pane's own description both say of a pane.
pub(super) fn pane_entry(
    saved: &SavedWorkspace,
    tab: &TerminalTab,
    pane: SessionId,
    panes: Option<&OpenPanes>,
    cx: &App,
) -> Value {
    let summary = panes.and_then(|panes| panes.summary(pane, cx));
    let mut entry = json!({
        "id": wire_uuid::text(pane.uuid()),
        "title": pane_title(saved, tab, pane, panes, cx),
        "isLive": panes.is_some_and(|panes| panes.has_shell(pane, cx)),
    });
    if let Some(agent) = agent_at_prompt(summary, saved.session(pane)) {
        entry["agent"] = json!(agent);
    }
    set_state(&mut entry, summary.and_then(|summary| summary.state));
    entry
}

/// In points from the window's top left; `None` for a pane not on screen.
fn pane_frame(pane: SessionId, window: Option<&Workspace>, cx: &App) -> Option<Value> {
    let PanePlace::Shown(Some(bounds)) = window?.place_of_pane(pane.uuid(), cx) else {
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
fn layout(node: &PaneNode, frame: &impl Fn(SessionId) -> Option<Value>) -> Value {
    match node {
        PaneNode::Terminal(pane) => {
            let mut leaf = json!({ "pane": wire_uuid::text(pane.uuid()) });
            if let Some(frame) = frame(*pane) {
                leaf["frame"] = frame;
            }
            leaf
        }
        PaneNode::Split {
            axis,
            children,
            weights,
        } => json!({
            "axis": axis,
            "shares": split_sizes(weights, 1.0),
            "children": children.iter().map(|child| layout(child, frame)).collect::<Vec<_>>(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{TestAppContext, WindowHandle};
    use multishell_core::shared::layout::{SplitAxis, TabPlacement};
    use multishell_core::store::WorkspaceStore;
    use multishell_daemon::{SessionSummary, SessionUpdate};

    use super::*;
    use crate::window_requests::MainWindow;
    use crate::workspace::tests::{store_with_one_project, window_over};

    const REPOSITORY: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";

    fn main_window_over(store: WorkspaceStore) -> (TestAppContext, WindowHandle<Workspace>) {
        let (cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
        cx.run_until_parked();
        (cx, window)
    }

    fn printed(reply: &ControlReply) -> Value {
        serde_json::from_str(reply.output.as_deref().unwrap()).unwrap()
    }

    fn id_text(id: Uuid) -> Value {
        json!(wire_uuid::text(id))
    }

    #[test]
    fn a_split_tab_is_shown_with_each_splits_shares_and_the_frame_of_each_pane_on_screen() {
        let (_folder, mut store) = store_with_one_project();
        let repository = Path::new(REPOSITORY);
        let tab = store.open_tab(repository, None, None).unwrap();
        let first = tab.focused_session_id;
        let second = store
            .split_pane(first, SplitAxis::Horizontal, None, false)
            .unwrap();
        store.set_split_weights(&[3.0, 1.0], &[], tab.id);
        store.select_worktree(Some(repository));
        let (cx, _window) = main_window_over(store);

        let shown = printed(&cx.update(|cx| show_tab(tab.id.uuid(), cx)));

        assert_eq!(shown["kind"], "terminal");
        assert_eq!(shown["worktree"], json!(control_id::worktree(REPOSITORY)));
        assert_eq!(shown["isShown"], true);
        assert_eq!(shown["focusedPane"], id_text(first.uuid()));
        let layout = &shown["layout"];
        assert_eq!(layout["axis"], "horizontal");
        assert_eq!(layout["shares"], json!([0.75, 0.25]));
        assert_eq!(layout["children"][0]["pane"], id_text(first.uuid()));
        assert_eq!(layout["children"][1]["pane"], id_text(second.uuid()));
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
        let tab = store.open_tab(Path::new(FEATURE), None, None).unwrap();
        store.select_worktree(Some(Path::new(REPOSITORY)));
        let (mut cx, window) = main_window_over(store);

        let shown = printed(&cx.update(|cx| show_tab(tab.id.uuid(), cx)));
        let listed = printed(&cx.update(|cx| list_tabs(Some(&control_id::worktree(FEATURE)), cx)));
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
        let repository = Path::new(REPOSITORY);
        let left = store.open_tab(repository, None, None).unwrap();
        let right = store.open_tab(repository, None, None).unwrap();
        store
            .move_tab_to_new_group(right.id, TabPlacement::After, right.group_id)
            .unwrap();
        store.set_group_weights(&[1.0, 3.0], &PathBuf::from(REPOSITORY));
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
        window
            .update(&mut cx, |workspace, _, cx| {
                let panes = workspace.panes().read(cx);
                let terminal = panes.pane(left.focused_session_id).unwrap().clone();
                terminal.update(cx, |terminal, cx| {
                    terminal.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                });
            })
            .unwrap();

        let listing = printed(&cx.update(|cx| list_tabs(None, cx)));

        assert_eq!(
            listing["worktreeInView"],
            json!(control_id::worktree(REPOSITORY))
        );
        let [main, feature] = listing["worktrees"].as_array().unwrap().as_slice() else {
            panic!("{listing}");
        };
        assert_eq!(main["isInView"], true);
        assert_eq!(main["groupShares"], json!([0.25, 0.75]));
        assert_eq!(main["activeTab"], id_text(file.uuid()));
        let tabs = main["tabs"].as_array().unwrap();
        let ids: Vec<&Value> = tabs.iter().map(|tab| &tab["id"]).collect();
        assert_eq!(ids[0], &id_text(left.id.uuid()));
        assert_eq!(ids.len(), 3, "{listing}");
        assert_eq!(
            tabs[0],
            json!({
                "id": wire_uuid::text(left.id.uuid()),
                "kind": "terminal",
                "title": "make",
                "isShown": true,
                "focusedPane": wire_uuid::text(left.focused_session_id.uuid()),
                "state": "attention",
                "panes": [{
                    "id": wire_uuid::text(left.focused_session_id.uuid()),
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
                "id": wire_uuid::text(file.uuid()),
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

        let listed = cx.update(|cx| list_tabs(Some("w-00000000"), cx));
        let shown = cx.update(|cx| show_tab(missing, cx));

        assert_eq!(
            listed.refusal,
            Some(ControlRefusal::NoWorktree {
                id: "w-00000000".to_owned()
            })
        );
        assert_eq!(shown.refusal, Some(ControlRefusal::NoTab { id: missing }));
    }

    #[test]
    fn an_all_changes_tab_is_shown_with_no_path_panes_or_find_bar_that_is_down() {
        let (_folder, mut store) = store_with_one_project();
        let repository = PathBuf::from(REPOSITORY);
        let tab = store.open_all_changes_tab(&repository).unwrap().id;
        store.select_worktree(Some(&repository));
        let (cx, _window) = main_window_over(store);

        let shown = printed(&cx.update(|cx| show_tab(tab.uuid(), cx)));

        assert_eq!(
            shown,
            json!({
                "id": wire_uuid::text(tab.uuid()),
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
