//! The private folder pages for a browser are in, and each tab's file there. Why it is where it
//! is: docs/design/files/rendered-tabs.md.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use gpui::{App, Global};
use multishell_core::model::tabs::TabId;

#[cfg(target_os = "linux")]
use crate::account_folders::state_paths;
use crate::app::log_error;

const OWNER_ONLY_FOLDER: u32 = 0o700;
const OWNER_ONLY_FILE: u32 = 0o600;

/// Unset in a test that names no scratch one, which then writes no page.
struct BrowserPagesDirectory(PathBuf);

impl Global for BrowserPagesDirectory {}

/// Clears what a crashed run left, so call it only once no other copy of this build runs.
#[cfg(target_os = "linux")]
pub(crate) fn keep_browser_pages(cx: &mut App) {
    if let Some(directory) = state_paths().and_then(|paths| paths.browser_pages_directory()) {
        keep_pages_in(directory, cx);
    }
}

/// Emptied now and as the app quits.
pub(super) fn keep_pages_in(directory: PathBuf, cx: &mut App) {
    clear(&directory);
    cx.set_global(BrowserPagesDirectory(directory.clone()));
    cx.on_app_quit(move |_| {
        clear(&directory);
        async {}
    })
    .detach();
}

fn clear(directory: &Path) {
    if let Err(error) = fs::remove_dir_all(directory)
        && error.kind() != io::ErrorKind::NotFound
    {
        log_error("clearing the pages written for a browser", &error);
    }
}

/// A tab's page on disk once written, removed as the last holder lets go: a write still running
/// as its tab closes leaves nothing.
pub(super) struct PageFile(PathBuf);

impl PageFile {
    pub(super) fn of_tab(tab: TabId, cx: &App) -> Option<PageFile> {
        let directory = &cx.try_global::<BrowserPagesDirectory>()?.0;
        Some(PageFile(directory.join(format!("{tab}.html"))))
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }

    /// Blocking.
    pub(super) fn write(&self, html: &str) -> io::Result<()> {
        if let Some(directory) = self.0.parent() {
            make_private(directory)?;
        }
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(OWNER_ONLY_FILE)
            .open(&self.0)?
            .write_all(html.as_bytes())
    }
}

impl Drop for PageFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0)
            && error.kind() != io::ErrorKind::NotFound
        {
            log_error("removing a page written for a browser", &error);
        }
    }
}

fn make_private(directory: &Path) -> io::Result<()> {
    if let Some(parent) = directory.parent() {
        fs::create_dir_all(parent)?;
    }
    match DirBuilder::new().mode(OWNER_ONLY_FOLDER).create(directory) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(directory)?.is_dir() {
                return Err(error);
            }
            fs::set_permissions(directory, Permissions::from_mode(OWNER_ONLY_FOLDER))
        }
        made => made,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use multishell_test_support::scratch::{scratch_dir, set_mode};

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn only_its_owner_reads_a_page_or_its_folder_and_it_goes_with_its_last_holder() {
        let scratch = scratch_dir("page-file");
        let directory = scratch.path().join("Downloads/.pages");
        let file = PageFile(directory.join("a.html"));
        fs::create_dir_all(&directory).unwrap();
        set_mode(&directory, 0o755);

        file.write("a longer page").unwrap();
        file.write("page").unwrap();

        assert_eq!(fs::read_to_string(file.path()).unwrap(), "page");
        assert_eq!((mode(&directory), mode(file.path())), (0o700, 0o600));
        drop(file);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
    }

    #[test]
    fn a_folder_that_is_a_link_is_neither_written_through_nor_cleared_through() {
        let scratch = scratch_dir("page-file");
        let elsewhere = scratch.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("kept"), "").unwrap();
        let directory = scratch.path().join(".pages");
        symlink(&elsewhere, &directory).unwrap();

        assert!(PageFile(directory.join("a.html")).write("page").is_err());
        clear(&directory);

        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 1);
    }

    #[gpui::test]
    fn pages_a_crash_left_are_cleared_at_launch_and_the_folder_goes_at_quit(
        cx: &mut gpui::TestAppContext,
    ) {
        let scratch = scratch_dir("page-file");
        let directory = scratch.path().join(".pages");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("left.html"), "").unwrap();

        cx.update(|cx| keep_pages_in(directory.clone(), cx));
        assert!(!directory.exists());

        let file = cx.update(|cx| PageFile::of_tab(TabId::new(), cx)).unwrap();
        file.write("page").unwrap();
        cx.quit();
        assert!(!directory.exists());
    }
}
