use std::fs;
use std::sync::Arc;

use multishell_core::model::settings::FileTabRendering;
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::WorktreeId;
use multishell_platform::web_page::web_pages_for_test;
use multishell_ui::appearance::set_default_appearance_for_test;
use multishell_webview::{PageImage, TypedImage};
use url::Url;

use super::super::super::super::diff::diff_rows::tests::patched_rows;
use super::super::super::Shown;
use super::*;
use crate::test_support::scratch_project::scratch;
use crate::workspace_state::change;

const SVG: &[u8] = b"<svg/>";

#[test]
fn a_pages_images_are_read_from_its_worktree_and_from_public_addresses_alone() {
    let mut scratch = scratch();
    fs::create_dir(scratch.repository.join("docs")).unwrap();
    fs::write(scratch.repository.join("docs/logo.png"), SVG).unwrap();
    fs::write(scratch.root.join("outside.svg"), SVG).unwrap();
    std::os::unix::fs::symlink(
        scratch.root.join("outside.svg"),
        scratch.repository.join("docs/link.svg"),
    )
    .unwrap();
    scratch.cx.update(|cx| {
        set_default_appearance_for_test(cx);
        change(cx, |store| {
            store.set_file_tab_rendering(FileTabRendering::Rendered);
        });
    });
    let repository = WorktreeId::new(&scratch.repository);
    let mut cx = scratch.cx.clone();
    let (_tab, _) = cx.add_window_view(|_, cx| {
        let path = "docs/README.md".to_owned();
        let mut tab = FileTab::new(TabId::new(), repository, path, None, cx);
        tab.shown = Shown::Text(Arc::new(patched_rows(&[" # Title"])));
        tab.set_width(900.0);
        tab
    });
    let [page] = cx
        .update(|cx| web_pages_for_test(cx))
        .try_into()
        .ok()
        .unwrap();

    let worktree = |path: &str| PageImage::Worktree(path.to_owned());
    let stopped = page.ask_for(worktree("docs/logo.png")).0;
    for (image, drawn) in [
        (
            worktree("docs/logo.png"),
            Some(TypedImage::of_worktree_file(SVG.to_vec())),
        ),
        (worktree("docs/none.png"), None),
        (worktree("docs/link.svg"), None),
        (
            PageImage::Remote(Url::parse("https://127.0.0.1/a.png").unwrap()),
            None,
        ),
    ] {
        let (answer, _waits) = page.ask_for(image.clone());
        scratch.until(|_| answer.borrow().is_some());
        assert_eq!(answer.take(), Some(drawn), "{image:?}");
    }
    assert_eq!(*stopped.borrow(), None);
}
