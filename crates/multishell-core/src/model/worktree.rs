//! A checkout belonging to a project, rediscovered from `git worktree list`
//! on every refresh. Identity is the folder.

use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::project::ProjectId;
use crate::shared::decoding::present_or_default;
use crate::shared::path_id::{file_name, folder_id};
use crate::shared::{file_url, seconds_since_2001};

folder_id!(
    /// A worktree's folder: what every collection keys it by. Saved as plain
    /// path text, unlike the `file://` URL of the record's own `path`.
    WorktreeId
);

/// One project's row for a worktree, since two projects can list one folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorktreeRowId {
    pub project: ProjectId,
    pub worktree: WorktreeId,
}

/// git's own shortest abbreviation; anything shorter names too many commits.
const SHORTEST_COMMIT_PREFIX: usize = 7;

/// What a detached worktree is called by.
pub fn short_commit(head: &str) -> String {
    head.chars().take(SHORTEST_COMMIT_PREFIX).collect()
}

/// Either of the two perhaps shortened, as a service may print one.
pub fn are_one_commit(a: &str, b: &str) -> bool {
    let is_prefix = a.starts_with(b) || b.starts_with(a);
    let is_long_enough = a.len().min(b.len()) >= SHORTEST_COMMIT_PREFIX;
    (a == b && !a.is_empty()) || (is_prefix && is_long_enough)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    #[serde(rename = "path", with = "file_url::directory")]
    id: WorktreeId,
    #[serde(rename = "projectID")]
    pub project_id: ProjectId,
    #[serde(default, deserialize_with = "present_or_default")]
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, deserialize_with = "present_or_default")]
    pub is_primary: bool,
    #[serde(default, deserialize_with = "present_or_default")]
    pub is_locked: bool,
    /// git's own mark on a worktree `git worktree add` is still checking out.
    #[serde(default, deserialize_with = "present_or_default")]
    pub is_initializing: bool,
    /// The repository itself in a bare layout: no checkout to show a status for.
    #[serde(default, deserialize_with = "present_or_default")]
    pub is_bare: bool,
    /// When the directory was made, git recording no creation time; `None`
    /// sorts last. Tolerated: a newer build's shape costs the date, not the row.
    #[serde(
        default,
        deserialize_with = "tolerant_date",
        skip_serializing_if = "Option::is_none",
        serialize_with = "seconds_since_2001::optional::serialize"
    )]
    pub created_at: Option<SystemTime>,
}

fn tolerant_date<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<SystemTime>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(seconds_since_2001::optional::deserialize(value)
        .ok()
        .flatten())
}

impl Worktree {
    pub fn new(folder: &Path, project_id: ProjectId, head: String) -> Worktree {
        Worktree {
            id: WorktreeId::new(folder),
            project_id,
            head,
            branch: None,
            is_primary: false,
            is_locked: false,
            is_initializing: false,
            is_bare: false,
            created_at: None,
        }
    }

    pub fn id(&self) -> &WorktreeId {
        &self.id
    }

    pub fn row_id(&self) -> WorktreeRowId {
        WorktreeRowId {
            project: self.project_id.clone(),
            worktree: self.id.clone(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.id
    }

    /// The branch, the short SHA when detached, or the folder for a bare
    /// repository, which has neither.
    pub fn name(&self) -> String {
        if self.is_bare {
            return file_name(&self.id);
        }
        match &self.branch {
            Some(branch) => branch.clone(),
            None => short_commit(&self.head),
        }
    }

    pub fn is_detached(&self) -> bool {
        self.branch.is_none() && !self.is_bare
    }

    /// The main worktree is the repository itself, and a bare one has no checkout.
    pub fn is_removable(&self) -> bool {
        !self.is_primary && !self.is_bare
    }

    /// The main worktree is the project's own row, so it is never hidden.
    pub fn is_hideable(&self) -> bool {
        !self.is_primary
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn read(json: &str) -> Worktree {
        serde_json::from_str(json).unwrap()
    }

    fn reference_plus(seconds: f64) -> SystemTime {
        seconds_since_2001::moment(seconds).unwrap()
    }

    #[test]
    fn a_worktree_url_written_without_its_trailing_slash_has_the_same_identity() {
        let worktree = read(
            r#"{ "path": "file:///repos/demo", "projectID": "/repos/demo", "head": "abc", "isPrimary": true, "isLocked": false }"#,
        );
        assert_eq!(worktree.folder(), Path::new("/repos/demo"));
        assert_eq!(worktree.branch, None);
        assert!(worktree.is_detached());
        assert_eq!(worktree.name(), "abc");
    }

    #[test]
    fn a_worktree_with_null_head_and_flags_reads_as_one_without_them() {
        let worktree = read(
            r#"{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": null, "isPrimary": null, "isLocked": null, "isInitializing": null, "isBare": null }"#,
        );
        assert_eq!(worktree.head, "");
        assert!(!worktree.is_primary && !worktree.is_locked);
        assert!(!worktree.is_initializing && !worktree.is_bare);
    }

    #[test]
    fn a_worktree_without_a_creation_date_has_none() {
        let undated =
            read(r#"{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "abc" }"#);
        assert_eq!(undated.created_at, None);
        let dated = read(
            r#"{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "abc", "createdAt": 1000 }"#,
        );
        assert_eq!(dated.created_at, Some(reference_plus(1000.0)));
    }

    #[test]
    fn a_worktree_with_an_unreadable_date_keeps_everything_else() {
        let odd = read(
            r#"{ "path": "file:///repos/demo/", "projectID": "/repos/demo", "head": "abc", "createdAt": "2026-09-08T00:00:00Z" }"#,
        );
        assert_eq!(odd.created_at, None);
        assert_eq!(odd.folder(), Path::new("/repos/demo"));
    }

    #[test]
    fn a_worktree_is_written_without_its_id() {
        let mut worktree = Worktree::new(
            Path::new("/repos/demo-feat"),
            ProjectId::new("/repos/demo"),
            "abc".to_owned(),
        );
        worktree.branch = Some("feat".to_owned());
        worktree.created_at = Some(reference_plus(1000.0) + Duration::from_millis(500));

        let written = serde_json::to_value(&worktree).unwrap();
        let mut keys: Vec<&String> = written.as_object().unwrap().keys().collect();
        keys.sort_unstable();

        assert_eq!(
            keys,
            [
                "branch",
                "createdAt",
                "head",
                "isBare",
                "isInitializing",
                "isLocked",
                "isPrimary",
                "path",
                "projectID"
            ]
        );
        assert_eq!(written["path"], "file:///repos/demo-feat/");
        assert_eq!(written["createdAt"], 1000.5);
        assert_eq!(
            serde_json::from_value::<Worktree>(written).unwrap(),
            worktree
        );
    }

    #[test]
    fn a_worktree_without_the_bare_flag_is_not_bare_and_a_bare_one_is_named_by_its_folder() {
        assert!(!read(r#"{ "path": "file:///repos/demo/", "projectID": "/repos/demo" }"#).is_bare);
        let bare = read(
            r#"{ "path": "file:///repos/demo.git/", "projectID": "/repos/demo.git", "isBare": true }"#,
        );
        assert!(bare.is_bare && !bare.is_detached());
        assert_eq!(bare.name(), "demo.git");
    }

    #[test]
    fn every_spelling_of_a_directory_gives_the_same_identity() {
        for spelling in [
            "/repos/demo",
            "/repos/demo/",
            "/repos/x/../demo",
            "/repos/./demo//",
        ] {
            let worktree = Worktree::new(Path::new(spelling), ProjectId::new("/p"), "h".to_owned());
            assert_eq!(worktree.folder(), Path::new("/repos/demo"), "{spelling}");
        }
    }
}
