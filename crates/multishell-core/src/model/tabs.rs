//! A worktree's tabs of every kind and the groups they sit in, as the state
//! file holds them; see Docs/design/tabs-and-groups/groups-and-dragging.md.

mod pane_directions;
mod pane_tree;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use pane_directions::{DividerPlace, PaneDirection};
pub use pane_tree::PaneNode;

use super::worktree::WorktreeId;
use crate::shared::decoding::tolerant;
use crate::shared::id::{SessionId, uuid_id};
use crate::shared::layout::usable_weight;

uuid_id!(
    /// A tab of any kind: every kind draws from one space, so a group names
    /// any of them by id.
    TabId
);

uuid_id!(
    /// A group of tabs side by side in a worktree's terminal area.
    GroupId
);

impl GroupId {
    /// What a tab written before groups existed carries, all zeros.
    /// `Workspace::adopt_ungrouped_tabs` gives every one a real group.
    pub(crate) fn unassigned() -> GroupId {
        GroupId::from_uuid(uuid::Uuid::nil())
    }
}

/// A tab with no group read is one saved before groups existed.
fn tolerant_group<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<GroupId, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(GroupId::deserialize(value).unwrap_or_else(|_| GroupId::unassigned()))
}

fn unassigned_group() -> GroupId {
    GroupId::unassigned()
}

/// What `try?` read in Swift: a value of the wrong shape costs itself alone.
fn tolerant_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    Ok(Option::<T>::deserialize(value).ok().flatten())
}

/// One tab in a worktree's terminal area, owning a pane tree. Everything but
/// the group is required, a tab with no tree being no tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalTab {
    pub id: TabId,
    #[serde(rename = "worktreeID", deserialize_with = "super::worktree::path_id")]
    pub worktree_id: WorktreeId,
    #[serde(
        rename = "groupID",
        default = "unassigned_group",
        deserialize_with = "tolerant_group"
    )]
    pub group_id: GroupId,
    pub root: PaneNode,
    #[serde(rename = "focusedSessionID")]
    pub focused_session_id: SessionId,
    /// Set by the user; while present it wins over what the shell reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_title: Option<String>,
}

impl TerminalTab {
    pub fn new(
        worktree_id: WorktreeId,
        group_id: GroupId,
        root: PaneNode,
        focused: SessionId,
    ) -> TerminalTab {
        TerminalTab {
            id: TabId::new(),
            worktree_id,
            group_id,
            root,
            focused_session_id: focused,
            custom_title: None,
        }
    }

    /// A tab of one pane.
    pub fn with_session(
        worktree_id: WorktreeId,
        group_id: GroupId,
        session: SessionId,
    ) -> TerminalTab {
        TerminalTab::new(worktree_id, group_id, PaneNode::Terminal(session), session)
    }

    pub fn session_ids(&self) -> Vec<SessionId> {
        self.root.session_ids()
    }
}

/// Where a file tab's view was scrolled to, by the file's line at the top, so
/// a new font size or the other layout keeps the place; saved at quit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTabScroll {
    pub line: i64,
    /// `line` numbers the committed side's text; the key is what it was first saved as.
    #[serde(rename = "isHEADsLine")]
    pub is_committed_line: bool,
    pub rows_from_line: f64,
    pub x: f64,
}

/// A read-only tab showing one file of its worktree; see
/// Docs/design/files/file-tabs.md.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTab {
    pub id: TabId,
    #[serde(rename = "worktreeID", deserialize_with = "super::worktree::path_id")]
    pub worktree_id: WorktreeId,
    #[serde(
        rename = "groupID",
        default = "unassigned_group",
        deserialize_with = "tolerant_group"
    )]
    pub group_id: GroupId,
    /// Relative to the worktree, as git lists it.
    pub path: String,
    #[serde(
        default,
        deserialize_with = "tolerant_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub scroll: Option<FileTabScroll>,
}

impl FileTab {
    pub fn new(worktree_id: WorktreeId, group_id: GroupId, path: String) -> FileTab {
        FileTab {
            id: TabId::new(),
            worktree_id,
            group_id,
            path,
            scroll: None,
        }
    }
}

/// Whether `path` names something inside a worktree: relative, with no `..`
/// and no empty part. A hand edit could otherwise point a tab anywhere.
pub fn is_contained(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Where an All changes tab was left: the file at the top and its scroll
/// within that file, so a re-read that adds rows above still lands there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllChangesScroll {
    pub path: String,
    pub scroll: FileTabScroll,
}

/// A read-only tab showing every change in its worktree as one diff, at most
/// one per worktree; see Docs/design/files/all-changes-tab.md.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllChangesTab {
    pub id: TabId,
    #[serde(rename = "worktreeID", deserialize_with = "super::worktree::path_id")]
    pub worktree_id: WorktreeId,
    #[serde(
        rename = "groupID",
        default = "unassigned_group",
        deserialize_with = "tolerant_group"
    )]
    pub group_id: GroupId,
    #[serde(
        default,
        deserialize_with = "tolerant_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub scroll: Option<AllChangesScroll>,
}

impl AllChangesTab {
    pub fn new(worktree_id: WorktreeId, group_id: GroupId) -> AllChangesTab {
        AllChangesTab {
            id: TabId::new(),
            worktree_id,
            group_id,
            scroll: None,
        }
    }
}

/// One group of tabs, left to right in `Workspace::tab_groups`. Id and worktree are
/// required, a group of nothing being no group; the rest default, costing that value alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: GroupId,
    #[serde(rename = "worktreeID", deserialize_with = "super::worktree::path_id")]
    pub worktree_id: WorktreeId,
    /// Share of the worktree's width relative to the other groups', so a
    /// removal needs no renormalising.
    #[serde(default = "equal_share", deserialize_with = "tolerant_weight")]
    pub weight: f64,
    /// The tab this group shows, of any kind. The key is what it was first saved as.
    #[serde(
        rename = "activeTabID",
        default,
        deserialize_with = "tolerant_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub shown_tab_id: Option<TabId>,
    /// Every tab in the group, of every kind, left to right. A file an older
    /// build wrote has none; the repair fills it from the tabs.
    #[serde(rename = "tabOrder", default, deserialize_with = "tolerant")]
    pub tab_order: Vec<TabId>,
}

fn equal_share() -> f64 {
    1.0
}

fn tolerant_weight<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(usable_weight(f64::deserialize(value).unwrap_or(1.0)))
}

impl TabGroup {
    pub fn new(worktree_id: WorktreeId) -> TabGroup {
        TabGroup {
            id: GroupId::new(),
            worktree_id,
            weight: 1.0,
            shown_tab_id: None,
            tab_order: Vec::new(),
        }
    }
}

/// A tab of any kind, as a group's strip lists them side by side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabRef<'a> {
    AllChanges(&'a AllChangesTab),
    File(&'a FileTab),
    Terminal(&'a TerminalTab),
}

impl TabRef<'_> {
    pub fn id(&self) -> TabId {
        match self {
            TabRef::AllChanges(tab) => tab.id,
            TabRef::File(tab) => tab.id,
            TabRef::Terminal(tab) => tab.id,
        }
    }

    pub fn worktree_id(&self) -> &WorktreeId {
        match self {
            TabRef::AllChanges(tab) => &tab.worktree_id,
            TabRef::File(tab) => &tab.worktree_id,
            TabRef::Terminal(tab) => &tab.worktree_id,
        }
    }

    pub fn group_id(&self) -> GroupId {
        match self {
            TabRef::AllChanges(tab) => tab.group_id,
            TabRef::File(tab) => tab.group_id,
            TabRef::Terminal(tab) => tab.group_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn tab_json(id: TabId, session: SessionId) -> String {
        format!(
            r#"{{ "id": "{id}", "worktreeID": "/repos/demo",
                 "root": {{ "terminal": {{ "_0": "{session}" }} }}, "focusedSessionID": "{session}" }}"#
        )
    }

    #[test]
    fn a_tab_saved_before_groups_reads_with_the_unassigned_group() {
        let (id, session) = (TabId::new(), SessionId::new());
        let tab: TerminalTab = serde_json::from_str(&tab_json(id, session)).unwrap();

        assert_eq!(tab.id, id);
        assert_eq!(tab.group_id, GroupId::unassigned());
        assert_eq!(
            GroupId::unassigned().to_string(),
            "00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(tab.worktree_id, PathBuf::from("/repos/demo"));
        assert_eq!(tab.root, PaneNode::Terminal(session));
    }

    #[test]
    fn a_tab_without_a_tree_is_no_tab() {
        let json = format!(
            r#"{{ "id": "{}", "worktreeID": "/w", "focusedSessionID": "{}" }}"#,
            TabId::new(),
            SessionId::new()
        );
        assert!(serde_json::from_str::<TerminalTab>(&json).is_err());
    }

    #[test]
    fn a_tab_is_written_with_the_keys_swift_wrote() {
        let group = GroupId::new();
        let mut tab = TerminalTab::with_session(PathBuf::from("/w"), group, SessionId::new());
        let plain = serde_json::to_value(&tab).unwrap();
        tab.custom_title = Some("Server".to_owned());
        let titled = serde_json::to_value(&tab).unwrap();

        let keys = |value: &Value| {
            let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
            keys.sort_unstable();
            keys
        };
        assert_eq!(
            keys(&plain),
            ["focusedSessionID", "groupID", "id", "root", "worktreeID"]
        );
        assert!(keys(&titled).contains(&"customTitle".to_owned()));
        assert_eq!(serde_json::from_value::<TerminalTab>(titled).unwrap(), tab);
    }

    #[test]
    fn a_group_missing_its_weight_order_and_shown_tab_takes_the_defaults() {
        let json = format!(
            r#"{{ "id": "{}", "worktreeID": "/w", "weight": 0, "activeTabID": 7 }}"#,
            GroupId::new()
        );
        let group: TabGroup = serde_json::from_str(&json).unwrap();

        assert_eq!(group.weight, 1.0);
        assert_eq!(group.shown_tab_id, None);
        assert!(group.tab_order.is_empty());
    }

    #[test]
    fn a_group_keeps_its_shown_tab_under_the_key_it_was_first_saved_as() {
        let mut group = TabGroup::new(PathBuf::from("/w"));
        let shown = TabId::new();
        group.shown_tab_id = Some(shown);
        group.tab_order = vec![shown];
        group.weight = 2.5;

        let written = serde_json::to_value(&group).unwrap();

        assert_eq!(written["activeTabID"], shown.to_string());
        assert_eq!(serde_json::from_value::<TabGroup>(written).unwrap(), group);
    }

    #[test]
    fn a_group_belonging_to_no_worktree_is_no_group() {
        let json = format!(r#"{{ "id": "{}" }}"#, GroupId::new());
        assert!(serde_json::from_str::<TabGroup>(&json).is_err());
    }

    #[test]
    fn a_file_tab_reads_back_its_scroll_and_costs_only_the_scroll_when_unreadable() {
        let mut tab = FileTab::new(
            PathBuf::from("/w"),
            GroupId::new(),
            "src/main.rs".to_owned(),
        );
        tab.scroll = Some(FileTabScroll {
            line: 12,
            is_committed_line: true,
            rows_from_line: 0.5,
            x: 3.0,
        });
        let written = serde_json::to_value(&tab).unwrap();
        assert_eq!(written["scroll"]["isHEADsLine"], true);
        assert_eq!(
            serde_json::from_value::<FileTab>(written.clone()).unwrap(),
            tab
        );

        let mut broken = written;
        broken["scroll"] = serde_json::json!({ "line": "twelve" });
        assert_eq!(
            serde_json::from_value::<FileTab>(broken).unwrap().scroll,
            None
        );
    }

    #[test]
    fn a_file_tab_naming_no_file_is_no_tab() {
        let json = format!(r#"{{ "id": "{}", "worktreeID": "/w" }}"#, TabId::new());
        assert!(serde_json::from_str::<FileTab>(&json).is_err());
    }

    #[test]
    fn only_a_relative_path_without_dot_parts_is_inside_a_worktree() {
        for inside in ["a", "src/a.rs", ".github/ci.yml", "a..b", "...", "\u{301}"] {
            assert!(is_contained(inside), "{inside}");
        }
        for outside in [
            "",
            "/etc/passwd",
            "../a",
            "a/../b",
            "a//b",
            "a/",
            "./a",
            "a/.",
            "../\u{301}x",
        ] {
            assert!(!is_contained(outside), "{outside}");
        }
    }
}
