use multishell_core::shared::cycle_direction::CycleDirection;

use super::*;

impl PanelWindow {
    fn land_while_searching(&mut self, text: &str, hits: &[(&str, usize)]) {
        let query = query(text);
        let files = found(hits).unwrap().files;
        self.update(|panel, cx| {
            let worktree = WorktreeId::new(REPOSITORY);
            let running = panel.worktrees[&worktree].search.running.unwrap();
            panel.land_files_found(&worktree, running, &query, files, cx);
        });
    }

    fn listed(&mut self) -> Vec<String> {
        self.update(|panel, _| {
            let results = panel.shown_state().unwrap().search.results();
            let files = results.map_or(&[][..], |it| &it.files);
            files.iter().map(|it| it.path.clone()).collect()
        })
    }

    fn press_return(&mut self) {
        let mut visual = self.with_keyboard_in(|panel| &panel.search_field);
        visual.simulate_keystrokes("enter");
    }
}

fn window_on_the_search_page() -> PanelWindow {
    let panel = panel_window();
    panel.cx.update(|cx| {
        bind_text_field_for_test(cx);
        set_page(PanelPage::Search, cx);
    });
    panel.cx.run_until_parked();
    panel
}

#[test]
fn return_before_a_new_querys_search_ends_opens_its_first_line_once_it_does() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("fo");
    panel.land("fo", found(&[("a.txt", 1)]));
    panel.begin_search("foo");

    panel.press_return();
    let while_searching = panel.opened();
    panel.land("foo", found(&[("b.txt", 3)]));

    assert_eq!(while_searching, []);
    assert_eq!(panel.opened(), [("b.txt".to_owned(), Some(3))]);
    panel.begin_search("foo");
    panel.land("foo", found(&[("c.txt", 1)]));
    assert_eq!(panel.opened().len(), 1);
}

#[test]
fn a_new_querys_first_files_replace_the_rows_and_the_next_join_them() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("fo");
    panel.land("fo", found(&[("a.txt", 1)]));
    panel.update(|panel, cx| panel.step_hit(CycleDirection::Next, cx));

    panel.begin_search("foo");
    assert_eq!(panel.listed(), ["a.txt"]);
    panel.land_while_searching("foo", &[("b.txt", 1)]);
    assert_eq!(panel.listed(), ["b.txt"]);
    panel.land_while_searching("foo", &[("b.txt", 2), ("c.txt", 1)]);

    assert_eq!(panel.listed(), ["b.txt", "c.txt"]);
    panel.press_return();
    assert_eq!(panel.opened(), [("b.txt".to_owned(), Some(1))]);
    panel.land("foo", Err(SearchFailure::NoGit));
    assert_eq!(panel.listed(), ["b.txt", "c.txt"]);
}

#[test]
fn files_found_by_a_search_another_has_replaced_are_dropped() {
    let mut panel = panel_window();
    panel.begin_search("fo");
    panel.update(|panel, cx| {
        let files = found(&[("a.txt", 1)]).unwrap().files;
        let worktree = WorktreeId::new(REPOSITORY);
        panel.land_files_found(&worktree, Uuid::new_v4(), &query("f"), files, cx);
    });

    assert_eq!(panel.listed(), [""; 0]);
}

#[test]
fn return_before_a_new_querys_first_files_opens_their_first_line_as_they_come() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("foo");
    panel.press_return();
    panel.land_while_searching("foo", &[("b.txt", 3)]);
    panel.land_while_searching("foo", &[("c.txt", 1)]);

    assert_eq!(panel.opened(), [("b.txt".to_owned(), Some(3))]);
}

#[test]
fn a_return_waiting_while_the_text_is_typed_on_opens_the_last_texts_first_line() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("fo");
    panel.press_return();
    panel.begin_search("foo");
    panel.land("foo", found(&[("b.txt", 3)]));

    assert_eq!(panel.opened(), [("b.txt".to_owned(), Some(3))]);
}

#[test]
fn a_return_waiting_as_another_worktree_is_shown_opens_in_its_own_with_its_own_text() {
    let mut panel = window_on_the_search_page();
    let repository = WorktreeId::new(REPOSITORY);
    panel.begin_search("foo");
    panel.press_return();
    panel.cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        });
    });
    panel.cx.run_until_parked();
    panel.land("foo", found(&[("b.txt", 3)]));

    let opening = panel.opened.borrow()[0].clone();
    assert_eq!(opening.worktree, repository);
    assert_eq!(opening.found.unwrap().text, "foo");
}

#[test]
fn return_during_a_rerun_of_the_rows_shown_opens_at_once() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("fo");
    panel.land("fo", found(&[("a.txt", 1)]));
    panel.begin_search("fo");

    panel.press_return();

    assert_eq!(panel.opened(), [("a.txt".to_owned(), Some(1))]);
}

#[test]
fn a_return_waiting_on_a_search_that_fails_opens_nothing_later() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("fo(");
    panel.press_return();
    panel.land("fo(", Err(SearchFailure::NoGit));
    panel.begin_search("foo");
    panel.land("foo", found(&[("b.txt", 3)]));

    assert_eq!(panel.opened(), []);
}

#[test]
fn return_opens_the_first_line_where_a_rerun_no_longer_lists_the_selected_one() {
    let mut panel = window_on_the_search_page();
    panel.begin_search("fo");
    panel.land("fo", found(&[("a.txt", 1), ("b.txt", 2)]));
    panel.update(|panel, cx| panel.step_hit(CycleDirection::Previous, cx));
    panel.land("fo", found(&[("a.txt", 1)]));

    panel.press_return();

    assert_eq!(panel.opened(), [("a.txt".to_owned(), Some(1))]);
}

#[test]
fn a_search_asked_for_as_its_worktree_comes_into_view_outlasts_the_kept_one() {
    let mut panel = panel_window();
    let feature = WorktreeId::new(FEATURE);
    panel.update(|panel, _| {
        let kept = panel.worktrees.entry(feature.clone()).or_default();
        kept.search.query = TextSearchQuery {
            paths: "src".to_owned(),
            ..query("widget")
        };
    });
    let window = panel.window;

    panel.cx.update(|cx| {
        change(cx, |store| store.select_worktree(Some(&feature)));
        cx.defer(move |cx| {
            let _waiting = window
                .update(cx, |panel, _, cx| {
                    assert_eq!(panel.search_field.read(cx).text(), "widget");
                    panel.search_now(query("gadget"), cx)
                })
                .unwrap();
        });
    });
    panel.cx.run_until_parked();

    let (asked, text, paths) = panel.update(|panel, cx| {
        (
            panel.shown_state().unwrap().search.query.clone(),
            panel.search_field.read(cx).text().to_owned(),
            panel.paths_field.read(cx).text().to_owned(),
        )
    });
    assert_eq!(asked, query("gadget"));
    assert_eq!((text.as_str(), paths.as_str()), ("gadget", ""));
}

#[test]
fn the_helpers_search_is_answered_with_what_git_found_before_it_failed() {
    let mut panel = panel_window();
    let (landed, mut answered) = oneshot::channel();
    panel.begin_search("foo");
    panel.update(|panel, _| {
        panel.search_waiters.push(SearchWaiter {
            worktree: WorktreeId::new(REPOSITORY),
            query: query("foo"),
            landed,
        });
    });

    panel.land_while_searching("foo", &[("a.txt", 1)]);
    panel.land("foo", Err(SearchFailure::Said("cut short".to_owned())));

    let answer = answered.try_recv().unwrap();
    let paths: Vec<&str> = answer.results.files.iter().map(|it| &*it.path).collect();
    assert_eq!(paths, ["a.txt"]);
    assert_eq!(
        answer.failure,
        Some(SearchFailure::Said("cut short".to_owned()))
    );
}
