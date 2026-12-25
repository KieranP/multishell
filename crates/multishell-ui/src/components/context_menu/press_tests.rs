//! A menu opened by a press still held, and one open as the app is left.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, hsla, point};

use super::*;

const FIRST: &str = "context-menu-item 0";
const SECOND: &str = "context-menu-item 1";
const OFF: &str = "context-menu-item 2";
const MORE: &str = "context-menu-item 3";
const INNER: &str = "submenu-item 0";
const BUTTON: &str = "menu-button";

struct Host {
    menu: Option<MenuPlacement>,
    chosen: Vec<&'static str>,
}

impl Host {
    fn item(label: &'static str, cx: &Context<Host>) -> ContextMenuItem {
        let choose = cx.listener(move |host: &mut Host, _: &ClickEvent, _, cx| {
            host.chosen.push(label);
            host.menu = None;
            cx.notify();
        });
        ContextMenuItem::new(label, choose)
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
        let menu = self.menu.map(|shown| {
            let items = vec![
                Host::item("First", cx),
                Host::item("Second", cx),
                Host::item("Off", cx).disabled(true),
                ContextMenuItem::submenu("More", vec![Host::item("Inner", cx)]),
            ];
            let dismiss = dismissing(shown, |host: &mut Host| &mut host.menu, cx);
            context_menu(shown, items, colors, 13.0, dismiss)
        });
        let (menu_at_pointer, menu_of_button) = match self.menu {
            Some(MenuPlacement::At(_)) => (menu, None),
            _ => (None, menu),
        };
        let button = div()
            .id(BUTTON)
            .debug_selector(|| BUTTON.to_owned())
            .absolute()
            .top_0()
            .left_0()
            .w(px(100.0))
            .h(px(20.0))
            .on_menu_press(cx.listener(|host, _: &(), _, cx| {
                host.menu = match host.menu {
                    Some(_) => None,
                    None => Some(MenuPlacement::InPlace),
                };
                cx.notify();
            }))
            .children(menu_of_button.map(|menu| div().absolute().top_full().left_0().child(menu)));
        div()
            .size_full()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|host, event: &gpui::MouseDownEvent, _, cx| {
                    host.menu = Some(MenuPlacement::At(event.position));
                    cx.notify();
                }),
            )
            .child(button)
            .children(menu_at_pointer)
    }
}

fn shown(cx: &mut TestAppContext) -> (Entity<Host>, &mut VisualTestContext) {
    let (host, cx) = cx.add_window_view(|_, _| Host {
        menu: None,
        chosen: Vec::new(),
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (host, cx)
}

fn press(place: Point<Pixels>, button: MouseButton, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(place, None, Modifiers::none());
    cx.simulate_mouse_down(place, button, Modifiers::none());
    cx.run_until_parked();
}

fn drag_onto(selector: &'static str, button: MouseButton, cx: &mut VisualTestContext) {
    let place = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_mouse_move(place, button, Modifiers::none());
    cx.run_until_parked();
}

fn let_go_over(selector: &'static str, button: MouseButton, cx: &mut VisualTestContext) {
    drag_onto(selector, button, cx);
    let place = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_mouse_up(place, button, Modifiers::none());
    cx.run_until_parked();
}

fn outcome(host: &Entity<Host>, cx: &VisualTestContext) -> (bool, Vec<&'static str>) {
    host.read_with(cx, |host, _| (host.menu.is_some(), host.chosen.clone()))
}

#[test]
fn a_right_press_let_go_over_an_item_takes_it() {
    let mut cx = TestAppContext::single();
    let (host, cx) = shown(&mut cx);

    press(point(px(300.0), px(100.0)), MouseButton::Right, cx);
    let_go_over(SECOND, MouseButton::Right, cx);

    assert_eq!(outcome(&host, cx), (false, vec!["Second"]));
}

#[test]
fn a_press_on_a_menu_button_let_go_over_an_item_or_a_submenus_takes_it() {
    let mut cx = TestAppContext::single();
    for (passed, released, expected) in [
        (FIRST, SECOND, "Second"),
        (SECOND, FIRST, "First"),
        (MORE, INNER, "Inner"),
    ] {
        let (host, cx) = shown(&mut cx);
        let button = cx.debug_bounds(BUTTON).unwrap().center();

        press(button, MouseButton::Left, cx);
        drag_onto(passed, MouseButton::Left, cx);
        let_go_over(released, MouseButton::Left, cx);

        assert_eq!(outcome(&host, cx), (false, vec![expected]));
    }
}

#[test]
fn a_click_that_opens_a_menu_under_the_pointer_takes_nothing_and_leaves_it_open() {
    let mut cx = TestAppContext::single();
    let (host, cx) = shown(&mut cx);
    let window = cx.update(|window, _| window.viewport_size());
    let near_the_corner = point(window.width - px(50.0), window.height - px(80.0));

    press(near_the_corner, MouseButton::Right, cx);
    let shaken = near_the_corner + point(px(1.0), px(1.0));
    let rows = [FIRST, SECOND].map(|row| cx.debug_bounds(row).unwrap());
    assert!(rows.iter().any(|row| row.contains(&shaken)), "{rows:?}");
    cx.simulate_mouse_move(shaken, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(shaken, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(outcome(&host, cx), (true, vec![]));
}

#[test]
fn a_press_let_go_over_an_item_that_is_off_or_outside_the_menu_takes_nothing() {
    let mut cx = TestAppContext::single();
    for released in [OFF, BUTTON] {
        let (host, cx) = shown(&mut cx);
        press(point(px(300.0), px(100.0)), MouseButton::Right, cx);

        let_go_over(released, MouseButton::Right, cx);

        assert_eq!(outcome(&host, cx), (true, vec![]), "{released}");
    }
}

#[test]
fn a_press_on_one_item_let_go_over_another_takes_the_other_and_a_click_takes_its_own_once() {
    let mut cx = TestAppContext::single();
    for (released, expected) in [(SECOND, "Second"), (FIRST, "First")] {
        let (host, cx) = shown(&mut cx);
        press(point(px(300.0), px(100.0)), MouseButton::Right, cx);
        let opened_at = point(px(300.0), px(100.0));
        cx.simulate_mouse_up(opened_at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();

        let first = cx.debug_bounds(FIRST).unwrap().center();
        press(first, MouseButton::Left, cx);
        let_go_over(released, MouseButton::Left, cx);

        assert_eq!(outcome(&host, cx), (false, vec![expected]));
    }
}

#[test]
fn a_second_right_press_let_go_over_an_item_of_the_menu_it_opened_takes_it() {
    let mut cx = TestAppContext::single();
    let (host, cx) = shown(&mut cx);
    let first_place = point(px(300.0), px(100.0));
    press(first_place, MouseButton::Right, cx);
    cx.simulate_mouse_up(first_place, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();

    press(point(px(600.0), px(300.0)), MouseButton::Right, cx);
    let_go_over(SECOND, MouseButton::Right, cx);

    assert_eq!(outcome(&host, cx), (false, vec!["Second"]));
}

#[test]
fn an_open_menu_closes_as_another_app_comes_to_the_front() {
    let mut cx = TestAppContext::single();
    let (host, cx) = shown(&mut cx);
    let place = point(px(300.0), px(100.0));
    press(place, MouseButton::Right, cx);
    cx.simulate_mouse_up(place, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(outcome(&host, cx), (true, vec![]));

    cx.deactivate_window();
    cx.run_until_parked();

    assert_eq!(outcome(&host, cx), (false, vec![]));
}
