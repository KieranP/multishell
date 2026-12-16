//! The images a Markdown file's rendered page draws out of its worktree.

use std::path::Path;

use super::file_rules::{extension, opens_as_image};
use super::on_disk::{FileOnDisk, link_target};
use super::{IMAGE_SIZE_LIMIT, ImageBytes};

/// `None` where `path` leads out of the worktree, to no image by its name, or to one past an
/// image tab's cap. Blocking.
pub(crate) fn page_image(path: &str, worktree: &Path) -> Option<ImageBytes> {
    // A `.png` link may lead to an SVG, so what it leads to is judged.
    let target = link_target(path, worktree)?;
    if !opens_as_image(&target) && extension(&target).as_deref() != Some("svg") {
        return None;
    }
    match FileOnDisk::read(&target, worktree, IMAGE_SIZE_LIMIT) {
        FileOnDisk::Bytes(bytes) => Some(ImageBytes(bytes)),
        FileOnDisk::Gone | FileOnDisk::TooLarge(_) | FileOnDisk::Unreadable => None,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use super::*;

    fn worktree() -> (tempfile::TempDir, PathBuf) {
        let scratch = tempfile::tempdir().unwrap();
        let top = scratch.path().canonicalize().unwrap().join("tree");
        std::fs::create_dir_all(top.join("docs")).unwrap();
        for (path, text) in [
            ("docs/logo.SVG", "<svg/>"),
            ("docs/board.png", "png"),
            ("docs/key.pem", "secret"),
            ("../outside.png", "outside"),
        ] {
            std::fs::write(top.join(path), text).unwrap();
        }
        (scratch, top)
    }

    fn image(bytes: &str) -> Option<ImageBytes> {
        Some(ImageBytes(bytes.into()))
    }

    #[test]
    fn a_page_is_given_the_images_and_svgs_of_its_worktree_and_no_other_file() {
        let (_scratch, top) = worktree();

        assert_eq!(page_image("docs/logo.SVG", &top), image("<svg/>"));
        assert_eq!(page_image("docs/board.png", &top), image("png"));
        for refused in [
            "docs/key.pem",
            "docs",
            "docs/none.png",
            "../outside.png",
            "",
        ] {
            assert_eq!(page_image(refused, &top), None, "{refused}");
        }
    }

    #[test]
    fn a_link_is_followed_and_judged_by_what_it_leads_to() {
        let (_scratch, top) = worktree();
        symlink("docs/logo.SVG", top.join("logo.png")).unwrap();
        symlink("docs/key.pem", top.join("key.png")).unwrap();
        symlink("../outside.png", top.join("outside.png")).unwrap();

        assert_eq!(page_image("logo.png", &top), image("<svg/>"));
        assert_eq!(page_image("key.png", &top), None);
        assert_eq!(page_image("outside.png", &top), None);
    }

    #[test]
    fn an_image_past_the_cap_is_not_drawn() {
        let (_scratch, top) = worktree();
        let file = std::fs::File::create(top.join("large.png")).unwrap();
        file.set_len(IMAGE_SIZE_LIMIT + 1).unwrap();

        assert_eq!(page_image("large.png", &top), None);
    }
}
