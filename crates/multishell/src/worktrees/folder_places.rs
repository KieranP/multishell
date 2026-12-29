//! Which folders are one place under two names. Links are followed off the main thread, as a look
//! at a network mount gone dead never returns.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{App, AppContext, AsyncApp};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::on_disk::comparable_path;

pub(super) struct FolderPlaces {
    /// Another host's folders are not on this disk, so they compare as spelled.
    are_on_this_machine: bool,
    read: HashMap<WorktreeId, PathBuf>,
}

/// Folders to be read before they can be compared.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Unread(Vec<WorktreeId>);

impl FolderPlaces {
    pub(super) fn on(host: Option<&str>) -> FolderPlaces {
        FolderPlaces {
            are_on_this_machine: host.is_none(),
            read: HashMap::new(),
        }
    }

    /// What `decide` makes of the folders, in one step on the main thread. It is asked again
    /// once those it had not read are, which others may have taken meanwhile.
    pub(super) async fn decided<T>(
        mut self,
        cx: &mut AsyncApp,
        mut decide: impl FnMut(&FolderPlaces, &mut App) -> Result<T, Unread>,
    ) -> T {
        loop {
            let Unread(folders) = match cx.update(|cx| decide(&self, cx)) {
                Ok(decided) => return decided,
                Err(unread) => unread,
            };
            let reading = cx.background_spawn(async move {
                let place_of = |folder: WorktreeId| {
                    let place = comparable_path(&folder);
                    (folder, place)
                };
                folders.into_iter().map(place_of).collect::<Vec<_>>()
            });
            self.read.extend(reading.await);
        }
    }

    /// The first of `folders` that is `folder`, by whichever name.
    pub(super) fn find<'a>(
        &self,
        folder: &WorktreeId,
        folders: &[&'a WorktreeId],
    ) -> Result<Option<&'a WorktreeId>, Unread> {
        if !self.are_on_this_machine || folders.is_empty() {
            return Ok(folders.iter().copied().find(|it| *it == folder));
        }
        let compared = folders.iter().copied().chain([folder]);
        let unread: Vec<WorktreeId> = compared
            .filter(|it| !self.read.contains_key(*it))
            .cloned()
            .collect();
        if !unread.is_empty() {
            return Err(Unread(unread));
        }
        let place = self.read.get(folder);
        Ok(folders
            .iter()
            .copied()
            .find(|it| self.read.get(*it) == place))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use gpui::TestAppContext;
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_folder_gone_is_found_through_a_link_to_its_parent_on_this_machine_alone() {
        let directory = scratch_dir("linked-parent");
        let real = directory.path().join("worktrees");
        std::fs::create_dir(&real).unwrap();
        let link = directory.path().join("link");
        symlink(&real, &link).unwrap();
        let listed = WorktreeId::new(real.join("feat"));
        let main = WorktreeId::new(directory.path());

        for (host, asked, found) in [
            (None, link.join("feat"), true),
            (None, link.join("other"), false),
            (Some("box"), link.join("feat"), false),
            (Some("box"), real.join("feat"), true),
        ] {
            let asked = WorktreeId::new(&asked);
            let expected = found.then(|| listed.clone());
            let compared = [main.clone(), listed.clone()];
            let cx = TestAppContext::single();
            let finding = cx.spawn(async move |mut cx| {
                let decide = |places: &FolderPlaces, _: &mut App| {
                    let compared: Vec<&WorktreeId> = compared.iter().collect();
                    Ok(places.find(&asked, &compared)?.cloned())
                };
                FolderPlaces::on(host).decided(&mut cx, decide).await
            });
            assert_eq!(cx.foreground_executor().block_test(finding), expected);
        }
    }
}
