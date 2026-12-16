//! A submenu under the keyboard, with the pointer at rest or passing.

use std::time::Duration;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, hsla, point};

use super::*;
use crate::spoken::nodes_for_test::SpokenNodes;

const MENU: [&str; 3] = ["First", "More", "Mend"];
const MORE: &str = "context-menu-item 1";
const MORE_ITEMS: [&str; 4] = ["Busy", "Claude", "Codex", "Mail"];
const BUSY: &str = "Busy";
const INNER: &str = "submenu-item 1";

struct Host {
    is_open: bool,
    chosen: Vec<&'static str>,
}

impl Host {
    fn items(&self, labels: &[&'static str], cx: &Context<Host>) -> Vec<ContextMenuItem> {
        labels
            .iter()
            .map(|&label| {
                if label == "More" {
                    return ContextMenuItem::submenu(label, self.items(&MORE_ITEMS, cx));
                }
                let choose = cx.listener(move |host: &mut Host, _: &ClickEvent, _, cx| {
                    host.chosen.push(label);
                    host.is_open = false;
                    cx.notify();
                });
                ContextMenuItem::new(label, choose).disabled(label == BUSY)
            })
            .collect()
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ContextMenuColors {
            background: hsla(0., 0., 0., 1.),
            border: hsla(0., 0., 0.5, 1.),
            text: hsla(0., 0., 1., 1.),
            highlight: hsla(0.6, 0.5, 0.5, 1.),
        };
        let menu = self.is_open.then(|| {
            let dismiss = cx.listener(|host: &mut Host, _: &(), _, cx| {
                host.is_open = false;
                cx.notify();
            });
            context_menu(
                MenuPlacement::At(point(px(100.0), px(40.0))),
                self.items(&MENU, cx),
                colors,
                13.0,
                move |window, cx| dismiss(&(), window, cx),
            )
        });
        div().size_full().children(menu)
    }
}

fn opened(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    let (host, cx) = cx.add_window_view(|_, _| Host {
        is_open: true,
        chosen: Vec::new(),
    });
    cx.run_until_parked();
    (host, cx)
}

fn chosen_after(keys: &str) -> Vec<&'static str> {
    let mut cx = TestAppContext::single();
    let (host, cx) = opened(&mut cx);
    cx.simulate_keystrokes(keys);
    host.read_with(cx, |host, _| host.chosen.clone())
}

fn point_at(selector: &'static str, cx: &mut VisualTestContext) {
    let place = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_mouse_move(place, None, Modifiers::none());
    cx.run_until_parked();
}

fn wait_past_closing(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

fn is_submenu_open(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(INNER).is_some()
}

#[test]
fn right_return_and_space_open_a_submenu_on_its_first_item_that_can_be_chosen() {
    for key in ["right", "enter", "space"] {
        let keys = format!("down down {key} enter");
        assert_eq!(chosen_after(&keys), ["Claude"], "{key}");
    }
    assert_eq!(chosen_after("down right enter"), ["First"]);
}

#[test]
fn the_arrows_and_letters_stay_in_the_submenu_the_keys_opened() {
    assert_eq!(chosen_after("down down right down enter"), ["Codex"]);
    assert_eq!(chosen_after("down down right up enter"), ["Claude"]);
    assert_eq!(
        chosen_after("down down right down down down enter"),
        ["Mail"]
    );
    assert_eq!(chosen_after("m right m enter"), ["Mail"]);
    assert_eq!(chosen_after("m right c o enter"), ["Codex"]);
}

#[test]
fn left_and_escape_close_only_the_submenu_and_the_keys_go_on_in_the_menu() {
    for key in ["left", "escape"] {
        let mut cx = TestAppContext::single();
        let (host, cx) = opened(&mut cx);
        cx.simulate_keystrokes("down down right");
        assert!(is_submenu_open(cx), "{key}");

        cx.simulate_keystrokes(key);

        assert!(!is_submenu_open(cx), "{key}");
        assert!(host.read_with(cx, |host, _| host.is_open));
        cx.simulate_keystrokes("down enter");
        assert_eq!(host.read_with(cx, |host, _| host.chosen.clone()), ["Mend"]);
    }
    let mut cx = TestAppContext::single();
    let (host, cx) = opened(&mut cx);
    cx.simulate_keystrokes("down left");
    assert!(host.read_with(cx, |host, _| host.is_open));
}

#[test]
fn a_submenu_the_pointer_opened_leaves_the_keys_to_the_menu_until_one_enters_it() {
    let mut cx = TestAppContext::single();
    let (host, cx) = opened(&mut cx);
    point_at(MORE, cx);

    cx.simulate_keystrokes("down");

    assert!(!is_submenu_open(cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(host.read_with(cx, |host, _| host.chosen.clone()), ["Mend"]);
}

#[test]
fn the_keys_go_on_from_the_item_under_the_pointer_in_a_submenu() {
    let mut cx = TestAppContext::single();
    let (host, cx) = opened(&mut cx);
    point_at(MORE, cx);
    point_at(INNER, cx);

    cx.simulate_keystrokes("down enter");

    assert_eq!(host.read_with(cx, |host, _| host.chosen.clone()), ["Codex"]);
}

#[test]
fn a_pointer_at_rest_on_its_row_neither_closes_a_submenu_under_the_keys_nor_reopens_one() {
    let mut cx = TestAppContext::single();
    let (_, cx) = opened(&mut cx);
    point_at(MORE, cx);
    cx.simulate_keystrokes("right");
    wait_past_closing(cx);
    assert!(is_submenu_open(cx));

    cx.simulate_keystrokes("escape");
    point_at(MORE, cx);
    assert!(!is_submenu_open(cx));

    point_at("context-menu-item 0", cx);
    point_at(MORE, cx);
    assert!(is_submenu_open(cx));
}

#[test]
fn a_screen_reader_is_told_the_item_each_key_lights_and_not_those_the_pointer_does() {
    let mut cx = TestAppContext::single();
    let (_, cx) = opened(&mut cx);
    let said = |cx: &mut VisualTestContext| {
        let nodes = SpokenNodes::of(cx);
        let words = nodes.values("Label").into_iter().map(str::to_owned);
        words.collect::<Vec<_>>()
    };
    for (key, expected) in [
        ("down", "First"),
        ("down", "More"),
        ("right", "Claude"),
        ("down", "Codex"),
        ("left", "More"),
    ] {
        cx.simulate_keystrokes(key);
        assert_eq!(said(cx), [expected], "{key}");
    }

    point_at("context-menu-item 0", cx);

    assert_eq!(said(cx), Vec::<String>::new());
}
