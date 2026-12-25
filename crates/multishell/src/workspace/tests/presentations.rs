use std::cell::RefCell;
use std::rc::Rc;

use gpui::VisualTestContext;
use multishell_core::model::tabs::TabId;
use multishell_core::shared::id::PaneId;
use multishell_ui::components::drawn_alert;
use serde_json::{Value, json};

use super::*;
use crate::alert_words::AlertWords;
use crate::alerts::show_alert;
use crate::presentations::{Presentation, dismiss_topmost, presented};
use crate::prompts::title_over;
use crate::questions::{Confirmation, confirm};

const TAB_NAME: &str = "Server";

struct Presenting {
    _folder: TempDir,
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    tab: TabId,
    pane: PaneId,
    answers: Rc<RefCell<Vec<bool>>>,
}

fn presenting() -> Presenting {
    let (folder, mut store) = store_with_one_project();
    let tab = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    store.set_custom_title(tab.id, Some(TAB_NAME));
    store.select_worktree(Some(&WorktreeId::new(FEATURE)));
    let (cx, window) = window_over(store);
    cx.update(drawn_alert::init);
    let mut cx = VisualTestContext::from_window(window.into(), &cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    Presenting {
        _folder: folder,
        cx,
        window,
        tab: tab.id,
        pane: tab.focused_session_id,
        answers: Rc::default(),
    }
}

impl Presenting {
    fn listed(&mut self) -> Vec<Value> {
        self.cx
            .cx
            .update(|cx| presented(cx).iter().map(Presentation::json).collect())
    }

    fn dismiss(&mut self) -> Option<Value> {
        let dismissed = self.cx.cx.update(dismiss_topmost);
        self.cx.run_until_parked();
        dismissed.map(|it| it.json())
    }

    fn tell(&mut self, title: &str) {
        tell_in(&mut self.cx, title);
    }

    fn ask(&mut self, confirmation: Confirmation) {
        let answers = self.answers.clone();
        self.cx.update(|window, cx| {
            let answer = confirm(confirmation, "Sure?", "Why.", "Go Ahead", window, cx);
            cx.spawn(async move |_| {
                let is_confirmed = answer.await;
                answers.borrow_mut().push(is_confirmed);
            })
            .detach();
        });
        self.cx.run_until_parked();
    }

    fn title_up(&mut self) -> Option<String> {
        let window = self.window.window_id();
        self.cx.update(|_, cx| title_over(window, cx))
    }

    fn settings(&mut self) -> VisualTestContext {
        self.cx.update(|_, cx| crate::settings::show(None, cx));
        self.cx.run_until_parked();
        let main = self.window.window_id();
        let windows = self.cx.windows();
        let settings = windows.iter().find(|it| it.window_id() != main).unwrap();
        VisualTestContext::from_window(*settings, &self.cx)
    }

    fn is_alert_drawn(&mut self) -> bool {
        self.cx.update(|window, _| window.has_active_prompt())
    }

    fn in_workspace<T>(
        &mut self,
        act: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> T,
    ) -> T {
        let acted = self.window.update(&mut self.cx, act).unwrap();
        self.cx.run_until_parked();
        acted
    }
}

fn tell_in(window: &mut VisualTestContext, title: &str) {
    let words = AlertWords::new(title.to_owned(), "Why.".to_owned());
    window.update(|window, cx| drop(show_alert(&words, window, cx)));
    window.run_until_parked();
}

fn alert(title: &str) -> Value {
    json!({ "kind": "alert", "title": title, "message": "Why." })
}

#[test]
fn an_alert_is_listed_with_its_words_until_it_is_dismissed() {
    let mut app = presenting();
    assert_eq!(app.listed(), [] as [Value; 0]);
    assert_eq!(app.dismiss(), None);

    app.tell("Not Fetched");
    assert_eq!(app.listed(), [alert("Not Fetched")]);
    assert_eq!(app.dismiss(), Some(alert("Not Fetched")));

    assert_eq!(app.listed(), [] as [Value; 0]);
    assert!(!app.is_alert_drawn());
}

#[test]
fn each_question_is_listed_by_its_kind_and_a_dismissal_answers_it_no() {
    let mut app = presenting();
    let feature = WorktreeId::new(FEATURE);
    let questions = [
        (Confirmation::Quit, "quit-confirmation"),
        (Confirmation::ClosePane(app.pane), "close-confirmation"),
        (Confirmation::CloseTab(app.tab), "close-confirmation"),
        (
            Confirmation::RemoveProject(ProjectId::new(REPOSITORY)),
            "project-removal",
        ),
        (
            Confirmation::RemoveWorktree(feature.clone()),
            "worktree-removal",
        ),
        (Confirmation::UpdateWorktree(feature.clone()), "base-update"),
        (Confirmation::AbortUpdate(feature.clone()), "update-abort"),
        (Confirmation::PushBranch(feature), "branch-publish"),
    ];
    for (asked, (confirmation, kind)) in questions.into_iter().enumerate() {
        app.ask(confirmation);
        assert_eq!(app.listed(), [json!({ "kind": kind })]);

        assert_eq!(app.dismiss(), Some(json!({ "kind": kind })));
        assert_eq!(*app.answers.borrow(), vec![false; asked + 1]);
        assert!(!app.is_alert_drawn(), "{kind}");
    }
}

#[test]
fn prompts_in_one_window_are_listed_and_dismissed_in_the_order_they_come_up() {
    let mut app = presenting();
    app.tell("Same");
    app.ask(Confirmation::Quit);
    app.tell("Same");
    let question = json!({ "kind": "quit-confirmation" });
    assert_eq!(
        app.listed(),
        [alert("Same"), question.clone(), alert("Same")]
    );

    for (dismissed, left) in [(alert("Same"), 2), (question, 1), (alert("Same"), 0)] {
        assert_eq!(app.dismiss(), Some(dismissed));
        assert_eq!(app.listed().len(), left);
        assert_eq!(app.is_alert_drawn(), left > 0);
    }
    assert_eq!(*app.answers.borrow(), [false]);
}

#[test]
fn each_windows_alert_is_dismissed_from_its_own_window_though_another_has_its_title() {
    for title_in_other in ["In Settings", "In The Workspace"] {
        let mut app = presenting();
        let other = app.cx.cx.add_window(|_, _| gpui::Empty);
        app.tell("In The Workspace");
        other
            .update(&mut app.cx, |_, window, cx| {
                let words = AlertWords::new(title_in_other.to_owned(), "Why.".to_owned());
                drop(show_alert(&words, window, cx));
            })
            .unwrap();
        app.cx.run_until_parked();
        let is_drawn_in_other = |app: &mut Presenting| {
            other
                .update(&mut app.cx, |_, window, _| window.has_active_prompt())
                .unwrap()
        };

        app.dismiss();
        assert!(!app.is_alert_drawn());
        assert!(is_drawn_in_other(&mut app), "{title_in_other}");
        app.dismiss();
        assert!(!is_drawn_in_other(&mut app));
    }
}

#[test]
fn an_alert_over_settings_as_it_closes_leaves_the_workspaces_own_of_the_same_title_unread() {
    let mut app = presenting();
    app.tell("Same");
    let mut settings = app.settings();
    app.cx.update(|_, cx| cx.reset_prompt_builder());
    tell_in(&mut settings, "Same");

    app.cx.update(|_, cx| crate::settings::close(cx));
    app.cx.run_until_parked();

    assert_eq!(app.listed(), [alert("Same"), alert("Same")]);
}

#[test]
fn alerts_over_settings_as_it_closes_wait_their_turn_over_the_workspace_and_its_question_goes() {
    let mut app = presenting();
    app.tell("In The Workspace");
    let mut settings = app.settings();
    tell_in(&mut settings, "First");
    let answers = app.answers.clone();
    settings.update(|window, cx| {
        let subject = Confirmation::RemoveProject(ProjectId::new(REPOSITORY));
        let answer = confirm(subject, "Sure?", "Why.", "Remove", window, cx);
        cx.spawn(async move |_| {
            let is_confirmed = answer.await;
            answers.borrow_mut().push(is_confirmed);
        })
        .detach();
    });
    tell_in(&mut settings, "Second");
    assert_eq!(app.listed().len(), 4);

    app.cx.update(|_, cx| crate::settings::close(cx));
    app.cx.run_until_parked();

    assert_eq!(*app.answers.borrow(), [false]);
    let titles = ["In The Workspace", "First", "Second"];
    assert_eq!(app.listed(), titles.map(alert));
    for title in titles {
        assert_eq!(app.title_up().as_deref(), Some(title));
        assert!(app.is_alert_drawn());
        assert_eq!(app.dismiss(), Some(alert(title)));
    }
    assert_eq!(app.title_up(), None);
    assert!(!app.is_alert_drawn());
}

#[test]
fn an_alert_the_system_never_answers_as_settings_closes_comes_up_over_the_workspace() {
    let mut app = presenting();
    app.cx.update(|_, cx| cx.reset_prompt_builder());
    let mut settings = app.settings();
    tell_in(&mut settings, "Left");

    app.cx.update(|_, cx| crate::settings::close(cx));
    app.cx.run_until_parked();
    assert_eq!(app.title_up().as_deref(), Some("Left"));
    app.cx.simulate_prompt_answer("OK");
    app.cx.run_until_parked();
    assert_eq!(app.title_up().as_deref(), Some("Left"));

    app.cx.simulate_prompt_answer("OK");
    app.cx.run_until_parked();
    assert_eq!(app.title_up(), None);
}

#[test]
fn a_question_whose_subject_goes_while_it_waits_behind_an_alert_never_comes_up() {
    let mut app = presenting();
    app.tell("Not Fetched");
    app.ask(Confirmation::RemoveProject(ProjectId::new(REPOSITORY)));

    app.cx.update(|_, cx| {
        crate::projects::remove_project(&ProjectId::new(REPOSITORY), cx);
    });
    app.cx.run_until_parked();

    assert_eq!(*app.answers.borrow(), [false]);
    assert_eq!(app.listed(), [alert("Not Fetched")]);
    assert!(app.is_alert_drawn());
    app.dismiss();
    assert!(!app.is_alert_drawn());
}

#[test]
fn a_tabs_name_field_is_dismissed_with_its_name_unchanged() {
    let mut app = presenting();
    let tab = app.cx.debug_bounds("tab Server").unwrap().center();
    double_click(tab, &mut app.cx);
    app.cx.simulate_input("Typed");
    assert_eq!(app.listed(), [json!({ "kind": "tab-rename" })]);

    assert_eq!(app.dismiss(), Some(json!({ "kind": "tab-rename" })));

    assert_eq!(app.listed(), [] as [Value; 0]);
    let title = app.cx.update(|_, cx| {
        let tab = saved_workspace(cx).unwrap().tab(app.tab).unwrap();
        tab.custom_title.clone()
    });
    assert_eq!(title.as_deref(), Some(TAB_NAME));
}

#[test]
fn a_worktrees_name_field_is_dismissed_with_nothing_named_and_goes_with_its_worktree() {
    for is_removed in [false, true] {
        let mut app = presenting();
        app.in_workspace(|workspace, window, cx| {
            workspace.sidebar.update(cx, |sidebar, cx| {
                sidebar.rename_for_test(&WorktreeId::new(FEATURE), window, cx);
            });
        });
        app.cx.simulate_input("Typed");
        assert_eq!(app.listed(), [json!({ "kind": "worktree-rename" })]);

        if is_removed {
            app.cx.update(|_, cx| {
                crate::projects::remove_project(&ProjectId::new(REPOSITORY), cx);
            });
            app.cx.run_until_parked();
        } else {
            assert_eq!(app.dismiss(), Some(json!({ "kind": "worktree-rename" })));
        }

        assert_eq!(app.listed(), [] as [Value; 0]);
        let names = app
            .cx
            .update(|_, cx| saved_workspace(cx).unwrap().custom_worktree_names.len());
        assert_eq!(names, 0);
    }
}

#[test]
fn an_alert_is_dismissed_before_the_sheet_under_it_and_the_quick_switcher_by_itself() {
    let mut app = presenting();
    app.in_workspace(|workspace, window, cx| {
        workspace.open_new_worktree_sheet(Some(ProjectId::new(REPOSITORY)), window, cx);
    });
    app.tell("Not Added");
    let sheet = json!({ "kind": "new-worktree" });
    assert_eq!(app.listed(), [alert("Not Added"), sheet.clone()]);
    assert_eq!(app.dismiss(), Some(alert("Not Added")));
    assert_eq!(app.dismiss(), Some(sheet));

    app.in_workspace(|workspace, window, cx| workspace.show_quick_switcher(None, window, cx));
    let switcher = json!({ "kind": "quick-switcher" });
    assert_eq!(app.listed(), std::slice::from_ref(&switcher));
    assert_eq!(app.dismiss(), Some(switcher));
    assert_eq!(app.dismiss(), None);
}
