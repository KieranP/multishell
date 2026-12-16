use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use gpui::{App, Entity, Global, Modifiers, VisualTestContext, px, size};
use multishell_core::model::settings::FileTabRendering;
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::Worktree;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{DiffLine, LineKind};
use multishell_rendered_page::TypedImage;

use super::super::diff_rows::FileRows;
use super::page_file::keep_pages_in;
use super::*;
use crate::appearance::ui_font_family;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::platform::{browser_opens_for_test, refuse_browser_for_test};
use crate::scratch_project::{Scratch, scratch};
use crate::theme::default_theme;
use crate::workspace::alerts_before_window_for_test;
use crate::workspace_state::{change, set_store_for_test};

const TEXT: &str = "![Logo](logo.svg) [guide](guide.md)";

/// Has a Mac's test draw what Linux does.
struct PagesOpenInBrowser;

impl Global for PagesOpenInBrowser {}

#[cfg(target_os = "macos")]
pub(in crate::files) fn are_pages_opened_in_browser_for_test(cx: &App) -> bool {
    cx.has_global::<PagesOpenInBrowser>()
}

pub(in crate::files) fn open_pages_in_browser_for_test(cx: &mut App) {
    cx.set_global(PagesOpenInBrowser);
}

fn project() -> (Scratch, PathBuf) {
    let scratch = scratch();
    fs::create_dir(scratch.repository.join("docs")).unwrap();
    fs::write(scratch.repository.join("docs/logo.svg"), "<svg/>").unwrap();
    let pages = scratch.root.join("pages");
    scratch.cx.update(|cx| {
        cx.set_global(Appearance {
            theme: default_theme(),
            metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
            ui_font_family: ui_font_family(cx),
        });
        open_pages_in_browser_for_test(cx);
        keep_pages_in(pages.clone(), cx);
    });
    (scratch, pages)
}

fn rendered_tab(scratch: &mut Scratch) -> (Entity<FileTab>, &mut VisualTestContext) {
    let repository = scratch.repository.clone();
    let (tab, cx) = scratch.cx.add_window_view(|_, cx| {
        let lines = [DiffLine::new(LineKind::Context, Some(1), Some(1), TEXT)];
        let path = "docs/README.md".to_owned();
        let mut tab = FileTab::new(TabId::new(), repository, path, None, cx);
        tab.shown = Shown::Text(Arc::new(FileRows::build(&lines, false, false)));
        tab.set_width(900.0);
        tab
    });
    cx.simulate_resize(size(px(900.0), px(400.0)));
    cx.update(|_, cx| {
        change(cx, |store| {
            store.set_file_tab_rendering(FileTabRendering::Rendered);
        });
    });
    cx.run_until_parked();
    (tab, cx)
}

fn press(cx: &mut VisualTestContext) {
    let button = cx.debug_bounds(OPEN_IN_BROWSER_SELECTOR).unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
}

fn until(cx: &mut VisualTestContext, mut holds: impl FnMut(&mut App) -> bool) {
    let held = multishell_test_support::wait::poll_until(Duration::from_secs(60), || {
        cx.run_until_parked();
        cx.update(|_, cx| holds(cx))
    });
    assert!(held);
}

fn opened_page(cx: &mut VisualTestContext) -> PathBuf {
    until(cx, |cx| !browser_opens_for_test(cx).is_empty());
    cx.run_until_parked();
    cx.update(|_, cx| browser_opens_for_test(cx)).remove(0)
}

#[test]
fn only_a_press_opens_a_page_and_it_carries_its_images_and_links_to_its_worktree() {
    let (mut scratch, pages) = project();
    let guide = scratch.repository.join("docs/guide.md");
    let (tab, cx) = rendered_tab(&mut scratch);
    tab.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| browser_opens_for_test(cx)).is_empty());
    assert!(!pages.exists());

    press(cx);
    let page = opened_page(cx);

    assert_eq!(page.parent(), Some(pages.as_path()));
    let html = fs::read_to_string(&page).unwrap();
    let logo = inline_image(b"<svg/>".to_vec());
    assert!(html.contains(logo.address()));
    let link = url::Url::from_file_path(guide).unwrap();
    assert!(html.contains(&format!("<a href=\"{link}\">guide</a>")));
    assert!(cx.debug_bounds(OPEN_IN_BROWSER_SELECTOR).is_some());
}

#[test]
fn a_page_stays_after_it_is_opened_and_goes_with_its_tab() {
    let (mut scratch, _) = project();
    let (tab, cx) = rendered_tab(&mut scratch);
    press(cx);
    let page = opened_page(cx);
    assert!(page.exists());

    cx.update(|window, _| window.remove_window());
    drop(tab);

    scratch.until(|cx| {
        cx.update(|_| ());
        !page.exists()
    });
}

#[test]
fn a_page_of_another_hosts_file_links_to_none_of_this_machines() {
    let (mut scratch, _) = project();
    let repository = scratch.repository.clone();
    let state = StateFile::new(scratch.root.join("remote.json"));
    let (mut store, _) = WorkspaceStore::restored_from(state);
    store.add_project(&repository, Some("build-box"));
    let worktree = Worktree::new(&repository, repository.clone(), "main".to_owned());
    store.replace_worktrees(vec![worktree], &repository, &BTreeSet::new());
    scratch.cx.update(|cx| set_store_for_test(store, cx));
    let (_tab, cx) = rendered_tab(&mut scratch);

    press(cx);
    let html = fs::read_to_string(opened_page(cx)).unwrap();

    assert!(html.contains("guide</a>") && !html.contains("file:"));
    assert!(html.contains("alt=\"Logo\"") && !html.contains("<img src"));
}

#[test]
fn a_browser_that_does_not_open_is_told_of_and_the_button_comes_back() {
    let (mut scratch, _) = project();
    scratch
        .cx
        .update(|cx| refuse_browser_for_test("no such application", cx));
    let (_tab, cx) = rendered_tab(&mut scratch);

    press(cx);
    until(cx, |cx| !alerts_before_window_for_test(cx).is_empty());

    let alerts = cx.update(|_, cx| alerts_before_window_for_test(cx));
    assert_eq!(alerts, [page_not_opened("no such application")]);
    assert!(cx.debug_bounds(OPEN_IN_BROWSER_SELECTOR).is_some());
}

fn inline_image(bytes: Vec<u8>) -> InlineImage {
    InlineImage::of(&TypedImage::of_worktree_file(bytes))
}

fn worktree_image(path: &str) -> PageImage {
    PageImage::Worktree(path.to_owned())
}

#[tokio::test]
async fn an_image_that_never_comes_is_given_up_on_and_the_rest_are_kept() {
    let stalled = PageImage::Remote("multishell-remote://h/a.png".to_owned());
    let mut images = vec![stalled; IMAGES_READ_AT_ONCE];
    images.push(worktree_image("a.png"));
    let read = |image| async move {
        if matches!(image, PageImage::Remote(_)) {
            std::future::pending::<()>().await;
        }
        Some(inline_image(b"a".to_vec()))
    };

    let came = gathered(images, read, Duration::from_millis(200)).await;

    assert_eq!(
        came.into_keys().collect::<Vec<_>>(),
        [worktree_image("a.png")]
    );
}

#[tokio::test]
async fn no_more_images_are_held_than_a_page_has_room_for() {
    let images = (0..5).map(|index| worktree_image(&index.to_string()));
    let read = |_| async { Some(inline_image(vec![0; INLINE_IMAGES_LIMIT / 4])) };

    let came = gathered(images.collect(), read, Duration::from_secs(60)).await;

    assert_eq!(came.len(), 2);
}
