use std::time::Duration;

use gpui::{Modifiers, Pixels, point};

use multishell_platform::turn_keyboard_navigation_on_for_test;
use multishell_ui::components::kept_drawing::bands_drawn_for_test;

use super::window_keybinds::Keyed;
use super::*;
use crate::tabs::strip_button_hover_inset;

const LONG_FILE: &str = "src/a-file-with-a-long-name.rs";

fn numbered(count: usize) -> Vec<String> {
    (0..count).map(|number| format!("Tab {number}")).collect()
}

impl Keyed {
    fn over_numbered_tabs(count: usize) -> Keyed {
        let names = numbered(count);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        Keyed::over_named_tabs(&names)
    }

    fn let_pass(&mut self, milliseconds: u64) {
        self.cx
            .executor()
            .advance_clock(Duration::from_millis(milliseconds));
        self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
    }

    fn left_of(&mut self, tab: &str) -> Pixels {
        self.bounds(tab).left()
    }

    fn is_button_lit(&mut self, selector: &str) -> bool {
        let fill = self.color(InterfaceColorKey::Fill, InterfaceSection::TabBar);
        let inset = self.cx.read(|cx| {
            let metrics = cx.global::<Appearance>().metrics;
            strip_button_hover_inset(metrics)
        });
        let square = self.bounds(selector).inset(px(inset));
        self.is_filled(square, fill)
    }

    fn rest_pointer_on(&mut self, selector: &str) {
        let at = self.center(selector);
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn turn_wheel_over_the_strip(&mut self, sideways: f32, down: f32) {
        let position = self.center("tab-strip-arrow Leading") + point(px(60.0), px(0.0));
        self.cx.simulate_event(gpui::ScrollEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(point(px(sideways), px(down))),
            ..Default::default()
        });
        self.cx.run_until_parked();
    }

    fn is_shown_tab_in_the_middle(&mut self, tab: &str) -> bool {
        let start = self.bounds("tab-strip-arrow Leading").right();
        let end = self.bounds("tab-strip-arrow Trailing").left();
        (self.center(tab).x - (start + end) / 2.0).abs() < px(1.0)
    }
}

#[test]
fn a_split_button_lights_under_the_pointer_and_its_click_puts_it_out() {
    let mut keyed = Keyed::over_named_tabs(&["One"]);
    let group = keyed.groups().remove(0);
    for button in ["split-right", "split-down"] {
        let button = format!("{button} {group}");
        assert!(!keyed.is_button_lit(&button));

        keyed.rest_pointer_on(&button);
        assert!(keyed.is_button_lit(&button), "{button}");

        keyed.click(&button);
        assert!(!keyed.is_button_lit(&button), "{button}");
    }
}

#[test]
fn a_split_button_with_no_pane_to_split_never_lights() {
    let mut keyed = Keyed::over(|store| {
        let tab = store.open_file_tab("src/main.rs", &WorktreeId::new(REPOSITORY));
        assert!(tab.is_some());
    });
    let group = keyed.groups().remove(0);
    let button = format!("split-right {group}");

    keyed.rest_pointer_on(&button);

    assert!(!keyed.is_button_lit(&button));
}

#[test]
fn an_arrow_glides_the_strip_and_a_wheel_turn_takes_it_over() {
    let mut keyed = Keyed::over_numbered_tabs(20);
    let start = keyed.left_of("tab Tab 10");

    keyed.click("tab-strip-arrow Leading");
    assert_eq!(keyed.left_of("tab Tab 10"), start);
    keyed.let_pass(80);
    let midway = keyed.left_of("tab Tab 10");
    assert!(midway > start);
    keyed.let_pass(200);
    let end = keyed.left_of("tab Tab 10");
    assert!(end > midway);

    keyed.click("tab-strip-arrow Leading");
    keyed.let_pass(80);
    keyed.turn_wheel_over_the_strip(-30.0, 0.0);
    let turned = keyed.left_of("tab Tab 10");
    keyed.let_pass(200);
    assert_eq!(keyed.left_of("tab Tab 10"), turned);
}

#[test]
fn a_wheel_turn_moves_the_strip_as_far_as_the_larger_of_its_two_ways() {
    let mut keyed = Keyed::over_numbered_tabs(20);

    let mut moved = Vec::new();
    for (sideways, down) in [(0.0, 40.0), (-3.0, 40.0), (3.0, 40.0), (40.0, -3.0)] {
        let before = keyed.left_of("tab Tab 10");
        keyed.turn_wheel_over_the_strip(sideways, down);
        moved.push(f32::from(keyed.left_of("tab Tab 10") - before));
    }

    assert_eq!(moved, [40.0; 4]);
}

#[test]
fn a_tab_shown_from_the_keyboard_glides_to_the_middle_and_one_shown_at_first_is_there_at_once() {
    let mut keyed = Keyed::over_numbered_tabs(20);
    assert!(keyed.cx.debug_bounds("tab-strip-arrow Trailing").is_none());
    keyed.cx.simulate_resize(gpui::size(px(900.0), px(800.0)));
    keyed.cx.run_until_parked();

    keyed.press("goto_tab:6");
    let start = keyed.left_of("tab Tab 5");
    keyed.let_pass(80);
    let midway = keyed.left_of("tab Tab 5");
    assert!(midway > start);
    keyed.let_pass(200);

    assert!(keyed.left_of("tab Tab 5") > midway);
    assert!(keyed.is_shown_tab_in_the_middle("tab Tab 5"));
}

#[test]
fn a_strip_narrowed_until_it_scrolls_shows_its_tab_in_the_middle_at_once() {
    let mut keyed = Keyed::over_numbered_tabs(12);
    keyed.cx.simulate_resize(gpui::size(px(2400.0), px(800.0)));
    keyed.cx.run_until_parked();
    keyed.click("tab Tab 5");

    keyed.cx.simulate_resize(gpui::size(px(800.0), px(800.0)));
    keyed.cx.run_until_parked();

    assert!(keyed.is_shown_tab_in_the_middle("tab Tab 5"));
}

#[test]
fn a_neighbour_passed_by_a_dragged_tab_slides_to_its_new_place_and_a_tab_put_back_jumps() {
    let mut keyed = Keyed::over_named_tabs(&["One", "Two", "Three"]);
    let (first, second) = (keyed.left_of("tab One"), keyed.left_of("tab Two"));
    let over_two = keyed.center("tab Two") + point(px(20.0), px(0.0));

    keyed.pick_up("tab One");
    keyed.move_holding(over_two);
    assert_eq!(keyed.left_of("tab Two"), second);
    keyed.let_pass(70);
    let midway = keyed.left_of("tab Two");
    assert!(first < midway && midway < second, "{midway:?}");
    keyed.let_pass(200);
    assert_eq!(keyed.left_of("tab Two"), first);
    assert_eq!(keyed.left_of("tab One"), second);

    let outside = point(px(-40.0), px(300.0));
    keyed.move_holding(outside);
    keyed.release(outside);
    assert_eq!(keyed.left_of("tab One"), first);
    assert_eq!(keyed.left_of("tab Two"), second);
}

#[test]
fn nothing_in_a_strip_slides_or_glides_under_reduce_motion() {
    let mut keyed = Keyed::over_numbered_tabs(20);
    keyed.cx.update(|_, cx| cx.set_reduce_motion(true));
    let start = keyed.left_of("tab Tab 10");
    keyed.click("tab-strip-arrow Leading");
    assert!(keyed.left_of("tab Tab 10") > start);

    let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
    keyed.cx.update(|_, cx| cx.set_reduce_motion(true));
    let first = keyed.left_of("tab One");
    let over_two = keyed.center("tab Two") + point(px(20.0), px(0.0));
    keyed.pick_up("tab One");
    keyed.move_holding(over_two);
    assert_eq!(keyed.left_of("tab Two"), first);
}

#[test]
fn a_file_tabs_long_title_goes_where_a_full_strip_leaves_it_no_room_and_a_shells_is_cut() {
    for (shells, is_title_drawn) in [(1, true), (20, false)] {
        let mut keyed = Keyed::over(|store| {
            let repository = &WorktreeId::new(REPOSITORY);
            for _ in 0..shells {
                let tab = store.open_tab(repository, None, None).unwrap();
                store.set_custom_title(tab.id, Some("a shell with a long name"));
            }
            store.open_file_tab(LONG_FILE, repository).unwrap();
        });

        let file = keyed
            .cx
            .debug_bounds("tab-title a-file-with-a-long-name.rs");
        assert_eq!(file.is_some(), is_title_drawn, "{shells}");
        let shell = keyed.cx.debug_bounds("tab-title a shell with a long name");
        assert!(shell.is_some(), "{shells}");
    }
}

#[test]
fn a_shown_file_tab_is_filled_as_its_file_is_and_a_shell_tab_as_its_terminal() {
    let theme = multishell_ui::theme::Theme::from_json(
        r##"{ "id": "x", "name": "X", "ui": {
            "file_tab": { "background": "#102030" },
            "terminal_tab": { "background": "#302010" } } }"##,
    );
    let theme: &'static multishell_ui::theme::Theme = Box::leak(Box::new(theme.unwrap()));
    let mut keyed = Keyed::over(|store| {
        let repository = &WorktreeId::new(REPOSITORY);
        let tab = store.open_tab(repository, None, None).unwrap();
        store.set_custom_title(tab.id, Some("Shell"));
        store.open_file_tab("src/main.rs", repository).unwrap();
        store.open_all_changes_tab(repository).unwrap();
    });
    keyed.cx.update(|window, cx| {
        cx.global_mut::<Appearance>().theme = theme;
        window.refresh();
    });
    for (tab, section) in [
        ("tab Shell", InterfaceSection::TerminalTab),
        ("tab main.rs", InterfaceSection::FileTab),
        ("tab All Changes", InterfaceSection::FileTab),
    ] {
        keyed.click(tab);
        let fill = keyed.color(InterfaceColorKey::Background, section);
        let bounds = keyed.bounds(tab);
        assert!(keyed.is_filled(bounds, fill), "{tab}");
    }
}

#[test]
fn a_pane_that_prints_leaves_the_header_and_its_strip_as_they_were_drawn() {
    let mut keyed = Keyed::over_tabs(2);
    let pane = keyed.tab_of(REPOSITORY, 1).focused_session_id;
    let mut hear = |update: SessionUpdate| {
        keyed
            .window
            .update(&mut keyed.cx, |workspace, _, cx| {
                let terminal = workspace.panes().read(cx).pane(pane).unwrap().clone();
                terminal.update(cx, |terminal, cx| {
                    terminal.apply_for_test(vec![update], cx);
                    cx.notify();
                });
            })
            .unwrap();
        keyed.cx.run_until_parked();
        keyed.cx.update(|_, cx| bands_drawn_for_test(cx))
    };
    let print = || SessionUpdate::Output(b"line\r\n".to_vec());
    hear(print());
    let drawn = hear(print());

    assert!(drawn > 0);
    assert_eq!(hear(print()), drawn);
    assert!(
        hear(SessionUpdate::Changed(SessionSummary {
            state: Some(SessionState::Running),
            ..SessionSummary::default()
        })) > drawn
    );
}

#[test]
fn keyboard_navigation_turned_on_reaches_the_kept_header_and_strip_at_the_windows_next_draw() {
    let mut keyed = Keyed::over_tabs(2);
    let mut draw = || {
        let window = keyed.window;
        window
            .update(&mut keyed.cx, |_, _, cx| cx.notify())
            .unwrap();
        keyed.cx.run_until_parked();
        keyed.cx.update(|_, cx| bands_drawn_for_test(cx))
    };
    draw();
    let drawn = draw();
    assert_eq!(draw(), drawn);

    turn_keyboard_navigation_on_for_test();
    assert_eq!(draw(), drawn + 2);
    draw();
    assert_eq!(draw(), draw());
}
