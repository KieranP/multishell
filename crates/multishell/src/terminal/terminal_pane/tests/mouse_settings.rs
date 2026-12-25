use gpui::{ClipboardItem, CursorHideMode, Div, Entity};
use multishell_terminal::config::{CopyOnSelect, RightClickAction};
use multishell_ui::autoscroll::AUTOSCROLL_INTERVAL;

use super::*;

const WORDS: &str = "first second";
const FIRST_WORD: u16 = 1;
const SECOND_WORD: u16 = 8;

fn rectangle_keys() -> Modifiers {
    Modifiers {
        alt: true,
        control: !cfg!(target_os = "macos"),
        ..Modifiers::none()
    }
}

fn pointer(pane: &mut PointedPane) -> String {
    let state = pane.pane.cx.read(|cx| cx.debug_state());
    let style = &state["windows"][0]["cursor_style"];
    style.as_str().unwrap_or_default().to_owned()
}

pub(super) fn configure(pane: &mut PointedPane, change: impl FnOnce(&mut TerminalSettings)) {
    pane.pane
        .window
        .update(&mut pane.pane.cx, |pane, _, _| {
            change(&mut pane.settings);
            let screen = pane.screen.as_mut().unwrap();
            screen.set_settings(&pane.settings, &pane.colors).unwrap();
        })
        .unwrap();
}

pub(super) fn selected(pane: &mut PointedPane) -> Option<String> {
    pane.pane
        .window
        .update(&mut pane.pane.cx, |pane, _, _| {
            pane.screen.as_ref().unwrap().selected_text()
        })
        .unwrap()
}

pub(super) fn right_click(pane: &mut PointedPane, column: u16) {
    let position = pane.cell(column);
    let none = Modifiers::none();
    pane.visual
        .simulate_mouse_down(position, MouseButton::Right, none);
    pane.visual
        .simulate_mouse_up(position, MouseButton::Right, none);
}

fn copy(pane: &PointedPane, text: &str) {
    let item = ClipboardItem::new_string(text.to_owned());
    pane.pane.cx.write_to_clipboard(item);
}

fn copied(pane: &PointedPane) -> Option<String> {
    pane.pane.cx.read_from_clipboard()?.text()
}

#[test]
fn the_pointer_over_a_pane_is_the_one_its_program_names() {
    let mut pane = PointedPane::printing(WORDS);
    pane.hover(FIRST_WORD, Modifiers::none());
    assert_eq!(pointer(&mut pane), "IBeam");

    pane.print("\x1b]22;pointer\x1b\\");
    assert_eq!(pointer(&mut pane), "PointingHand");

    pane.print("\x1b]22;ew-resize\x1b\\");
    assert_eq!(pointer(&mut pane), "ResizeLeftRight");
}

#[test]
fn a_program_holding_the_mouse_is_given_an_arrow_until_it_names_a_pointer() {
    let mut pane = PointedPane::printing(WORDS);
    pane.hover(FIRST_WORD, Modifiers::none());

    pane.print("\x1b[?1000h");
    assert_eq!(pointer(&mut pane), "Arrow");

    pane.print("\x1b]22;crosshair\x1b\\");
    assert_eq!(pointer(&mut pane), "Crosshair");

    pane.print("\x1b]22;\x1b\\\x1b[?1000l");
    assert_eq!(pointer(&mut pane), "IBeam");
}

#[test]
fn a_pointer_a_program_named_stays_over_a_link_while_it_holds_the_mouse() {
    let mut pane = PointedPane::printing(LINK_LINE);
    pane.print("\x1b[?1000h\x1b]22;crosshair\x1b\\");
    let link_key = pane.link_key();

    pane.hover(LINK_COLUMN, link_key);

    assert_eq!(pointer(&mut pane), "Crosshair");
}

#[test]
fn a_pointer_this_platform_has_no_cursor_for_leaves_the_one_before_it() {
    let mut pane = PointedPane::printing(WORDS);
    pane.hover(FIRST_WORD, Modifiers::none());
    pane.print("\x1b]22;crosshair\x1b\\");

    pane.print("\x1b]22;wait\x1b\\");

    assert_eq!(pointer(&mut pane), "Crosshair");
}

#[test]
fn the_keys_held_show_what_a_drag_would_select() {
    let mut pane = PointedPane::printing("\x1b]22;pointer\x1b\\");

    pane.hover(FIRST_WORD, Modifiers::shift());
    let with_shift = pointer(&mut pane);
    pane.hover(FIRST_WORD, rectangle_keys());
    let with_rectangle_keys = pointer(&mut pane);
    pane.hover(FIRST_WORD, Modifiers::none());

    assert_eq!(with_shift, "IBeam");
    assert_eq!(with_rectangle_keys, "Crosshair");
    assert_eq!(pointer(&mut pane), "PointingHand");
}

#[test]
fn a_drag_with_the_rectangle_keys_selects_a_block_of_columns() {
    let mut pane = PointedPane::printing("abcdef\r\nghijkl");
    let start = pane.cell(1);
    let below = pane.cell(3) + point(px(0.0), pane.row_height());

    pane.visual
        .simulate_mouse_down(start, MouseButton::Left, rectangle_keys());
    pane.visual
        .simulate_mouse_move(below, MouseButton::Left, rectangle_keys());

    let text = selected(&mut pane).unwrap_or_default();
    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(rows.len(), 2, "{text:?}");
    assert!(rows[0].starts_with('b') && rows[0].len() < 4, "{text:?}");
    assert!(rows[1].starts_with('h'), "{text:?}");
}

fn scrolls_on(pane: &mut PointedPane) -> bool {
    let before = first_row(pane);
    let executor = pane.pane.cx.executor();
    executor.advance_clock(AUTOSCROLL_INTERVAL * 3);
    pane.visual.run_until_parked();
    first_row(pane) != before
}

#[test]
fn a_drag_held_past_the_edge_stops_scrolling_once_its_pane_is_hidden_or_loses_the_keyboard() {
    let lines: String = (0..200).map(|line| format!("line {line}\r\n")).collect();
    let hide = |pane: &mut PointedPane| {
        pane.pane
            .window
            .update(&mut pane.pane.cx, |pane, _, cx| pane.set_visible(false, cx))
            .unwrap();
    };
    let lose_keyboard = |pane: &mut PointedPane| pane.visual.deactivate_window();
    for leave in [&hide as &dyn Fn(&mut PointedPane), &lose_keyboard] {
        let mut pane = PointedPane::printing(&lines);
        pane.focus();
        pane.press(1, Modifiers::none());
        let above = pane.cell(1) - point(px(0.0), pane.row_height() * 2.0);
        pane.visual
            .simulate_mouse_move(above, MouseButton::Left, Modifiers::none());
        assert!(scrolls_on(&mut pane));

        leave(&mut pane);
        pane.visual.run_until_parked();

        assert!(!scrolls_on(&mut pane));
    }
}

#[test]
fn typing_in_a_pane_hides_the_pointer_only_where_the_ghostty_file_says_so() {
    let mut pane = PointedPane::printing("");
    let elsewhere = pane.pane.cx.read(|cx| cx.cursor_hide_mode());
    pane.focus();
    let by_default = pane.pane.cx.read(|cx| cx.cursor_hide_mode());

    pane.visual.deactivate_window();
    let after = pane.pane.cx.read(|cx| cx.cursor_hide_mode());
    configure(&mut pane, |settings| {
        settings.mouse_hide_while_typing = true
    });
    pane.focus();

    assert_eq!((by_default, after), (CursorHideMode::Never, elsewhere));
    let configured = pane.pane.cx.read(|cx| cx.cursor_hide_mode());
    assert_eq!(configured, CursorHideMode::OnTyping);
}

#[test]
fn a_right_click_selects_the_word_under_it_and_keeps_a_selection_it_lands_on() {
    let mut pane = PointedPane::printing(WORDS);

    right_click(&mut pane, SECOND_WORD);
    let word = selected(&mut pane);
    pane.pane.press(KeybindAction::SelectAll);
    right_click(&mut pane, SECOND_WORD);

    assert_eq!(word.as_deref(), Some("second"));
    assert_eq!(selected(&mut pane).as_deref(), Some(WORDS));
}

#[test]
fn copying_clears_the_selection_only_where_the_user_says_so() {
    let mut pane = PointedPane::printing(WORDS);
    pane.pane.press(KeybindAction::SelectAll);
    let copy_action = || KeybindAction::CopyToClipboard;
    pane.pane.press(copy_action());
    assert!(selected(&mut pane).is_some());

    configure(&mut pane, |settings| {
        settings.selection_clear_on_copy = true
    });
    pane.pane.press(copy_action());

    assert_eq!(copied(&pane).as_deref(), Some(WORDS));
    assert_eq!(selected(&mut pane), None);
}

#[test]
fn a_word_a_right_click_selects_is_copied_where_selecting_copies() {
    let mut pane = PointedPane::printing(WORDS);
    configure(&mut pane, |settings| {
        settings.copy_on_select = CopyOnSelect::Clipboard;
    });

    right_click(&mut pane, FIRST_WORD);

    assert_eq!(copied(&pane).as_deref(), Some("first"));
}

#[test]
fn everything_selected_by_a_key_or_the_menu_is_copied_where_selecting_copies() {
    let copied_by = |copy_on_select, select_all: fn(&mut PointedPane)| {
        let mut pane = PointedPane::printing(WORDS);
        configure(&mut pane, |settings| {
            settings.copy_on_select = copy_on_select;
        });
        pane.focus();
        select_all(&mut pane);
        assert_eq!(selected(&mut pane).as_deref(), Some(WORDS));
        copied(&pane)
    };
    let ways: [fn(&mut PointedPane); 2] = [
        |pane| {
            pane.pane.press(KeybindAction::SelectAll);
        },
        |pane| pane.visual.dispatch_action(text_field::SelectAll),
    ];
    for select_all in ways {
        let copied_text = copied_by(CopyOnSelect::Clipboard, select_all);
        assert_eq!(copied_text.as_deref(), Some(WORDS));
        assert_eq!(copied_by(CopyOnSelect::None, select_all), None);
    }
}

#[test]
fn a_right_click_set_to_copy_takes_the_selection_and_clears_it() {
    let mut pane = PointedPane::printing(WORDS);
    copy(&pane, "before");
    configure(&mut pane, |settings| {
        settings.right_click_action = RightClickAction::Copy;
    });

    right_click(&mut pane, FIRST_WORD);
    let with_nothing_selected = copied(&pane);
    pane.pane.press(KeybindAction::SelectAll);
    right_click(&mut pane, FIRST_WORD);

    assert_eq!(with_nothing_selected.as_deref(), Some("before"));
    assert_eq!(copied(&pane).as_deref(), Some(WORDS));
    assert_eq!(selected(&mut pane), None);
}

#[test]
fn a_right_click_set_to_copy_or_paste_pastes_once_nothing_is_selected() {
    let mut pane = PointedPane::printing("");
    let session = DaemonSession::opened_in(&mut pane.pane);
    pane.print(WORDS);
    configure(&mut pane, |settings| {
        settings.right_click_action = RightClickAction::CopyOrPaste;
    });
    pane.pane.press(KeybindAction::SelectAll);

    right_click(&mut pane, FIRST_WORD);
    assert_eq!(copied(&pane).as_deref(), Some(WORDS));
    copy(&pane, "pasted end");
    right_click(&mut pane, FIRST_WORD);

    let heard = session.echoed_through("end");
    assert!(heard.contains("pasted end"), "{heard}");
    assert!(!heard.contains("first"), "{heard}");
}

#[test]
fn a_right_click_set_to_be_ignored_leaves_the_selection() {
    let mut pane = PointedPane::printing(WORDS);
    configure(&mut pane, |settings| {
        settings.right_click_action = RightClickAction::Ignore;
    });

    right_click(&mut pane, FIRST_WORD);

    assert_eq!(selected(&mut pane), None);
}

struct TwoPanes(Vec<Entity<TerminalPane>>);

impl Render for TwoPanes {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let halves = self.0.iter().map(|pane| half().child(pane.clone()));
        div().size_full().flex().children(halves)
    }
}

fn half() -> Div {
    div().w(gpui::relative(0.5)).h_full()
}

struct SplitPanes {
    pane: DrawnPane,
    visual: VisualTestContext,
    window: WindowHandle<TwoPanes>,
    panes: Vec<Entity<TerminalPane>>,
}

impl SplitPanes {
    fn with(config: &str) -> SplitPanes {
        let mut pane = DrawnPane::new(config, (None, 13.0));
        let window = pane.cx.add_window(|window, cx| {
            let opened = (0..2).map(|_| {
                cx.new(|cx| {
                    let home = ShellHome::default();
                    TerminalPane::new(PaneId::new(), home, RunFirst::Nothing, None, window, cx)
                })
            });
            TwoPanes(opened.collect())
        });
        let panes = window
            .update(&mut pane.cx, |split, window, cx| {
                window.activate_window();
                for pane in &split.0 {
                    pane.update(cx, |pane, cx| pane.print_for_test(WORDS, cx));
                }
                window.focus(&split.0[0].read(cx).focus_handle.clone(), cx);
                split.0.clone()
            })
            .unwrap();
        let visual = VisualTestContext::from_window(window.into(), &pane.cx);
        visual.run_until_parked();
        SplitPanes {
            pane,
            visual,
            window,
            panes,
        }
    }

    fn take_off_window(&mut self) {
        self.window
            .update(&mut self.pane.cx, |split, _, cx| {
                split.0.clear();
                cx.notify();
            })
            .unwrap();
        self.visual.run_until_parked();
        let releases_dropped_panes = |_: &mut App| {};
        self.pane.cx.update(releases_dropped_panes);
    }

    fn hover_second(&mut self, button: Option<MouseButton>) {
        let bounds = self
            .pane
            .cx
            .read(|cx| self.panes[1].read(cx).drawn_bounds());
        let middle = bounds.unwrap().center();
        self.visual
            .simulate_mouse_move(middle, button, Modifiers::none());
    }

    fn focused(&mut self) -> Vec<bool> {
        let panes = self.panes.clone();
        self.visual.update(|window, cx| {
            let handles = panes.iter().map(|pane| pane.focus_handle(cx));
            handles.map(|handle| handle.is_focused(window)).collect()
        })
    }
}

#[test]
fn the_keyboard_follows_the_mouse_to_another_pane_only_where_the_ghostty_file_says_so() {
    for (config, expected) in [
        ("focus-follows-mouse = true", [false, true]),
        ("", [true, false]),
    ] {
        let mut split = SplitPanes::with(config);
        split.hover_second(None);
        assert_eq!(split.focused(), expected, "{config}");
    }
}

#[test]
fn the_keyboard_stays_put_in_a_window_behind_or_during_a_drag() {
    let mut split = SplitPanes::with("focus-follows-mouse = true");
    split.hover_second(Some(MouseButton::Left));
    assert_eq!(split.focused(), [true, false]);

    split.visual.deactivate_window();
    split.hover_second(None);

    assert_eq!(split.focused(), [true, false]);
}

#[test]
fn the_mouse_takes_the_keyboard_from_no_text_field() {
    let mut split = SplitPanes::with("focus-follows-mouse = true");
    let first = split.panes[0].clone();
    split.visual.update(|window, cx| {
        first.update(cx, |pane, cx| pane.open_find(window, cx));
    });
    split.visual.run_until_parked();
    let is_typing_in_find = |split: &mut SplitPanes| {
        let first = split.panes[0].clone();
        split.visual.update(|window, cx| {
            first.update(cx, |pane, cx| pane.is_find_field_focused(window, cx))
        })
    };
    assert!(is_typing_in_find(&mut split));

    split.hover_second(None);

    assert!(is_typing_in_find(&mut split));
}

#[test]
fn the_pointer_setting_holds_as_the_keyboard_moves_between_panes_either_way() {
    let mut split = SplitPanes::with("");
    let modes = [1, 0].map(|index| {
        let handle = split.panes[index].clone();
        split.visual.update(|window, cx| {
            let handle = handle.focus_handle(cx);
            window.focus(&handle, cx);
        });
        split.visual.run_until_parked();
        split.pane.cx.read(|cx| cx.cursor_hide_mode())
    });

    assert_eq!(modes, [CursorHideMode::Never; 2]);
}

#[test]
fn a_pane_closed_with_the_keyboard_leaves_the_pointer_to_the_app() {
    let mut split = SplitPanes::with("");
    let hide_mode = |split: &SplitPanes| split.pane.cx.read(|cx| cx.cursor_hide_mode());
    let in_a_pane = hide_mode(&split);

    split.panes.clear();
    split.take_off_window();

    assert_eq!(in_a_pane, CursorHideMode::Never);
    assert_eq!(hide_mode(&split), CursorHideMode::default());
}

#[test]
fn a_pane_taken_off_the_window_with_the_keyboard_leaves_the_pointer_to_the_app() {
    let mut split = SplitPanes::with("");

    split.take_off_window();

    let hide_mode = split.pane.cx.read(|cx| cx.cursor_hide_mode());
    assert_eq!(hide_mode, CursorHideMode::default());
    assert_eq!(split.panes.len(), 2);
}
