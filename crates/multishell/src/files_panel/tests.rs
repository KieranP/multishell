mod kept_tree;
mod layout;
mod listing_reads;
mod screen_reader;
mod search_reads;

use multishell_core::model::project::ProjectId;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui::TestAppContext;
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_git::{
    ChangeKind, FileChange, FileLines, TextSearchFileHits, TextSearchHit, TextSearchResults,
};
use multishell_platform::beeps_for_test;
use multishell_services::BranchServices;
use multishell_ui::components::scroll_bar::{MeasuredList, Scrollable, drag_thumb_for_test};
use multishell_ui::metrics::Metrics;
use uuid::Uuid;

use super::search_rows::HitId;
use super::worktree_panel::LandedListing;
use super::*;
use crate::git_state;
use crate::key_bindings::bind_text_field_for_test;
use crate::services::samples::put_on_branch_for_test;
use crate::test_support::drawn_elements::click;
use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;
use crate::workspace_state::change;

pub(super) const REPOSITORY: &str = "/repos/demo";
pub(super) const FEATURE: &str = "/repos/feature";

pub(super) struct PanelWindow {
    pub(super) cx: TestAppContext,
    pub(super) window: gpui::WindowHandle<FilesPanel>,
    opened: Rc<std::cell::RefCell<Vec<FileOpening>>>,
    pub(super) comments_shown: Rc<std::cell::RefCell<Vec<ReviewCommentId>>>,
    pub(super) folder: tempfile::TempDir,
    _opening: Subscription,
}

fn open_panel(cx: &mut TestAppContext) -> gpui::WindowHandle<FilesPanel> {
    let panes = cx.update(|cx| {
        multishell_ui::appearance::set_default_appearance_for_test(cx);
        cx.default_global::<ShownCover>();
        cx.default_global::<WorktreeStages>();
        cx.default_global::<GitState>();
        cx.new(|_| OpenPanes::default())
    });
    let window = cx.add_window(|window, cx| FilesPanel::new(panes, window, cx));
    cx.run_until_parked();
    window
}

pub(super) fn panel_window() -> PanelWindow {
    let (folder, mut store) = crate::workspace_state::empty_store_for_test();
    let repository = Path::new(REPOSITORY);
    store.add_project(repository, None);
    let worktrees = [(REPOSITORY, "main"), (FEATURE, "feat")]
        .map(|(folder, head)| {
            Worktree::new(
                Path::new(folder),
                ProjectId::new(repository),
                head.to_owned(),
            )
        })
        .to_vec();
    store.replace_worktrees(worktrees, &ProjectId::new(repository), &BTreeSet::new());
    store.select_worktree(Some(&WorktreeId::new(repository)));
    store.set_shows_files_panel(true);
    let mut cx = TestAppContext::single();
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
    });
    let window = open_panel(&mut cx);
    let opened = Rc::new(std::cell::RefCell::new(Vec::new()));
    let comments_shown = Rc::new(std::cell::RefCell::new(Vec::new()));
    let opening = {
        let (opened, panel) = (opened.clone(), window.root(&mut cx).unwrap());
        let comments_shown = comments_shown.clone();
        cx.update(|cx| {
            cx.subscribe(&panel, move |_, event, _| match event {
                FilesPanelEvent::OpenFile(opening) => {
                    opened.borrow_mut().push(opening.clone());
                }
                FilesPanelEvent::ShowComment { comment, .. } => {
                    comments_shown.borrow_mut().push(*comment);
                }
                FilesPanelEvent::ShowAllChanges(_)
                | FilesPanelEvent::SendReview(_)
                | FilesPanelEvent::SendPullRequestFeedback(_)
                | FilesPanelEvent::SendCiFailures(_) => {}
            })
        })
    };
    PanelWindow {
        cx,
        window,
        opened,
        comments_shown,
        folder,
        _opening: opening,
    }
}

/// `feat` in view with the panel on its `page`, `services` heard of it.
pub(super) fn feature_page(
    page: FilesPanelMode,
    services: BranchServices,
) -> (PanelWindow, gpui::VisualTestContext) {
    let panel = panel_window();
    panel.cx.update(|cx| {
        put_on_branch_for_test(&WorktreeId::new(FEATURE), "feat", services, cx);
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)));
            store.set_files_panel_mode(page);
        });
    });
    let visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
    visual.run_until_parked();
    (panel, visual)
}

impl PanelWindow {
    fn update<R>(&mut self, act: impl FnOnce(&mut FilesPanel, &mut Context<FilesPanel>) -> R) -> R {
        let answer = self
            .window
            .update(&mut self.cx, |panel, _, cx| act(panel, cx))
            .unwrap();
        self.cx.run_until_parked();
        answer
    }

    fn with_keyboard_in(
        &self,
        field: impl FnOnce(&FilesPanel) -> &Entity<TextField>,
    ) -> gpui::VisualTestContext {
        let mut visual = gpui::VisualTestContext::from_window(self.window.into(), &self.cx);
        self.window
            .update(&mut visual, |panel, window, cx| {
                window.focus(&field(panel).focus_handle(cx), cx);
            })
            .unwrap();
        visual.run_until_parked();
        visual
    }

    fn begin_search(&mut self, text: &str) {
        let query = query(text);
        self.update(|panel, _| {
            let (_, state) = panel.shown_state_mut().unwrap();
            state.search.query = query;
            state.search.running = Some(Uuid::new_v4());
        });
    }

    fn land(&mut self, text: &str, answer: Result<TextSearchResults, SearchFailure>) {
        let query = query(text);
        self.update(|panel, cx| {
            let worktree = WorktreeId::new(REPOSITORY);
            let search = &mut panel.worktrees.get_mut(&worktree).unwrap().search;
            search.running = None;
            let (results, failure) = match answer {
                Ok(results) => (results, None),
                Err(failure) => (search.landed_results(&query), Some(failure)),
            };
            let answer = SearchAnswer { results, failure };
            panel.land_search(&worktree, query, answer, cx);
        });
    }

    pub(super) fn opened(&self) -> Vec<(String, Option<usize>)> {
        self.opened
            .borrow()
            .iter()
            .map(|it| (it.path.clone(), it.line))
            .collect()
    }
}

fn query(text: &str) -> TextSearchQuery {
    TextSearchQuery {
        text: text.to_owned(),
        ..TextSearchQuery::default()
    }
}

fn found(hits: &[(&str, usize)]) -> Result<TextSearchResults, SearchFailure> {
    let files = hits
        .iter()
        .map(|(path, line)| TextSearchFileHits {
            path: (*path).to_owned(),
            hits: vec![TextSearchHit {
                line: *line,
                text: "foo".to_owned(),
                text_offset: 0,
                matches: std::iter::once(0..3).collect(),
                match_count: 1,
                is_cut_at_start: false,
                is_cut_at_end: false,
            }],
        })
        .collect();
    Ok(TextSearchResults {
        files,
        ..TextSearchResults::default()
    })
}

#[test]
fn a_click_on_a_file_left_off_disk_beeps_on_files_and_goes_to_it_on_changes() {
    let mut panel = panel_window();
    let listing = FileListing {
        tracked: vec!["far.txt".to_owned(), "near.txt".to_owned()],
        not_checked_out: vec!["far.txt".to_owned()],
        changes: vec![FileChange {
            path: "far.txt".to_owned(),
            kind: ChangeKind::Modified,
            lines: FileLines::Unscored,
        }],
        ..FileListing::default()
    };
    panel.update(|panel, cx| {
        let (_, state) = panel.shown_state_mut().unwrap();
        state.show_listing(LandedListing::new(listing, ChangesSince::Head));
        cx.notify();
    });
    let beeps_clicking = |path: &str, page| {
        panel.cx.update(|cx| set_page(page, cx));
        panel.cx.run_until_parked();
        let before = panel.cx.read(beeps_for_test);
        let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
        click(&format!("file-row {path}"), &mut visual);
        (panel.cx.read(beeps_for_test) - before, panel.opened().len())
    };

    assert_eq!(beeps_clicking("far.txt", PanelPage::Files), (1, 0));
    assert_eq!(beeps_clicking("near.txt", PanelPage::Files), (0, 1));
    assert_eq!(beeps_clicking("far.txt", PanelPage::Changes), (0, 2));
}

#[test]
fn a_new_querys_results_open_at_the_top_and_the_same_ones_again_stay_put() {
    let mut panel = panel_window();
    panel.cx.update(|cx| set_page(PanelPage::Search, cx));
    let paths: Vec<String> = (0..300).map(|index| format!("f{index}.rs")).collect();
    let hits: Vec<(&str, usize)> = paths.iter().map(|path| (path.as_str(), 1)).collect();
    panel.begin_search("foo");
    panel.land("foo", found(&hits));
    panel.cx.run_until_parked();
    let mut top_after_landing = |query: &str| {
        panel.update(|panel, _| {
            panel.search_list.scroll_to(gpui::ListOffset {
                item_ix: 200,
                offset_in_item: px(0.0),
            });
        });
        panel.cx.run_until_parked();
        panel.begin_search(query);
        panel.land(query, found(&hits));
        panel.cx.run_until_parked();
        panel.update(|panel, _| panel.search_list.logical_scroll_top().item_ix)
    };

    assert_eq!(top_after_landing("foo"), 200);
    assert_eq!(top_after_landing("bar"), 0);
}

#[test]
fn the_search_results_bar_counts_the_rows_not_drawn_yet_and_drags_to_the_last() {
    let mut panel = panel_window();
    panel.cx.update(|cx| set_page(PanelPage::Search, cx));
    panel.begin_search("foo");
    let paths: Vec<String> = (0..300).map(|index| format!("f{index}.rs")).collect();
    let hits: Vec<(&str, usize)> = paths.iter().map(|path| (path.as_str(), 1)).collect();
    panel.land("foo", found(&hits));
    let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
    let rows = |panel: &mut PanelWindow| {
        panel.update(|panel, cx| {
            let list = panel.search_list.clone();
            let extent = MeasuredList {
                list,
                row_height: 0.0,
            }
            .extent(cx);
            let last = panel.search_list.bounds_for_item(599);
            (extent.furthest, last.map(|it| it.bottom()))
        })
    };
    let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
    let (furthest, last) = rows(&mut panel);
    assert!(furthest > 500.0 * (metrics.pane_row_height() - 2.0));
    assert_eq!(last, None);

    drag_thumb_for_test(search_page::SEARCH_SCROLL_BAR, 5000.0, &mut visual);

    assert!(rows(&mut panel).1.is_some());
}

#[test]
fn undo_in_the_filter_never_brings_back_what_another_worktrees_held() {
    let mut panel = panel_window();
    panel.cx.update(|cx| {
        bind_text_field_for_test(cx);
        set_page(PanelPage::Files, cx);
    });
    let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
    panel
        .window
        .update(&mut visual, |panel, window, cx| {
            window.focus(&panel.filter_field.focus_handle(cx), cx);
        })
        .unwrap();
    visual.run_until_parked();
    visual.simulate_input("main");
    visual.simulate_keystrokes("secondary-z secondary-shift-z secondary-a backspace");
    visual.update(|_, cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        });
    });
    visual.run_until_parked();

    visual.simulate_keystrokes("secondary-z");

    let filter = panel.update(|panel, cx| panel.filter_field.read(cx).text().to_owned());
    assert_eq!(filter, "");
}

type FieldOf = fn(&FilesPanel) -> &Entity<TextField>;

const PANEL_FIELDS: [(PanelPage, FieldOf); 3] = [
    (PanelPage::Files, |panel| &panel.filter_field),
    (PanelPage::Search, |panel| &panel.search_field),
    (PanelPage::Search, |panel| &panel.paths_field),
];

#[test]
fn escape_empties_each_of_the_panels_fields_and_what_it_asks_for() {
    for (page, field) in PANEL_FIELDS {
        let mut panel = panel_window();
        panel.cx.update(|cx| {
            bind_text_field_for_test(cx);
            set_page(page, cx);
        });
        let asked = |panel: &mut PanelWindow| {
            panel.update(|panel, cx| {
                let state = panel.shown_state().unwrap();
                let query = &state.search.query;
                let asked = [&state.filter, &query.text, &query.paths].map(String::clone);
                (field(panel).read(cx).text().to_owned(), asked.concat())
            })
        };
        let mut visual = panel.with_keyboard_in(field);
        visual.simulate_input("main");
        assert_eq!(asked(&mut panel), ("main".to_owned(), "main".to_owned()));

        visual.simulate_keystrokes("escape");

        assert_eq!(asked(&mut panel), (String::new(), String::new()));
    }
}

#[test]
fn each_of_the_panels_fields_takes_a_theme_edited_with_no_setting_changed() {
    for (page, field) in PANEL_FIELDS {
        let panel = panel_window();
        panel.cx.update(|cx| set_page(page, cx));
        let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
        panel
            .window
            .update(&mut visual, |panel, window, cx| {
                let field = field(panel).clone();
                field.update(cx, |field, cx| {
                    field.set_text("absent", cx);
                    field.take_keyboard(window, cx);
                });
            })
            .unwrap();

        assert_focused_field_takes_a_chosen_theme(InterfaceSection::FilesPanel, &mut visual);
    }
}

#[test]
fn an_ignored_folder_opened_again_shows_what_was_written_in_it_since() {
    let mut scratch = crate::test_support::scratch_project::scratch();
    let repository = WorktreeId::new(&scratch.repository);
    let build = repository.join("build");
    std::fs::write(repository.join(".gitignore"), "build/\n").unwrap();
    std::fs::create_dir(&build).unwrap();
    std::fs::write(build.join("first.txt"), "").unwrap();
    scratch.cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&repository));
            store.set_shows_files_panel(true);
            store.set_files_panel_mode(PanelPage::Files.mode());
            store.set_shows_ignored_files(true);
        });
    });
    let window = open_panel(&mut scratch.cx);
    let is_listed = |path: &'static str| {
        move |cx: &mut TestAppContext| {
            let rows = window.update(cx, |panel, _, cx| panel.rows(PanelPage::Files, cx));
            rows.unwrap().iter().any(|row| row.path == path)
        }
    };
    let toggle = |scratch: &mut crate::test_support::scratch_project::Scratch, is_expanded| {
        let toggled = window.update(&mut scratch.cx, |panel, _, cx| {
            panel.set_folder_expanded("build", is_expanded, cx)
        });
        assert!(toggled.unwrap());
    };
    scratch.until(is_listed("build"));
    toggle(&mut scratch, true);
    scratch.until(is_listed("build/first.txt"));
    toggle(&mut scratch, false);
    std::fs::write(build.join("second.txt"), "").unwrap();

    toggle(&mut scratch, true);
    let shows_the_last_read = is_listed("build/first.txt")(&mut scratch.cx);

    assert!(shows_the_last_read);
    scratch.until(is_listed("build/second.txt"));
}

#[test]
fn a_search_error_is_selected_and_copied_and_never_edited() {
    let said = "fatal: command line, 'fo(': Unmatched ( or \\(";
    let mut panel = panel_window();
    panel.cx.update(|cx| {
        bind_text_field_for_test(cx);
        set_page(PanelPage::Search, cx);
    });
    panel.begin_search("fo(");
    panel.land("fo(", Err(SearchFailure::Said(said.to_owned())));
    let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
    let copied = |visual: &mut gpui::VisualTestContext| {
        visual.simulate_keystrokes("secondary-c");
        visual.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };
    visual.run_until_parked();
    let error = visual.debug_bounds(search_page::FAILURE_SELECTOR).unwrap();
    let (left, none) = (gpui::MouseButton::Left, gpui::Modifiers::none());
    let inset = gpui::point(px(1.0), px(1.0));
    let (from, to) = (error.origin + inset, error.bottom_right() - inset);

    visual.simulate_mouse_down(from, left, none);
    visual.simulate_mouse_move(to, left, none);
    visual.simulate_mouse_up(to, left, none);
    let dragged_over = copied(&mut visual);
    visual.simulate_keystrokes("secondary-x backspace secondary-v");
    visual.simulate_input("x");
    visual.simulate_keystrokes("secondary-a");

    assert_eq!(dragged_over.as_deref(), Some(said));
    assert_eq!(copied(&mut visual).as_deref(), Some(said));
}

#[test]
fn resting_on_a_footer_that_says_something_shows_its_tooltip() {
    for page in [PanelPage::Changes, PanelPage::Search] {
        let mut panel = panel_window();
        panel.cx.update(|cx| set_page(page, cx));
        let shows_tooltip = |panel: &mut PanelWindow| {
            let mut visual = gpui::VisualTestContext::from_window(panel.window.into(), &panel.cx);
            visual.run_until_parked();
            let shown = visual.update(|_, cx| FilesPanel::shown_page(cx));
            assert_eq!(shown, Some(page));
            let footer = visual.debug_bounds(page_parts::FOOTER_SELECTOR).unwrap();
            let none = gpui::Modifiers::none();
            visual.simulate_mouse_move(Point::default(), None, none);
            visual.simulate_mouse_move(footer.center(), None, none);
            visual.executor().advance_clock(Duration::from_secs(2));
            visual.run_until_parked();
            visual
                .debug_bounds(multishell_ui::components::tooltip::TOOLTIP_SELECTOR)
                .is_some()
        };
        assert!(!shows_tooltip(&mut panel), "{page:?} says nothing yet");

        panel.update(|panel, _| {
            let (_, state) = panel.shown_state_mut().unwrap();
            let empty = LandedListing::new(FileListing::default(), ChangesSince::Head);
            state.show_listing(empty);
        });
        panel.begin_search("fo");
        panel.land("fo", found(&[("a.txt", 1)]));

        assert!(shows_tooltip(&mut panel), "{page:?}");
    }
}
