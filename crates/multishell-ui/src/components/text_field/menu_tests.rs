//! The menu a right click in a field opens.

use std::cell::RefCell;

use gpui::{ClipboardItem, Entity, Modifiers, TestAppContext, VisualTestContext, px};

use super::tests::{narrow_field, place_of, press_at, selected, text_of};
use super::*;
use crate::appearance::set_default_appearance_for_test;
use crate::control_words::ControlWords;
use crate::nodes_for_test::SpokenNodes;

const TEXT: &str = "ab cd, ef";

fn field_in_an_app(
    cx: &mut TestAppContext,
    build: impl FnOnce(TextField) -> TextField + 'static,
) -> (Entity<TextField>, &mut VisualTestContext) {
    cx.update(|cx| {
        set_default_appearance_for_test(cx);
        cx.set_global(ControlWords {
            copy: "Copy".to_owned(),
            cut: "Cut".to_owned(),
            paste: "Paste".to_owned(),
            more_info: String::new(),
            more_below: String::new(),
        });
    });
    let (field, cx) = narrow_field(cx, build);
    field.update(cx, |field, cx| field.set_text(TEXT, cx));
    cx.run_until_parked();
    (field, cx)
}

fn right_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
}

fn choose(item: &'static str, cx: &mut VisualTestContext) {
    let item = cx.debug_bounds(item).expect("the item drawn");
    cx.simulate_click(item.center(), Modifiers::none());
    cx.run_until_parked();
}

const CUT: &str = "context-menu-item 0";
const COPY: &str = "context-menu-item 1";
const PASTE: &str = "context-menu-item 2";

#[test]
fn a_right_click_selects_the_word_under_it_unless_it_is_on_the_selection() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_in_an_app(&mut cx, |field| field);

    for (at, word) in [(3, "cd"), (0, "ab"), (5, ","), (2, " "), (8, "ef")] {
        let at = place_of(at, &field, cx);
        right_click(at, cx);
        assert_eq!(selected(&field, cx), word);
        cx.simulate_keystrokes("escape");
    }

    cx.simulate_keystrokes("secondary-a");
    let c = place_of(3, &field, cx);
    right_click(c, cx);
    assert_eq!(selected(&field, cx), TEXT);
}

#[test]
fn the_menu_cuts_copies_and_pastes_and_goes_once_it_has() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_in_an_app(&mut cx, |field| field);
    let c = place_of(3, &field, cx);

    right_click(c, cx);
    assert_eq!(
        SpokenNodes::of(cx).labels("MenuItem"),
        ["Copy", "Cut", "Paste"]
    );
    choose(CUT, cx);
    assert_eq!(text_of(&field, cx), "ab , ef");
    assert_eq!(cx.debug_bounds(CUT), None);

    let a = place_of(0, &field, cx);
    right_click(a, cx);
    choose(PASTE, cx);
    assert_eq!(text_of(&field, cx), "cd , ef");

    let e = place_of(5, &field, cx);
    right_click(e, cx);
    choose(COPY, cx);
    assert_eq!(text_of(&field, cx), "cd , ef");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("ef"));
}

#[test]
fn an_item_that_cannot_act_is_greyed() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_in_an_app(&mut cx, |field| field);
    field.update(cx, |field, cx| field.set_text("", cx));
    cx.update(|_, cx| copy_text(String::new(), cx));
    let middle = field.read_with(cx, |field, _| field.last_bounds.unwrap().center());

    right_click(middle, cx);

    let greyed = |cx: &mut VisualTestContext| {
        let nodes = SpokenNodes::of(cx);
        ["Cut", "Copy", "Paste"].map(|label| nodes.labelled(label)[0].actions.is_empty())
    };
    assert_eq!(greyed(cx), [true, true, true]);
    cx.simulate_keystrokes("escape");

    cx.update(|_, cx| copy_text("abc".to_owned(), cx));
    right_click(middle, cx);
    assert_eq!(greyed(cx), [true, true, false]);
}

#[test]
fn a_click_on_the_prompt_of_an_empty_field_reaches_its_empty_text() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_in_an_app(&mut cx, |field| field.with_placeholder("Filter".into()));
    field.update(cx, |field, cx| field.set_text("", cx));
    cx.run_until_parked();
    let bounds = field.read_with(cx, |field, _| field.last_bounds.unwrap());
    let on_the_prompt = gpui::point(bounds.left() + px(20.0), bounds.center().y);

    for place in [on_the_prompt, bounds.center()] {
        for clicks in [1, 2, 3] {
            press_at(place, clicks, cx);
            let selected = field.read_with(cx, |field, _| field.edited.selection());
            assert_eq!(selected, 0..0, "{clicks} at {place:?}");
        }
        right_click(place, cx);
        assert_eq!(SpokenNodes::of(cx).labelled("Paste").len(), 1);
        cx.simulate_keystrokes("escape");
    }
}

#[test]
fn text_that_takes_no_edit_offers_copy_alone() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_in_an_app(&mut cx, |field| field);
    field.update(cx, |field, cx| field.set_read_only(true, cx));
    let c = place_of(3, &field, cx);

    right_click(c, cx);

    assert_eq!(SpokenNodes::of(cx).labels("MenuItem"), ["Copy"]);
}

#[test]
fn a_name_being_edited_in_place_is_not_committed_by_its_own_menu() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_in_an_app(&mut cx, TextField::commits_when_left);
    let commits = Rc::new(RefCell::new(0));
    let heard = commits.clone();
    cx.update(|_, cx| {
        cx.subscribe(&field, move |_, event: &TextFieldEvent, _| {
            if matches!(event, TextFieldEvent::Commit(_)) {
                *heard.borrow_mut() += 1;
            }
        })
        .detach();
        cx.write_to_clipboard(ClipboardItem::new_string("new".to_owned()));
    });
    let a = place_of(0, &field, cx);

    right_click(a, cx);
    choose(PASTE, cx);

    assert_eq!(text_of(&field, cx), "new cd, ef");
    assert_eq!(*commits.borrow(), 0);

    press_at(gpui::point(px(300.0), px(300.0)), 1, cx);
    assert_eq!(*commits.borrow(), 1);
}
