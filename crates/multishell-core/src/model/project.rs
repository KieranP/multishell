//! A git repository the user added to the sidebar. Identity is the folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use super::settings::{ProjectSettings, present_or_default};
use super::worktree::file_name;
use crate::shared::file_url;

/// A project's folder, normalised; saved as plain path text where another
/// record names the project.
pub type ProjectId = PathBuf;

/// The ssh destination a project lives on, as `ssh` takes it.
pub type HostName = String;

/// Only what the user chose is saved. This run's read of the repository's
/// `.multishell.json` never is: a restored copy would trust a file nobody read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    #[serde(rename = "path", with = "file_url::directory")]
    folder: PathBuf,
    #[serde(default = "expanded", deserialize_with = "present_or_expanded")]
    pub is_expanded: bool,
    #[serde(default, deserialize_with = "present_or_default")]
    pub settings: ProjectSettings,
    /// `None` is this machine, which every Swift-written project is; the key
    /// is left out for it, so such a file saves back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostName>,
}

fn expanded() -> bool {
    true
}

/// `null` reads as absent, as Swift's `decodeIfPresent` read it.
fn present_or_expanded<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or_else(expanded))
}

impl Project {
    pub fn new(folder: &Path) -> Project {
        Project {
            folder: file_url::normalized(folder),
            is_expanded: true,
            settings: ProjectSettings::default(),
            host: None,
        }
    }

    pub fn id(&self) -> &ProjectId {
        &self.folder
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder name less a bare repository's `.git`. One hidden beside its
    /// worktrees, `.bare` or `.git`, takes the name of the folder holding it.
    pub fn name(&self) -> String {
        let folder_name = file_name(&self.folder);
        let base = folder_name.strip_suffix(".git").unwrap_or(&folder_name);
        if base.is_empty() || base.starts_with('.') {
            return self
                .folder
                .parent()
                .map_or_else(|| "/".to_owned(), file_name);
        }
        base.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_project_saves_its_folder_as_a_url_under_path() {
        let mut project = Project::new(Path::new("/r"));
        project.is_expanded = false;
        project.settings.branch_prefix = Some("team/".to_owned());

        let written = serde_json::to_value(&project).unwrap();

        assert_eq!(written["path"], json!("file:///r/"));
        assert_eq!(written["isExpanded"], json!(false));
        assert_eq!(written["settings"]["branchPrefix"], json!("team/"));
        assert_eq!(serde_json::from_value::<Project>(written).unwrap(), project);
    }

    #[test]
    fn a_project_written_before_its_settings_existed_is_expanded_with_the_defaults() {
        for json in [
            r#"{ "path": "file:///repos/x/../demo" }"#,
            r#"{ "path": "file:///repos/demo/", "settings": null }"#,
        ] {
            let project: Project = serde_json::from_str(json).unwrap();
            assert_eq!(project.id(), Path::new("/repos/demo"));
            assert!(project.is_expanded);
            assert_eq!(project.settings, ProjectSettings::default());
        }
    }

    #[test]
    fn a_project_on_this_machine_writes_no_host_and_one_elsewhere_keeps_its_own() {
        let local = Project::new(Path::new("/r"));
        let written = serde_json::to_value(&local).unwrap();
        assert!(written.get("host").is_none(), "{written}");
        assert_eq!(
            serde_json::from_value::<Project>(written).unwrap().host,
            None
        );

        let mut remote = Project::new(Path::new("/r"));
        remote.host = Some("build-box".to_owned());
        let written = serde_json::to_value(&remote).unwrap();
        assert_eq!(written["host"], json!("build-box"));
        assert_eq!(serde_json::from_value::<Project>(written).unwrap(), remote);
    }

    #[test]
    fn a_project_whose_settings_are_not_an_object_fails_rather_than_losing_them() {
        assert!(
            serde_json::from_str::<Project>(r#"{ "path": "file:///r/", "settings": 3 }"#).is_err()
        );
        assert!(
            serde_json::from_str::<Project>(r#"{ "path": "file:///r/", "isExpanded": "yes" }"#)
                .is_err()
        );
    }

    #[test]
    fn every_spelling_of_a_directory_gives_the_same_identity() {
        for spelling in [
            "/repos/demo",
            "/repos/demo/",
            "/repos/x/../demo",
            "/repos/./demo//",
        ] {
            assert_eq!(
                Project::new(Path::new(spelling)).id(),
                Path::new("/repos/demo")
            );
        }
    }

    #[test]
    fn a_bare_repository_is_named_without_its_suffix_or_by_the_folder_that_hides_it() {
        for (folder, name) in [
            ("/w/demo", "demo"),
            ("/w/demo.git", "demo"),
            ("/w/demo/.bare", "demo"),
            ("/w/demo/.git", "demo"),
        ] {
            assert_eq!(Project::new(Path::new(folder)).name(), name);
        }
    }
}
