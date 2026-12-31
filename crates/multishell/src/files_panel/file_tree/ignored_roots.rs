//! The folders git ignores whole, each listed as one entry, and what is open in them.

use std::collections::HashSet;

use multishell_git::FileListing;

use super::folder_and_those_above;

#[derive(Default)]
pub(crate) struct IgnoredRoots(HashSet<String>);

impl IgnoredRoots {
    pub(crate) fn of(listing: &FileListing) -> IgnoredRoots {
        let ignored = listing.ignored.iter();
        let roots = ignored.filter_map(|it| it.strip_suffix('/'));
        IgnoredRoots(roots.map(str::to_owned).collect())
    }

    /// The folder itself, or the one above it that git lists.
    fn root_of<'a>(&self, folder: &'a str) -> Option<&'a str> {
        folder_and_those_above(folder).find(|it| self.0.contains(*it))
    }

    /// Those of `expanded` git ignores, sorted, each read from disk.
    pub(crate) fn opened_folders(&self, expanded: &HashSet<String>) -> Vec<String> {
        let mut opened: Vec<String> = expanded
            .iter()
            .filter(|folder| self.root_of(folder).is_some())
            .cloned()
            .collect();
        opened.sort();
        opened
    }

    /// Whether `folder` is open, and each above it up to its root. What a folder read from disk
    /// holds is left out while it is shut; a plain folder shuts nothing out.
    pub(crate) fn is_open_from_its_root(&self, folder: &str, expanded: &HashSet<String>) -> bool {
        self.root_of(folder).is_some_and(|root| {
            folder_and_those_above(folder)
                .take_while(|it| it.len() >= root.len())
                .all(|it| expanded.contains(it))
        })
    }

    /// Whether the folder `path` is in was read from disk and is not open from its root.
    pub(super) fn is_in_shut_folder(&self, path: &str, expanded: &HashSet<String>) -> bool {
        path.rsplit_once('/').is_some_and(|(folder, _)| {
            self.root_of(folder).is_some() && !self.is_open_from_its_root(folder, expanded)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(ignored: &[&str]) -> IgnoredRoots {
        IgnoredRoots::of(&FileListing {
            ignored: ignored.iter().map(|it| (*it).to_owned()).collect(),
            ..FileListing::default()
        })
    }

    #[test]
    fn the_open_folders_read_again_are_those_in_a_folder_git_ignores_whole() {
        let expanded = ["src", "target", "target/debug", "targets"];
        assert_eq!(
            roots(&["target/", "src/build.log"])
                .opened_folders(&expanded.map(str::to_owned).into()),
            ["target", "target/debug"]
        );
    }

    #[test]
    fn a_folder_is_open_from_its_root_whatever_is_shut_above_that_and_nothing_between() {
        let roots = roots(&["web/dist/", "web/notes.txt"]);
        let is_open = |folder: &str, expanded: &[&str]| {
            let expanded = expanded.iter().map(|it| (*it).to_owned()).collect();
            roots.is_open_from_its_root(folder, &expanded)
        };

        assert!(is_open("web/dist", &["web/dist"]));
        assert!(is_open("web/dist/lib", &["web/dist", "web/dist/lib"]));
        assert!(!is_open("web/dist/lib", &["web", "web/dist/lib"]));
        assert!(!is_open("web/dist", &["web"]));
        assert!(!is_open("web", &["web"]));
    }
}
