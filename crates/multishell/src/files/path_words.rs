//! A path within a worktree as its views word it: its name and its folder.

/// The folder a path sits in, leading to its name in the bar; `None` at the top.
pub(super) fn folder_crumb(path: &str) -> Option<String> {
    let (folder, _) = path.rsplit_once('/')?;
    Some(format!("{} ›", folder.replace('/', " › ")))
}

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// `path` counted from `folder`, the worktree's top where that is empty; `None` outside it.
pub(crate) fn path_inside<'a>(folder: &str, path: &'a str) -> Option<&'a str> {
    if folder.is_empty() {
        return Some(path);
    }
    path.strip_prefix(folder)?.strip_prefix('/')
}

/// A name that is not UTF-8 reads with U+FFFD and names no file.
pub(crate) fn can_name_a_file(path: &str) -> bool {
    !path.contains(char::REPLACEMENT_CHARACTER)
}

/// Split at the last slash, the folder keeping it.
pub(crate) fn split_path(path: &str) -> (Option<String>, String) {
    match path.rfind('/') {
        Some(slash) => {
            let (folder, name) = path.split_at(slash + 1);
            (Some(folder.to_owned()), name.to_owned())
        }
        None => (None, path.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_splits_into_its_name_and_folder_at_the_last_slash() {
        assert_eq!(
            split_path("src/views/a.txt"),
            (Some("src/views/".to_owned()), "a.txt".to_owned())
        );
        assert_eq!(
            split_path("src/\u{301}x.txt"),
            (Some("src/".to_owned()), "\u{301}x.txt".to_owned())
        );
        assert_eq!(split_path("a.txt"), (None, "a.txt".to_owned()));
    }

    #[test]
    fn a_path_is_inside_a_folder_above_it_and_not_one_sharing_its_prefix() {
        assert_eq!(path_inside("src", "src/views/a.txt"), Some("views/a.txt"));
        assert_eq!(path_inside("", "src/a.txt"), Some("src/a.txt"));
        assert_eq!(path_inside("src", "src2/a.txt"), None);
        assert_eq!(path_inside("src", "src"), None);
    }

    #[test]
    fn the_crumb_is_the_folder_leading_to_the_name_and_a_top_level_file_has_none() {
        assert_eq!(
            folder_crumb("src/tabs/strip.rs").as_deref(),
            Some("src › tabs ›")
        );
        assert_eq!(folder_crumb("README.md"), None);
        assert_eq!(file_name("src/tabs/strip.rs"), "strip.rs");
    }
}
