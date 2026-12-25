use gpui::ScrollEvent;
use multishell_platform::composited_rectangles_for_test;
use multishell_ui::cursor_blink::BLINK_INTERVAL;

use super::*;

const STEADY_BLOCK: &str = "\x1b[2 q";
const BLINKING_BLOCK: &str = "\x1b[1 q";
const BLINKING_BAR: &str = "\x1b[5 q";
const PROGRAM_TAKES_THE_MOUSE: &str = "\x1b[?1000h";

impl PointedPane {
    fn redraws_as(&mut self, act: impl FnOnce(&mut PointedPane)) -> usize {
        let pane = self.pane.window.root(&mut self.pane.cx).unwrap();
        let (sender, redraws) = std::sync::mpsc::channel();
        let _observed = self
            .pane
            .cx
            .update(|cx| cx.observe(&pane, move |_, _| sender.send(()).unwrap()));
        act(self);
        self.visual.run_until_parked();
        redraws.try_iter().count()
    }

    fn turn_wheel(&mut self, points: f32) {
        let event = ScrollEvent {
            position: self.cell(1),
            delta: ScrollDelta::Pixels(point(px(0.0), px(points))),
            ..ScrollEvent::default()
        };
        self.visual.simulate_event(event);
    }

    fn update<Answer>(
        &mut self,
        update: impl FnOnce(&mut TerminalPane, &mut Context<TerminalPane>) -> Answer,
    ) -> Answer {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, cx| update(pane, cx))
            .unwrap()
    }

    /// Whether the one the compositor has shows.
    fn composited_cursor(&mut self) -> Option<bool> {
        let cursors = self.pane.cx.update(|cx| composited_rectangles_for_test(cx));
        assert!(cursors.len() < 2);
        cursors.first().map(|(_, is_shown)| *is_shown)
    }

    fn waits_to_blink(&mut self) -> bool {
        self.update(|pane, _| pane.blink_timer.is_some())
    }
}

fn pass_a_blink(pane: &mut PointedPane) {
    pane.pane.cx.executor().advance_clock(BLINK_INTERVAL);
}

#[test]
fn a_password_prompt_that_goes_with_no_output_after_it_is_redrawn_once() {
    let mut pane = PointedPane::printing("Password:");
    pane.update(|pane, cx| pane.set_at_password_prompt(true, cx));

    let end = |pane: &mut PointedPane| {
        pane.update(|pane, cx| pane.set_at_password_prompt(false, cx));
    };

    assert_eq!(pane.redraws_as(end), 1);
    assert_eq!(pane.redraws_as(end), 0);
}

#[test]
fn a_turn_of_the_wheel_too_small_for_a_row_redraws_nothing() {
    let lines: String = (0..40).map(|line| format!("{line}\r\n")).collect();
    let mut pane = PointedPane::printing(&lines);

    assert_eq!(pane.redraws_as(|pane| pane.turn_wheel(0.5)), 0);
    assert_ne!(pane.redraws_as(|pane| pane.turn_wheel(60.0)), 0);
}

#[test]
fn a_small_turn_of_the_wheel_over_a_program_with_the_mouse_redraws_only_to_clear_a_selection() {
    let mut pane = PointedPane::printing("text");
    pane.print(PROGRAM_TAKES_THE_MOUSE);
    pane.pane.press(KeybindAction::SelectAll);

    assert_ne!(pane.redraws_as(|pane| pane.turn_wheel(0.5)), 0);
    assert_eq!(pane.redraws_as(|pane| pane.turn_wheel(0.5)), 0);
}

#[test]
fn a_blinking_cursor_over_an_empty_cell_is_drawn_no_more_once_it_has_gone_dark() {
    let mut pane = PointedPane::printing("text");
    pane.focus();
    assert_eq!(pane.composited_cursor(), None);

    assert_ne!(pane.redraws_as(pass_a_blink), 0);
    assert_eq!(pane.composited_cursor(), Some(false));
    for is_lit in [true, false, true] {
        assert_eq!(pane.redraws_as(pass_a_blink), 0);
        assert_eq!(pane.composited_cursor(), Some(is_lit));
    }
}

#[test]
fn a_block_over_the_half_of_an_icon_from_the_cell_before_is_left_to_the_pane() {
    let shows_composited = |style: &str| {
        let mut pane = PointedPane::printing(&format!("{style}\u{f07b}"));
        pane.focus();
        pass_a_blink(&mut pane);
        pane.composited_cursor().is_some()
    };

    assert!(!shows_composited(BLINKING_BLOCK));
    assert!(shows_composited(BLINKING_BAR));
}

#[test]
fn typing_takes_the_cursor_back_from_the_compositor_and_leaves_none_behind() {
    let mut pane = PointedPane::printing("text");
    pane.focus();
    pass_a_blink(&mut pane);
    assert_eq!(pane.composited_cursor(), Some(false));

    pane.print("s");
    pane.visual.run_until_parked();

    assert_eq!(pane.composited_cursor(), None);
}

#[test]
fn output_that_leaves_the_cursor_where_it_is_lights_it_with_the_compositor() {
    let mut pane = PointedPane::printing("text");
    pane.focus();
    pass_a_blink(&mut pane);

    pane.print("\x1b[s\x1b[5Hline\x1b[u");
    pane.visual.run_until_parked();

    assert_eq!(pane.composited_cursor(), Some(true));
}

#[test]
fn a_pane_that_loses_the_keyboard_takes_its_cursor_back() {
    let mut pane = PointedPane::printing("text");
    pane.focus();
    pass_a_blink(&mut pane);
    pane.visual.deactivate_window();
    pane.visual.run_until_parked();

    assert_eq!(pane.composited_cursor(), None);
}

#[test]
fn a_pane_no_longer_drawn_leaves_no_cursor_with_the_compositor() {
    let mut pane = PointedPane::printing("text");
    pane.focus();
    pass_a_blink(&mut pane);
    assert_eq!(pane.composited_cursor(), Some(false));

    let _kept = pane.pane.window.root(&mut pane.pane.cx).unwrap();
    pane.visual
        .update(|window, cx| window.replace_root(cx, |_, _| gpui::Empty));
    pane.visual.update(|_, _| {});

    assert_eq!(pane.composited_cursor(), None);
}

#[test]
fn a_pane_with_no_screen_left_leaves_no_cursor_with_the_compositor() {
    let mut pane = PointedPane::printing("text");
    pane.focus();
    pass_a_blink(&mut pane);
    pane.update(|pane, cx| {
        pane.screen = None;
        cx.notify();
    });
    pane.visual.run_until_parked();

    assert_eq!(pane.composited_cursor(), None);
}

#[test]
fn a_blinking_cursor_over_a_character_is_redrawn_at_each_change_while_the_pane_has_the_keyboard() {
    let mut pane = PointedPane::printing("text\x1b[D");
    pane.focus();

    for _ in 0..3 {
        assert_ne!(pane.redraws_as(pass_a_blink), 0);
    }
    pane.visual.deactivate_window();
    pane.visual.run_until_parked();

    assert_eq!(pane.redraws_as(pass_a_blink), 0);
}

#[test]
fn a_change_of_the_cursor_put_off_by_output_redraws_nothing_until_it_comes() {
    let half = BLINK_INTERVAL / 2;
    let mut pane = PointedPane::printing("text");
    pane.focus();
    pane.pane.cx.executor().advance_clock(half);
    pane.update(|pane, cx| pane.blink.relight(cx.background_executor().now()));

    let mut pass_half = || pane.redraws_as(|pane| pane.pane.cx.executor().advance_clock(half));

    assert_eq!(pass_half(), 0);
    assert_ne!(pass_half(), 0);
}

#[test]
fn a_cursor_that_does_not_blink_sets_no_timer_until_a_program_makes_it() {
    let mut pane = PointedPane::printing(STEADY_BLOCK);
    pane.focus();
    let while_steady = pane.waits_to_blink();

    pane.print(BLINKING_BLOCK);
    let once_blinking = pane.waits_to_blink();
    pane.print("\x1b[?25l");
    let while_hidden = pane.waits_to_blink();
    pane.print("\x1b[?25h");

    assert_eq!(
        (while_steady, once_blinking, while_hidden),
        (false, true, false)
    );
    assert!(pane.waits_to_blink());
}
