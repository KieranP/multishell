use gpui::{Modifiers, MouseButton};

use super::window_keybinds::Keyed;
use super::*;
use crate::terminal::daemon_session_for_test::DaemonSession;

impl Keyed {
    fn pane_bounds(&mut self) -> Vec<gpui::Bounds<gpui::Pixels>> {
        let panes = self.tab().root.session_ids();
        let drawn = self.window.read_with(&self.cx, |workspace, cx| {
            let drawn = panes.iter().map(|id| {
                let pane = workspace.panes().read(cx).pane(*id).unwrap();
                pane.read(cx).drawn_bounds().unwrap()
            });
            drawn.collect()
        });
        drawn.unwrap()
    }

    fn move_holding(&mut self, to: gpui::Point<gpui::Pixels>) {
        self.cx
            .simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn pick_up(&mut self, tab: &str) {
        let at = self.center(tab);
        self.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        self.move_holding(at + gpui::point(px(6.0), px(0.0)));
    }

    fn release(&mut self, at: gpui::Point<gpui::Pixels>) {
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn focused_pane_on_cat(&mut self) -> DaemonSession {
        self.cx.executor().allow_parking();
        let session = DaemonSession::open();
        let pane = self.tab().focused_session_id;
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
                pane.update(cx, |pane, cx| session.show_in(pane, cx));
            })
            .unwrap();
        self.cx.run_until_parked();
        session
    }
}

#[test]
fn panes_left_after_others_close_still_fill_their_tab() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal; 3]);
    let panes = keyed.tab().root.session_ids();
    let before = keyed.pane_bounds();
    let right_edge = before.last().unwrap().right();

    for closed in &panes[..2] {
        keyed
            .cx
            .update(|_, cx| change(cx, |store| store.close_session(*closed)));
        keyed.cx.run_until_parked();
    }

    let left = keyed.pane_bounds();
    assert_eq!(left.len(), 2);
    assert_eq!(left[0].left(), before[0].left());
    assert!((left[1].right() - right_edge).abs() < px(0.5), "{left:?}");
    assert!((left[0].size.width - left[1].size.width).abs() < px(1.0));
}

#[test]
fn escape_puts_a_dragged_tab_back_with_the_bands_gone_and_never_reaches_the_program() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let session = keyed.focused_pane_on_cat();
    let before = keyed.strip();
    let group = keyed.groups().remove(0);

    keyed.pick_up("tab One");
    let past_two = keyed.center("tab Three");
    keyed.move_holding(past_two);
    assert_ne!(keyed.strip(), before);
    let over_panes = keyed.center(&format!("group-body {group}"));
    keyed.move_holding(over_panes);
    assert!(keyed.cx.debug_bounds("band Before").is_some());

    keyed.cx.simulate_keystrokes("escape");
    keyed.cx.run_until_parked();

    assert_eq!(keyed.strip(), before);
    assert_eq!(keyed.cx.debug_bounds("band Before"), None);
    keyed.move_holding(past_two);
    keyed.release(past_two);
    assert_eq!(keyed.strip(), before);
    keyed.cx.simulate_input("typed");
    assert!(!session.echoed_through("typed").contains("^["));
}

#[test]
fn escape_with_no_tab_held_reaches_the_program() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    let session = keyed.focused_pane_on_cat();

    keyed.pick_up("tab One");
    let home = keyed.center("tab One");
    keyed.release(home);
    keyed.click("tab Two");
    keyed.cx.simulate_keystrokes("escape");
    keyed.cx.simulate_input("typed");

    assert!(session.echoed_through("typed").contains("^[typed"));
}
