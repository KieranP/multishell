use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_terminal::grid_geometry::{GridCell, GridPoint};
use multishell_ui::components::text_field;
use multishell_ui::theme::InterfaceSection;

use super::*;
use crate::find::{self, FindBarReport};
use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;

#[test]
fn the_edit_menus_select_all_and_copy_take_the_panes_text() {
    let mut finding = FindingPane::printing("built in 3 s");
    finding.visual.dispatch_action(text_field::SelectAll);
    finding.visual.dispatch_action(text_field::Copy);
    let copied = finding.visual.read_from_clipboard().unwrap().text();
    assert!(copied.unwrap().contains("built in 3 s"));
}

struct FindingPane {
    pane: DrawnPane,
    visual: VisualTestContext,
}

impl FindingPane {
    fn printing(output: &str) -> FindingPane {
        let mut pane = DrawnPane::new("", (None, 13.0));
        pane.cx.update(|cx| {
            let bind = multishell_ui::key_binding::bind_keys_in;
            let finds = find::shortcuts(&ShortcutOverrides::on(ShortcutPlatform::Mac));
            multishell_ui::key_binding::bind_keys_in(FIND_KEY_CONTEXT, finds, cx);
            bind(text_field::KEY_CONTEXT, text_field::shortcuts(), cx);
            bind(FIND_FIELD_KEY_CONTEXT, find::field_shortcuts(), cx);
        });
        pane.window
            .update(&mut pane.cx, |pane, window, cx| {
                pane.find.slice = Duration::MAX;
                pane.print_for_test(output, cx);
                window.focus(&pane.focus_handle, cx);
            })
            .unwrap();
        pane.cx.run_until_parked();
        let visual = VisualTestContext::from_window(pane.window.into(), &pane.cx);
        FindingPane { pane, visual }
    }

    fn update<R>(
        &mut self,
        act: impl FnOnce(&mut TerminalPane, &mut Window, &mut Context<TerminalPane>) -> R,
    ) -> R {
        let updated = self.pane.window.update(&mut self.pane.cx, act).unwrap();
        self.pane.cx.run_until_parked();
        updated
    }

    fn select_all(&mut self) {
        self.update(|pane, _, _| pane.screen.as_mut().unwrap().select_all());
    }

    fn bar(&mut self) -> Option<(String, Option<usize>, Option<usize>)> {
        self.update(|pane, _, _| pane.find_bar_report()).map(
            |FindBarReport {
                 text,
                 total,
                 selected,
             }| (text, total, selected),
        )
    }

    fn has_keyboard(&mut self) -> bool {
        self.update(|pane, window, _| pane.focus_handle.is_focused(window))
    }
}

fn bar_of(
    text: &str,
    total: usize,
    selected: Option<usize>,
) -> Option<(String, Option<usize>, Option<usize>)> {
    Some((text.to_owned(), Some(total), selected))
}

#[test]
fn the_find_keys_open_step_and_close_the_bar_and_its_text_is_kept() {
    let mut pane = FindingPane::printing("one two\r\nOne\r\none");

    pane.visual.simulate_keystrokes("cmd-f");
    assert!(!pane.has_keyboard());
    pane.visual.simulate_input("one");
    assert_eq!(pane.bar(), bar_of("one", 3, None));

    pane.visual.simulate_keystrokes("enter");
    assert_eq!(pane.bar(), bar_of("one", 3, Some(0)));
    pane.visual.simulate_keystrokes("shift-enter");
    assert_eq!(pane.bar(), bar_of("one", 3, Some(1)));
    pane.visual.simulate_keystrokes("cmd-g");
    assert_eq!(pane.bar(), bar_of("one", 3, Some(0)));

    pane.visual.simulate_keystrokes("escape");
    assert_eq!(pane.bar(), None);
    assert!(pane.has_keyboard());

    pane.visual.simulate_keystrokes("cmd-f");
    assert_eq!(pane.bar(), bar_of("one", 3, None));
    pane.visual.simulate_input("two");
    assert_eq!(pane.bar(), bar_of("two", 1, None));
    pane.visual.simulate_keystrokes("alt-cmd-f");
    assert_eq!(pane.bar(), None);
    assert!(pane.has_keyboard());
}

#[test]
fn find_asked_again_from_the_pane_selects_the_bars_text() {
    let mut pane = FindingPane::printing("one two");
    pane.visual.simulate_keystrokes("cmd-f");
    pane.visual.simulate_input("one");
    pane.update(|pane, window, cx| window.focus(&pane.focus_handle, cx));

    pane.visual.simulate_keystrokes("cmd-f");
    pane.visual.simulate_input("two");

    assert_eq!(pane.bar(), bar_of("two", 1, None));
}

#[test]
fn text_typed_in_the_bar_never_reaches_the_shell() {
    let mut pane = FindingPane::printing("");
    let session = DaemonSession::opened_in(&mut pane.pane);

    pane.visual.simulate_keystrokes("cmd-f");
    pane.visual.simulate_input("zq");
    pane.visual
        .simulate_keystrokes("left backspace enter escape");
    pane.visual.simulate_input("end");

    let echoed = session.echoed_through("end");
    assert!(!echoed.contains(['z', 'q']), "{echoed:?}");
}

#[test]
fn find_takes_the_panes_selection_once() {
    let mut pane = FindingPane::printing("marker");
    pane.select_all();

    pane.visual.simulate_keystrokes("cmd-f");
    assert_eq!(pane.bar(), bar_of("marker", 1, None));
    pane.visual.simulate_keystrokes("cmd-a");
    pane.visual.simulate_input("mark");
    pane.visual.simulate_keystrokes("cmd-f");
    assert_eq!(pane.bar(), bar_of("mark", 1, None));
    pane.visual.simulate_keystrokes("escape cmd-f");

    assert_eq!(pane.bar(), bar_of("mark", 1, None));
}

#[test]
fn find_takes_an_indented_lines_text_without_its_indentation() {
    let mut pane = FindingPane::printing("    error: foo\r\nerror: foo");
    let first_cell = GridPoint {
        cell: GridCell { column: 0, row: 0 },
        x: 0.0,
        y: 0.0,
    };
    pane.update(|pane, _, _| {
        for _ in 0..3 {
            let screen = pane.screen.as_mut().unwrap();
            screen.selection_press(first_cell, false);
        }
    });

    pane.visual.simulate_keystrokes("cmd-f");

    assert_eq!(pane.bar(), bar_of("error: foo", 2, None));
}

#[test]
fn find_takes_the_panes_selection_with_the_keyboard_elsewhere() {
    let mut pane = FindingPane::printing("marker");
    pane.select_all();

    pane.update(|pane, window, cx| {
        window.blur(cx);
        pane.open_find(window, cx);
    });

    assert_eq!(pane.bar(), bar_of("marker", 1, None));
}

#[test]
fn a_helpers_find_moves_no_keyboard_unless_it_closes_the_field_that_has_it() {
    let mut pane = FindingPane::printing("one one");

    pane.update(|pane, window, cx| pane.show_find_text("one", window, cx));
    assert_eq!(pane.bar(), bar_of("one", 2, None));
    assert!(pane.has_keyboard());
    pane.update(|pane, window, cx| pane.close_find_where_it_is(window, cx));
    assert_eq!(pane.bar(), None);

    pane.visual.simulate_keystrokes("cmd-f");
    assert!(!pane.has_keyboard());
    pane.update(|pane, window, cx| pane.close_find_where_it_is(window, cx));
    assert!(pane.has_keyboard());
}

#[test]
fn a_bar_left_up_counts_what_is_printed_and_the_screen_a_reconnect_brings() {
    let mut pane = FindingPane::printing("one");
    pane.update(|pane, window, cx| pane.show_find_text("one", window, cx));

    pane.update(|pane, _, cx| {
        pane.apply(vec![SessionUpdate::Output(b" one".to_vec())], cx);
    });
    assert_eq!(pane.bar(), bar_of("one", 2, None));

    pane.update(|pane, _, cx| pane.print_for_test("one one one", cx));
    assert_eq!(pane.bar(), bar_of("one", 3, None));
}

#[test]
fn matches_are_numbered_down_the_scrollback() {
    let mut pane = FindingPane::printing("one\r\none\r\none");
    let label =
        |pane: &mut FindingPane| pane.update(|pane, _, _| pane.find_count().map(|it| it.label()));

    pane.visual.simulate_keystrokes("cmd-f");
    assert_eq!(label(&mut pane), None);
    pane.visual.simulate_input("one");
    assert_eq!(label(&mut pane).as_deref(), Some("-/3"));
    pane.visual.simulate_keystrokes("enter");
    assert_eq!(label(&mut pane).as_deref(), Some("3/3"));
    pane.visual.simulate_keystrokes("enter");

    assert_eq!(label(&mut pane).as_deref(), Some("1/3"));
}

#[test]
fn a_search_too_long_for_one_slice_ends_at_the_whole_count() {
    let mut pane = FindingPane::printing("");
    let lines = 2_000;
    let output = "marker\r\n".repeat(lines);
    pane.update(|pane, window, cx| {
        pane.find.slice = std::time::Duration::ZERO;
        pane.print_for_test(&output, cx);
        pane.show_find_text("marker", window, cx);
    });

    let mut turns = 0;
    while pane.update(|pane, _, _| pane.is_searching()) {
        let executor = pane.pane.cx.executor();
        executor.advance_clock(std::time::Duration::from_millis(5));
        pane.pane.cx.run_until_parked();
        turns += 1;
        assert!(turns < 100_000);
    }

    assert!(turns > 0);
    assert_eq!(pane.bar(), bar_of("marker", lines, None));
}

#[test]
fn an_open_find_field_takes_a_theme_chosen_over_it() {
    let mut pane = FindingPane::printing("one");
    pane.update(|pane, window, cx| {
        pane.show_find_text("absent", window, cx);
        pane.open_find(window, cx);
    });

    assert_focused_field_takes_a_chosen_theme(InterfaceSection::FindBar, &mut pane.visual);
}
