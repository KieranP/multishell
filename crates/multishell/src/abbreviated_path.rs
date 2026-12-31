//! A folder or file as the window names it, the home folder shortened.

use std::path::Path;

use multishell_core::model::project::Project;

/// `path` with `home` shown as `~`.
pub(crate) fn abbreviated_path(path: &Path, home: Option<&Path>) -> String {
    let text = path.display().to_string();
    let Some(home) = home.filter(|home| home.parent().is_some()) else {
        return text;
    };
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => text,
    }
}

/// `home`, this machine's, for a project on it. One on another host has its paths shown whole.
pub(crate) fn local_home_for<'a>(project: &Project, home: Option<&'a Path>) -> Option<&'a Path> {
    home.filter(|_| project.host.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_on_another_host_has_no_home_to_shorten_with() {
        let home = Some(Path::new("/Users/ada"));
        let mut project = Project::new(Path::new("/Users/ada/code"));
        assert_eq!(local_home_for(&project, home), home);

        project.host = Some("box".to_owned());

        assert_eq!(local_home_for(&project, home), None);
    }

    #[test]
    fn a_folder_under_home_starts_with_a_tilde_and_others_stay_whole() {
        let home = Some(Path::new("/Users/ada"));
        assert_eq!(
            abbreviated_path(Path::new("/Users/ada/code/widgets"), home),
            "~/code/widgets"
        );
        assert_eq!(abbreviated_path(Path::new("/Users/ada"), home), "~");
        assert_eq!(
            abbreviated_path(Path::new("/Users/adam/code"), home),
            "/Users/adam/code"
        );
        assert_eq!(abbreviated_path(Path::new("/srv/code"), None), "/srv/code");
        assert_eq!(
            abbreviated_path(Path::new("/srv"), Some(Path::new("/"))),
            "/srv"
        );
    }
}
