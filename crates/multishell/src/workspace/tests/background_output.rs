use multishell_daemon::{SessionState, SessionSummary};

use super::window_keybinds::Keyed;
use super::*;
use crate::debug_tools::{count_window_draws, window_draws};
use crate::terminal::TerminalPane;

impl Keyed {
    fn window_draws_as_it_prints(&mut self, pane: PaneId) -> u64 {
        self.cx.run_until_parked();
        let before = self.cx.update(|_, cx| {
            count_window_draws(cx);
            window_draws(cx)
        });
        self.change_pane(pane, |pane, cx| pane.print_for_test("Working\r", cx));
        self.cx.update(|_, cx| window_draws(cx)) - before
    }

    fn change_pane(
        &mut self,
        pane: PaneId,
        change: impl FnOnce(&mut TerminalPane, &mut Context<TerminalPane>),
    ) {
        let open = self
            .window
            .read_with(&self.cx, |workspace, cx| {
                workspace.panes().read(cx).pane(pane).cloned()
            })
            .unwrap()
            .unwrap();
        self.cx.update(|_, cx| open.update(cx, change));
        self.cx.run_until_parked();
    }

    fn panes_of_each_tab(&mut self) -> Vec<PaneId> {
        self.cx.update(|_, cx| {
            let tabs = &saved_workspace(cx).unwrap().tabs;
            tabs.iter().map(|tab| tab.focused_session_id).collect()
        })
    }
}

fn working_agent() -> SessionSummary {
    SessionSummary {
        agent: Some("claude".to_owned()),
        state: Some(SessionState::Running),
        ..SessionSummary::default()
    }
}

#[test]
fn an_agent_printing_in_a_tab_behind_draws_no_frame_and_the_one_in_front_does() {
    let mut keyed = Keyed::over_tabs(2);
    let [behind, in_front] = keyed.panes_of_each_tab()[..] else {
        panic!("two tabs");
    };
    for pane in [behind, in_front] {
        keyed.change_pane(pane, |pane, cx| {
            pane.apply_for_test(vec![SessionUpdate::Changed(working_agent())], cx);
        });
    }

    assert!(keyed.window_draws_as_it_prints(in_front) > 0);
    assert_eq!(keyed.window_draws_as_it_prints(behind), 0);
}
