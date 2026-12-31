use gpui::SystemNotificationResponse;
use multishell_core::model::settings::{NotifiableState, NotificationPreference};
use multishell_core::model::tabs::TerminalTab;
use multishell_daemon::StateNews;

use super::keyed::Keyed;
use super::*;
use crate::agents::{hear_news, hear_summary};

fn summary(state: Option<SessionState>) -> SessionSummary {
    SessionSummary {
        state,
        ..SessionSummary::default()
    }
}

/// Every banner on, over `tabs` in the repository and one in the other worktree.
fn notified(tabs: usize) -> Keyed {
    let mut keyed = Keyed::over(|store| {
        store
            .open_tab(&WorktreeId::new(FEATURE), None, None)
            .unwrap();
        for _ in 0..tabs {
            store
                .open_tab(&WorktreeId::new(REPOSITORY), None, None)
                .unwrap();
        }
        let mut every_state = NotificationPreference::default();
        for &state in NotifiableState::ALL {
            every_state.set(state, true);
        }
        store.set_notification_preference(every_state);
    });
    keyed.cx.update(|_, cx| {
        cx.set_app_identity("multishell.test", "Multishell");
        crate::notifications::init(cx);
    });
    keyed.cx.deactivate_window();
    keyed.come_back();
    keyed
}

impl Keyed {
    pub(super) fn tab_of(&mut self, worktree: &str, index: usize) -> TerminalTab {
        self.saved(|workspace| {
            let id = WorktreeId::new(worktree);
            let mut tabs = workspace.tabs_in(&id);
            tabs.nth(index).unwrap().clone()
        })
    }

    fn report(&mut self, pane: PaneId, state: SessionState) {
        self.report_titled(None, pane, state);
    }

    fn report_titled(&mut self, title: Option<&str>, pane: PaneId, state: SessionState) {
        self.cx.update(|_, cx| {
            let news = StateNews {
                state,
                message: None,
                duration: None,
                is_silent: false,
                asks_question: false,
            };
            let summary = SessionSummary {
                title: title.map(str::to_owned),
                ..summary(Some(state))
            };
            hear_summary(pane, &summary, cx);
            if state != SessionState::Running {
                hear_news(pane, &news, &summary, cx);
            }
        });
        self.cx.run_until_parked();
    }

    fn come_back(&mut self) {
        self.cx.update(|window, _| window.activate_window());
        self.cx.run_until_parked();
    }

    fn banners(&mut self) -> usize {
        self.cx.delivered_system_notifications().len()
    }

    fn taken_back(&mut self) -> usize {
        self.cx.dismissed_system_notifications().len()
    }

    fn report_then_click_its_banner(&mut self, pane: PaneId) {
        self.report(pane, SessionState::Failed);
        assert_eq!(self.banners(), 1);
        self.click_first_banner();
    }

    fn click_first_banner(&mut self) {
        let banner = self.cx.delivered_system_notifications().remove(0);
        let response = SystemNotificationResponse {
            tag: banner.tag,
            action_id: None,
        };
        self.cx.simulate_system_notification_response(response);
        self.cx.run_until_parked();
    }

    fn active_pane_of(&mut self, worktree: &str) -> PaneId {
        self.saved(|workspace| {
            let id = WorktreeId::new(worktree);
            let tab = workspace.active_tab(&id);
            tab.unwrap().focused_session_id
        })
    }

    fn select(&mut self, worktree: &str) {
        self.cx.update(|_, cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(worktree)))
            });
        });
        self.cx.run_until_parked();
    }
}

#[test]
fn a_banner_is_taken_back_once_as_the_state_it_named_moves_on() {
    let mut keyed = notified(2);
    let behind = keyed.tab_of(REPOSITORY, 0).focused_session_id;

    keyed.report(behind, SessionState::Waiting);
    assert_eq!((keyed.banners(), keyed.taken_back()), (1, 0));

    for _ in 0..2 {
        keyed.report(behind, SessionState::Running);
        assert_eq!((keyed.banners(), keyed.taken_back()), (0, 1));
    }
}

#[test]
fn turning_to_the_pane_or_closing_its_tab_takes_its_banner_back() {
    let turn_to: fn(&mut Keyed, &TerminalTab) = |keyed, tab| {
        let tab = tab.id;
        keyed
            .cx
            .update(|_, cx| change(cx, |store| store.activate_tab(tab)));
    };
    let close: fn(&mut Keyed, &TerminalTab) = |keyed, tab| {
        let tab = tab.id;
        keyed
            .cx
            .update(|_, cx| change(cx, |store| store.close_tab(tab)));
    };
    for act in [turn_to, close] {
        let mut keyed = notified(2);
        let behind = keyed.tab_of(REPOSITORY, 0);
        keyed.report(behind.focused_session_id, SessionState::Waiting);
        assert_eq!((keyed.banners(), keyed.taken_back()), (1, 0));

        act(&mut keyed, &behind);
        keyed.cx.run_until_parked();

        assert_eq!((keyed.banners(), keyed.taken_back()), (0, 1));
    }
}

#[test]
fn a_pane_on_screen_posts_only_while_the_user_is_in_another_app_and_coming_back_takes_it_back() {
    let mut keyed = notified(1);
    let shown = keyed.tab_of(REPOSITORY, 0).focused_session_id;
    keyed.report(shown, SessionState::Done);
    assert_eq!(keyed.banners(), 0);

    keyed.turn_to_settings();
    keyed.report(shown, SessionState::Done);
    assert_eq!(keyed.banners(), 0);
    keyed.cx.update(|_, cx| crate::settings::close(cx));
    keyed.come_back();

    keyed.cx.deactivate_window();
    keyed.report(shown, SessionState::Done);
    assert_eq!((keyed.banners(), keyed.taken_back()), (1, 0));

    keyed.come_back();
    assert_eq!((keyed.banners(), keyed.taken_back()), (0, 1));
}

#[test]
fn a_click_on_a_banner_brings_its_tab_and_worktree_up() {
    let mut keyed = notified(1);
    let elsewhere = keyed.tab_of(FEATURE, 0).focused_session_id;

    keyed.report_then_click_its_banner(elsewhere);

    let selected = keyed.saved(|it| it.selected_worktree_id.clone());
    assert_eq!(selected.as_deref(), Some(Path::new(FEATURE)));
    assert_eq!(keyed.active_pane_of(FEATURE), elsewhere);
}

#[test]
fn a_click_leaves_the_done_of_the_tab_that_was_in_front_there_unseen() {
    let mut keyed = notified(2);
    let clicked = keyed.tab_of(REPOSITORY, 0).focused_session_id;
    let in_front = keyed.active_pane_of(REPOSITORY);
    keyed.select(FEATURE);
    keyed.report(clicked, SessionState::Failed);
    keyed.report(in_front, SessionState::Done);
    assert_eq!((keyed.banners(), keyed.taken_back()), (2, 0));

    keyed.click_first_banner();

    assert_eq!(keyed.active_pane_of(REPOSITORY), clicked);
    assert_eq!((keyed.banners(), keyed.taken_back()), (1, 1));
}

#[test]
fn a_banner_is_titled_by_the_pane_that_reported_and_the_name_its_worktree_was_given() {
    let mut keyed = notified(1);
    let pane = keyed.tab_of(FEATURE, 0).focused_session_id;
    let reporter = keyed.cx.update(|_, cx| {
        change(cx, |store| {
            store.set_custom_name(&WorktreeId::new(FEATURE), Some("Checkout flow"));
            store.split_pane(pane, SplitAxis::Horizontal, None, false)
        })
        .flatten()
        .unwrap()
    });
    assert_eq!(keyed.tab_of(FEATURE, 0).focused_session_id, pane);

    keyed.report_titled(Some("vim"), pane, SessionState::Running);
    keyed.report_titled(Some("make release"), reporter, SessionState::Waiting);

    let banner = keyed.cx.delivered_system_notifications().remove(0);
    assert_eq!(banner.title, "make release · demo › Checkout flow");
}

#[test]
fn a_click_whose_folder_has_gone_is_told_and_moves_no_selection_or_tab() {
    let mut keyed = notified(2);
    let behind = keyed.tab_of(REPOSITORY, 0).focused_session_id;
    let in_front = keyed.active_pane_of(REPOSITORY);
    keyed.select(FEATURE);
    keyed
        .cx
        .update(|_, cx| lose_folder_for_test(REPOSITORY, cx));

    keyed.report_then_click_its_banner(behind);

    assert!(keyed.cx.has_pending_prompt());
    let selected = keyed.saved(|it| it.selected_worktree_id.clone());
    assert_eq!(selected.as_deref(), Some(Path::new(FEATURE)));
    assert_eq!(keyed.active_pane_of(REPOSITORY), in_front);
}

#[test]
fn a_click_on_the_unfocused_pane_of_a_split_gives_that_pane_the_keyboard() {
    let mut keyed = notified(1);
    let tab = keyed.tab_of(REPOSITORY, 0);
    keyed.cx.update(|_, cx| {
        change(cx, |store| {
            store.split_focused_pane(tab.id, SplitAxis::Horizontal);
        });
    });
    keyed.select(FEATURE);
    let split = keyed.tab_of(REPOSITORY, 0);
    let panes = split.root.session_ids();
    let unfocused = *panes
        .iter()
        .find(|id| **id != split.focused_session_id)
        .unwrap();

    keyed.report_then_click_its_banner(unfocused);

    assert_eq!(keyed.tab().focused_session_id, unfocused);
    assert!(keyed.has_keyboard_in_focused_pane());
}
