use std::time::Duration;

use multishell_platform::composited_glyphs_for_test;

use super::window_keybinds::Keyed;
use super::*;
use crate::quick_switcher::SwitcherScope;

impl Keyed {
    fn over_two_agents_at_work() -> Keyed {
        let mut keyed = Keyed::over_tabs(2);
        keyed.put_both_in(SessionState::Running);
        keyed
    }

    fn put_both_in(&mut self, state: SessionState) {
        for index in 0..2 {
            let pane = self.tab_of(REPOSITORY, index).focused_session_id;
            let summary = SessionSummary {
                state: Some(state),
                ..SessionSummary::default()
            };
            self.window
                .update(&mut self.cx, |workspace, _, cx| {
                    let terminal = workspace.panes().read(cx).pane(pane).unwrap().clone();
                    terminal.update(cx, |terminal, cx| {
                        terminal.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                    });
                })
                .unwrap();
        }
        self.cx.run_until_parked();
        self.stay_still();
    }

    fn stay_still(&mut self) {
        self.cx.executor().advance_clock(Duration::from_millis(250));
        self.cx.run_until_parked();
    }

    fn places_composited(&mut self) -> Vec<(f32, f32)> {
        let glyphs = self.cx.update(|_, cx| composited_glyphs_for_test(cx));
        let places = glyphs.iter().map(|it| it.bounds.origin);
        places.map(|it| (it.x.into(), it.y.into())).collect()
    }
}

#[test]
fn every_agent_at_work_has_a_dot_of_its_own_with_the_compositor() {
    let mut keyed = Keyed::over_two_agents_at_work();
    let mut places = keyed.places_composited();
    let count = places.len();
    assert!(count >= 4, "{places:?}");
    places.sort_by(|a, b| a.partial_cmp(b).unwrap());
    places.dedup();
    assert_eq!(places.len(), count);
}

#[test]
fn no_dot_of_the_compositors_shows_through_the_switcher() {
    let mut keyed = Keyed::over_two_agents_at_work();
    let count = keyed.places_composited().len();
    assert!(count > 0);
    keyed.show_scope(SwitcherScope::All);
    keyed.stay_still();
    assert_eq!(keyed.places_composited(), []);

    keyed
        .window
        .update(&mut keyed.cx, |workspace, window, cx| {
            workspace.close_quick_switcher(window, cx);
        })
        .unwrap();
    keyed.stay_still();
    keyed.stay_still();
    assert_eq!(keyed.places_composited().len(), count);
}

#[test]
fn a_dot_goes_from_the_compositor_as_its_agent_stops() {
    let mut keyed = Keyed::over_two_agents_at_work();
    assert!(!keyed.places_composited().is_empty());
    keyed.put_both_in(SessionState::Done);
    assert_eq!(keyed.places_composited(), []);
}
