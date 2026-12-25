use super::*;

const HOLD: &str = "\x1b[?2026h";
const CLEAR: &str = "\x1b[2J\x1b[H";
const PROMPT: &str = "\x1b]133;A;cl=line\x07~ $ \x1b]133;B\x07";
const MOMENT: Duration = Duration::from_millis(1);

fn wait(pane: &mut PointedPane, time: Duration) {
    pane.pane.cx.executor().advance_clock(time);
    pane.visual.run_until_parked();
}

fn narrow(pane: &mut PointedPane) {
    pane.visual
        .simulate_resize(gpui::size(px(400.0), px(300.0)));
    pane.visual.run_until_parked();
}

#[test]
fn a_program_that_never_lets_go_of_its_output_has_it_drawn_after_a_second() {
    let mut pane = PointedPane::printing("finished");
    pane.print(&format!("{HOLD}{CLEAR}unfinished"));
    assert_eq!(first_row(&mut pane), "finished");
    wait(&mut pane, Duration::from_millis(999));
    pane.print("...");
    assert_eq!(first_row(&mut pane), "finished");

    wait(&mut pane, MOMENT);

    assert_eq!(first_row(&mut pane), "unfinished...");
}

#[test]
fn resizing_a_pane_does_not_put_off_the_end_of_a_hold() {
    let mut pane = PointedPane::printing("finished");
    pane.print(&format!("{HOLD}{CLEAR}unfinished"));
    wait(&mut pane, Duration::from_millis(600));
    narrow(&mut pane);
    assert_eq!(first_row(&mut pane), "finished");

    wait(&mut pane, Duration::from_millis(400));

    assert_eq!(first_row(&mut pane), "unfinished");
}

#[test]
fn each_hold_has_a_second_of_its_own() {
    let mut pane = PointedPane::printing("one");
    pane.print(&format!("{HOLD}{CLEAR}"));
    wait(&mut pane, Duration::from_millis(900));
    pane.print(&format!("two\x1b[?2026l{HOLD}{CLEAR}three"));

    wait(&mut pane, Duration::from_millis(900));
    assert_eq!(first_row(&mut pane), "two");
    wait(&mut pane, Duration::from_millis(100));
    assert_eq!(first_row(&mut pane), "three");
}

#[test]
fn a_shell_that_never_draws_its_prompt_again_has_it_shown_erased_after_half_a_second() {
    let mut pane = PointedPane::printing(PROMPT);
    narrow(&mut pane);
    wait(&mut pane, Duration::from_millis(499));
    assert_eq!(first_row(&mut pane), "~ $");

    wait(&mut pane, MOMENT);

    assert_eq!(first_row(&mut pane), "");
}

#[test]
fn a_prompt_drawn_again_is_shown_at_once_and_so_is_a_command_run_from_an_erased_one() {
    let mut pane = PointedPane::printing(&format!("{PROMPT}ls -a"));
    narrow(&mut pane);
    pane.print("\r\x1b[J\x1b]133;A;cl=line\x07% ");
    assert_eq!(first_row(&mut pane), "~ $ ls -a");
    pane.print("\x1b]133;B\x07ls");
    assert_eq!(first_row(&mut pane), "~ $ ls -a");
    pane.print(" -a");
    assert_eq!(first_row(&mut pane), "% ls -a");

    let mut pane = PointedPane::printing(&format!("{PROMPT}ls -a"));
    narrow(&mut pane);
    pane.print("\x1b]133;C\x07\r\nfile");
    assert_eq!(first_row(&mut pane), "");
}

#[test]
fn a_drag_whose_every_resize_erases_the_prompt_holds_the_frame_no_longer_than_one() {
    let mut pane = PointedPane::printing(PROMPT);
    for width in [700.0, 650.0, 600.0, 550.0, 500.0] {
        pane.visual
            .simulate_resize(gpui::size(px(width), px(300.0)));
        pane.visual.run_until_parked();
        pane.print("\r\x1b[J\x1b]133;A;cl=line\x07%");
        assert_eq!(first_row(&mut pane), "~ $");
        wait(&mut pane, Duration::from_millis(100));
    }

    assert_eq!(first_row(&mut pane), "%");
}

#[test]
fn a_shell_that_draws_less_of_the_command_than_before_is_waited_for_only_briefly() {
    let mut pane = PointedPane::printing(&format!("{PROMPT}ls -a"));
    narrow(&mut pane);
    pane.print(&format!("\r\x1b[J{PROMPT}ls"));
    assert_eq!(first_row(&mut pane), "~ $ ls -a");

    wait(&mut pane, Duration::from_millis(50));

    assert_eq!(first_row(&mut pane), "~ $ ls");
}

/// A pane beside another, whose cells one drawn too wide would run over.
struct SplitWindow {
    pane: gpui::Entity<TerminalPane>,
    pane_width: Pixels,
}

impl Render for SplitWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(self.pane_width).h_full().child(self.pane.clone())
    }
}

#[test]
fn a_held_frame_wider_than_its_pane_is_cut_at_the_panes_edge() {
    let mut drawn = DrawnPane::new("", (None, 13.0));
    let window = drawn.cx.add_window(|window, cx| SplitWindow {
        pane: cx.new(|cx| pane_of_its_own(window, cx)),
        pane_width: px(800.0),
    });
    let mut visual = VisualTestContext::from_window(window.into(), &drawn.cx);
    let rightmost_drawn = |visual: &mut VisualTestContext| {
        visual.run_until_parked();
        visual.update(|window, _| {
            let scale = window.scale_factor();
            let quads = window.painted_quads().into_iter();
            let shown = quads.map(|quad| quad.bounds.intersect(&quad.content_mask.bounds));
            let right_edges = shown.map(|bounds| bounds.right().0 / scale);
            right_edges.fold(0.0, f32::max)
        })
    };
    let print = |drawn: &mut DrawnPane, output: &str| {
        window
            .update(&mut drawn.cx, |split, _, cx| {
                split
                    .pane
                    .update(cx, |pane, cx| pane.print_for_test(output, cx));
            })
            .unwrap();
    };
    print(&mut drawn, "");
    visual.run_until_parked();
    print(&mut drawn, &format!("\x1b[?25l\x1b[41m{CLEAR}{HOLD}"));
    let before = rightmost_drawn(&mut visual);

    window
        .update(&mut drawn.cx, |split, _, cx| {
            split.pane_width = px(300.0);
            cx.notify();
        })
        .unwrap();
    let after = rightmost_drawn(&mut visual);

    assert!(before > 400.0 && after <= 300.0, "{before} {after}");
}
