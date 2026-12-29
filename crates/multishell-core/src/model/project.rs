//! A git repository the user added to the sidebar. Identity is the folder.

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use super::settings::ProjectSettings;
use crate::shared::decoding::present_or_default;
use crate::shared::file_url;
use crate::shared::path_id::{file_name, folder_id};
use crate::trimming::{trimmed_of_all_whitespace, trimmed_of_all_whitespace_or_none};

folder_id!(
    /// A project's folder; saved as plain path text where another record names
    /// the project.
    ProjectId
);

/// The ssh destination a project lives on, as `ssh` takes it.
pub type HostName = String;

/// The host typed, or `None` for no name or one ssh would read as an option.
pub fn typed_host_name(typed: &str) -> Option<HostName> {
    trimmed_of_all_whitespace_or_none(typed)
        .filter(|host| !host.starts_with('-'))
        .map(str::to_owned)
}

/// The path typed, or `None` for a relative one: nothing says where it starts on another host.
pub fn typed_path_on_host(typed: &str) -> Option<String> {
    Some(trimmed_of_all_whitespace(typed))
        .filter(|path| path.starts_with('/'))
        .map(str::to_owned)
}

/// The machine a project's worktrees are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host<'a> {
    ThisMachine,
    Remote(&'a str),
}

impl<'a> Host<'a> {
    /// `None` for this machine, as `Project::host` has it.
    pub fn remote_name(self) -> Option<&'a str> {
        match self {
            Host::ThisMachine => None,
            Host::Remote(name) => Some(name),
        }
    }

    pub fn to_host_name(self) -> Option<HostName> {
        self.remote_name().map(str::to_owned)
    }
}

/// Only what the user chose is saved. This run's read of the repository's
/// `.multishell.json` never is: a restored copy would trust a file nobody read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    #[serde(rename = "path", with = "file_url::directory")]
    id: ProjectId,
    #[serde(default = "expanded", deserialize_with = "present_or_expanded")]
    pub is_expanded: bool,
    #[serde(default, deserialize_with = "present_or_default")]
    pub settings: ProjectSettings,
    /// `None` is this machine; the key is left out for it, so a file whose
    /// projects name no host saves back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostName>,
}

fn expanded() -> bool {
    true
}

/// `null` reads as absent.
fn present_or_expanded<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or_else(expanded))
}

impl Project {
    pub fn new(folder: &Path) -> Project {
        Project {
            id: ProjectId::new(folder),
            is_expanded: true,
            settings: ProjectSettings::default(),
            host: None,
        }
    }

    pub fn id(&self) -> &ProjectId {
        &self.id
    }

    pub fn folder(&self) -> &Path {
        &self.id
    }

    /// The folder name less a bare repository's `.git`. One hidden beside its
    /// worktrees, `.bare` or `.git`, takes the name of the folder holding it.
    pub fn name(&self) -> String {
        let folder_name = file_name(&self.id);
        let base = folder_name.strip_suffix(".git").unwrap_or(&folder_name);
        if base.is_empty() || base.starts_with('.') {
            return self.id.parent().map_or_else(|| "/".to_owned(), file_name);
        }
        base.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_host_typed_is_trimmed_and_none_where_empty_or_an_option_to_ssh() {
        assert_eq!(
            typed_host_name(" me@build-box\u{200b}").unwrap(),
            "me@build-box"
        );
        for refused in ["", "\u{200b}", "-oProxyCommand=x", " -oProxyCommand=x"] {
            assert_eq!(typed_host_name(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn a_path_typed_for_a_host_is_trimmed_and_none_where_relative() {
        assert_eq!(
            typed_path_on_host("\u{200b}/srv/widgets ").unwrap(),
            "/srv/widgets"
        );
        for refused in ["", "src/widgets", "~/widgets"] {
            assert_eq!(typed_path_on_host(refused), None, "{refused:?}");
        }
    }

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
            assert_eq!(project.folder(), Path::new("/repos/demo"));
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
                Project::new(Path::new(spelling)).folder(),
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
