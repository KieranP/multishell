//! An open menu under the keyboard and the pointer.

use std::time::Duration;

use gpui::{Entity, FocusHandle, Modifiers, TestAppContext, VisualTestContext, hsla, point};

use super::*;

const LABELS: [&str; 6] = ["Copy", "", "Delete", "Rename", "Refresh", "Reveal"];
const DELETE: usize = 2;
const ROW_STEP: f32 = ITEM_HEIGHT;

struct Host {
    menu: Option<()>,
    placement: MenuPlacement,
    checked: Option<usize>,
    chosen: Vec<&'static str>,
    keys_beneath: Vec<String>,
    focus: FocusHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ContextMenuColors {
            background: hsla(0., 0., 0., 1.),
            border: hsla(0., 0., 0.5, 1.),
            text: hsla(0., 0., 1., 1.),
            highlight: hsla(0.6, 0.5, 0.5, 1.),
        };
        let items = LABELS.iter().enumerate().map(|(index, &label)| {
            if label.is_empty() {
                return ContextMenuItem::Separator;
            }
            let choose = cx.listener(move |host: &mut Host, _: &ClickEvent, _, cx| {
                host.chosen.push(label);
                host.menu = None;
                cx.notify();
            });
            let is_checked = self.checked == Some(index);
            let item = MenuAction::new(label, choose).with_check(is_checked, 9.0, colors.text);
            ContextMenuItem::from(item).disabled(index == DELETE)
        });
        let menu = self.menu.map(|shown| {
            let dismiss = dismissing(shown, |host: &mut Host| &mut host.menu, cx);
            context_menu(self.placement, items.collect(), colors, 13.0, dismiss)
        });
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|host, event: &gpui::KeyDownEvent, _, _| {
                host.keys_beneath.push(event.keystroke.key.clone());
            }))
            .children(menu)
    }
}

fn opened(
    placement: MenuPlacement,
    checked: Option<usize>,
    cx: &mut TestAppContext,
) -> (Entity<Host>, &mut VisualTestContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Host {
            menu: Some(()),
            placement,
            checked,
            chosen: Vec::new(),
            keys_beneath: Vec::new(),
            focus,
        }
    });
    cx.run_until_parked();
    (host, cx)
}

fn at_corner() -> MenuPlacement {
    MenuPlacement::At(point(px(20.0), px(20.0)))
}

fn chosen_after(keys: &str, cx: &mut TestAppContext) -> Vec<&'static str> {
    let (host, cx) = opened(at_corner(), None, cx);
    cx.simulate_keystrokes(keys);
    host.read_with(cx, |host, _| {
        assert_eq!(host.keys_beneath, Vec::<String>::new());
        host.chosen.clone()
    })
}

#[test]
fn down_and_up_walk_the_items_that_can_be_chosen_and_return_chooses() {
    let mut cx = TestAppContext::single();

    assert_eq!(chosen_after("down enter", &mut cx), ["Copy"]);
    assert_eq!(chosen_after("down down enter", &mut cx), ["Rename"]);
    assert_eq!(chosen_after("up enter", &mut cx), ["Reveal"]);
    assert_eq!(chosen_after("down down up up enter", &mut cx), ["Copy"]);
    assert_eq!(chosen_after("up down down enter", &mut cx), ["Reveal"]);
    assert_eq!(chosen_after("down space", &mut cx), ["Copy"]);
}

#[test]
fn typing_finds_the_item_that_begins_with_it() {
    let mut cx = TestAppContext::single();

    assert_eq!(chosen_after("r enter", &mut cx), ["Rename"]);
    assert_eq!(chosen_after("R E V enter", &mut cx), ["Reveal"]);
    assert_eq!(chosen_after("down d enter", &mut cx), ["Copy"]);
}

struct ManyItems;

impl Render for ManyItems {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = ContextMenuColors {
            background: hsla(0., 0., 0., 1.),
            border: hsla(0., 0., 0.5, 1.),
            text: hsla(0., 0., 1., 1.),
            highlight: hsla(0.6, 0.5, 0.5, 1.),
        };
        let items = (0..=LAST_OF_MANY)
            .map(|number| ContextMenuItem::new(number.to_string(), |_, _, _| {}))
            .collect();
        div()
            .size_full()
            .child(context_menu(at_corner(), items, colors, 13.0, |_, _| {}))
    }
}

struct SubtitledItem;

impl Render for SubtitledItem {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = ContextMenuColors {
            background: hsla(0., 0., 0., 1.),
            border: hsla(0., 0., 0.5, 1.),
            text: hsla(0., 0., 1., 1.),
            highlight: hsla(0.6, 0.5, 0.5, 1.),
        };
        let item = MenuAction::new("Test", |_, _, _| {}).with_subtitle("running 2m");
        let items = vec![item.into()];
        context_menu(at_corner(), items, colors, 18.0, |_, _| {})
    }
}

#[test]
fn an_items_subtitle_stays_in_its_row_at_the_largest_font() {
    let mut cx = TestAppContext::single();
    let (_, cx) = cx.add_window_view(|_, _| SubtitledItem);
    cx.run_until_parked();

    let row = cx.debug_bounds("context-menu-item 0").unwrap();
    let subtitle = cx.debug_bounds("context-menu-subtitle").unwrap();

    assert!(subtitle.bottom() <= row.bottom(), "{subtitle:?} in {row:?}");
}

const LAST_OF_MANY: usize = 200;

#[test]
fn a_menu_taller_than_its_window_stays_in_it_and_scrolls_to_its_last_item() {
    let mut cx = TestAppContext::single();
    let (_, cx) = cx.add_window_view(|_, _| ManyItems);
    cx.run_until_parked();
    let window = cx.update(|window, _| window.viewport_size());
    let menu = cx.debug_bounds("context-menu").unwrap();
    let first = cx.debug_bounds("context-menu-item 0").unwrap();
    assert!(menu.top() >= px(0.0) && menu.bottom() <= window.height);
    assert_eq!(first.size.height, px(ITEM_HEIGHT));

    cx.simulate_event(gpui::ScrollEvent {
        position: menu.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-9000.0))),
        ..Default::default()
    });
    cx.run_until_parked();

    let last = cx.debug_bounds("context-menu-item 200").unwrap();
    assert!(last.bottom() <= menu.bottom(), "{last:?} {menu:?}");
    assert!(last.top() > first.bottom());
}

#[test]
fn a_menu_of_short_labels_is_as_narrow_as_they_are() {
    let mut cx = TestAppContext::single();
    let (_, cx) = cx.add_window_view(|_, _| ManyItems);
    cx.run_until_parked();

    let menu = cx.debug_bounds("context-menu").unwrap();

    assert!(menu.size.width < px(100.0), "{menu:?}");
}

#[test]
fn typing_after_a_pause_finds_afresh() {
    let mut cx = TestAppContext::single();
    let (host, cx) = opened(at_corner(), None, &mut cx);

    cx.simulate_keystrokes("r e v");
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.simulate_keystrokes("c enter");

    assert_eq!(host.read_with(cx, |host, _| host.chosen.clone()), ["Copy"]);
}

#[test]
fn escape_and_return_on_nothing_close_the_menu_and_the_keys_go_back_beneath() {
    let mut cx = TestAppContext::single();
    for key in ["escape", "enter"] {
        let (host, cx) = opened(at_corner(), None, &mut cx);

        cx.simulate_keystrokes(key);

        host.read_with(cx, |host, _| {
            assert_eq!(host.menu, None);
            assert_eq!(host.chosen, Vec::<&str>::new());
            assert_eq!(host.keys_beneath, Vec::<String>::new());
        });
        cx.simulate_keystrokes("a");
        assert_eq!(
            host.read_with(cx, |host, _| host.keys_beneath.clone()),
            ["a"]
        );
    }
}

#[test]
fn a_pop_up_opens_on_its_chosen_item_and_a_menu_on_none() {
    let mut cx = TestAppContext::single();
    for (placement, expected) in [
        (MenuPlacement::PopUp, vec!["Rename"]),
        (MenuPlacement::InPlace, vec![]),
    ] {
        let (host, cx) = opened(placement, Some(3), &mut cx);

        cx.simulate_keystrokes("enter");

        assert_eq!(host.read_with(cx, |host, _| host.chosen.clone()), expected);
    }
}

#[test]
fn the_keys_go_on_from_the_item_under_the_pointer_until_it_leaves_the_menu() {
    let mut cx = TestAppContext::single();
    for (leaves, expected) in [(false, "Refresh"), (true, "Copy")] {
        let (host, cx) = opened(at_corner(), None, &mut cx);
        let rename = cx.debug_bounds("context-menu-item 3").unwrap().center();
        cx.simulate_mouse_move(rename, None, Modifiers::none());
        if leaves {
            cx.simulate_mouse_move(point(px(600.0), px(400.0)), None, Modifiers::none());
        }

        cx.simulate_keystrokes("down enter");

        assert_eq!(
            host.read_with(cx, |host, _| host.chosen.clone()),
            [expected]
        );
    }
}

#[test]
fn an_item_that_cannot_be_chosen_under_the_pointer_takes_no_return() {
    let mut cx = TestAppContext::single();
    let (host, cx) = opened(at_corner(), None, &mut cx);
    let rename = cx.debug_bounds("context-menu-item 3").unwrap().center();
    cx.simulate_mouse_move(rename, None, Modifiers::none());
    let delete = point(rename.x, rename.y - px(ROW_STEP));
    cx.simulate_mouse_move(delete, None, Modifiers::none());

    cx.simulate_keystrokes("enter");

    host.read_with(cx, |host, _| {
        assert_eq!(host.chosen, Vec::<&str>::new());
        assert_eq!(host.menu, None);
    });
}
