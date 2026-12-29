use crate::quick_switcher::QuickSwitcherEvent;
use gpui::{EntityInputHandler, point, size};
use multishell_core::model::settings::ShortcutCommand;
use multishell_ui::components::scroll_bar::is_thumb_drawn_for_test;
use multishell_ui::metrics::STATE_DOT_DIAMETER;
use multishell_ui::theme::default_theme;

use super::keyed::Keyed;
use super::*;
use crate::quick_switcher::SwitcherScope;
use crate::test_support::drawn_dots::draws_a_dot;
use crate::test_support::drawn_elements::bounds_of;

const SCROLL_BAR: &str = "quick-switcher-scroll-bar";

impl Keyed {
    fn over_the_switcher(scope: SwitcherScope) -> Keyed {
        let mut keyed = Keyed::over_named_tabs(&["One", "Two"]);
        keyed.show_scope(scope);
        keyed
    }

    pub(super) fn show_scope(&mut self, scope: SwitcherScope) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.show_quick_switcher(Some(scope), window, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn scope(&mut self) -> SwitcherScope {
        let scope = self.window.read_with(&self.cx, |workspace, cx| {
            workspace.quick_switcher().unwrap().read(cx).scope()
        });
        scope.unwrap()
    }

    #[cfg(target_os = "macos")]
    fn selected_row(&mut self) -> Option<SwitcherTarget> {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, |switcher, cx| switcher.results(cx).selection)
            })
            .unwrap()
    }

    fn compose(&mut self, text: &str) {
        self.in_switcher_field(|field, window, cx| {
            field.replace_and_mark_text_in_range(None, text, None, window, cx);
        });
    }

    fn in_switcher_field(
        &mut self,
        act: impl FnOnce(
            &mut multishell_ui::components::text_field::TextField,
            &mut Window,
            &mut Context<multishell_ui::components::text_field::TextField>,
        ),
    ) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let field = workspace
                    .quick_switcher()
                    .unwrap()
                    .read(cx)
                    .field_for_test();
                field.update(cx, |field, cx| act(field, window, cx));
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn scroll_the_list(&mut self, distance: f32) {
        let position = self.center("switcher-list");
        self.cx.simulate_event(gpui::ScrollEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-distance))),
            ..Default::default()
        });
        self.cx.run_until_parked();
    }

    fn is_thumb_drawn(&mut self) -> bool {
        is_thumb_drawn_for_test(SCROLL_BAR, &mut self.cx)
    }

    fn height_of(&mut self, selector: &str) -> Pixels {
        self.bounds(selector).size.height
    }
}

#[test]
fn a_list_too_long_for_the_panel_draws_a_scroll_bar_as_it_scrolls_and_a_short_one_none() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::Commands);
    keyed.scroll_the_list(60.0);
    assert!(keyed.is_thumb_drawn());

    keyed.show_scope(SwitcherScope::Tabs);
    keyed.scroll_the_list(60.0);
    assert!(!keyed.is_thumb_drawn());
}

#[test]
fn a_short_window_shrinks_the_list_alone() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::Commands);
    keyed.cx.simulate_resize(size(px(900.0), px(900.0)));
    let (field, list, footer) = (
        keyed.height_of("switcher-field"),
        keyed.height_of("switcher-list"),
        keyed.height_of("switcher-hints"),
    );

    keyed.cx.simulate_resize(size(px(900.0), px(420.0)));
    keyed.cx.run_until_parked();

    assert!(keyed.height_of("switcher-list") < list);
    assert_eq!(keyed.height_of("switcher-field"), field);
    assert_eq!(keyed.height_of("switcher-hints"), footer);
    let window_bottom = px(420.0);
    assert!(keyed.bounds("switcher-hints").bottom() <= window_bottom);
}

#[test]
fn a_title_cut_for_room_leaves_the_rows_end_its_inset() {
    for (scope, end) in [
        (SwitcherScope::Commands, "switcher-row-end"),
        (SwitcherScope::Worktrees, "switcher-row-spacer"),
    ] {
        let mut keyed = Keyed::over(|store| {
            let name = "a name far too long for a panel this narrow to show whole";
            store.set_custom_name(&WorktreeId::new(FEATURE), Some(name));
        });
        keyed.show_scope(scope);
        keyed.cx.simulate_resize(size(px(200.0), px(700.0)));
        keyed.cx.run_until_parked();

        let mut ends = 0;
        for row in 0..12 {
            let Some(drawn) = bounds_of(&format!("{end} {row}"), &mut keyed.cx) else {
                continue;
            };
            let row = keyed.bounds(&format!("switcher-row {row}"));
            let inset_less_pixel_rounding = px(7.0);
            assert!(
                drawn.right() <= row.right() - inset_less_pixel_rounding,
                "{drawn:?} in {row:?}"
            );
            ends += 1;
        }
        assert!(ends > 0);
    }
}

#[test]
fn a_worktrees_dot_is_the_size_the_theme_gives_every_state_dot() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::Worktrees);
    let side = default_theme().state_dot_diameter();
    assert!(side > STATE_DOT_DIAMETER);
    let row = keyed.bounds("switcher-row 0");

    assert!(draws_a_dot(row, side, &mut keyed.cx));
}

#[cfg(target_os = "macos")]
#[test]
fn control_n_and_control_p_step_the_selection_as_the_arrows_do() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::Commands);
    let first = keyed.selected_row();

    keyed.cx.simulate_keystrokes("ctrl-n");
    let second = keyed.selected_row();
    assert_ne!(second, first);
    keyed.cx.simulate_keystrokes("down");
    assert_ne!(keyed.selected_row(), second);

    keyed.cx.simulate_keystrokes("ctrl-p ctrl-p");
    assert_eq!(keyed.selected_row(), first);
}

#[test]
fn each_way_to_delete_backward_in_the_empty_field_goes_back_to_all() {
    let keys: &[&str] = match cfg!(target_os = "macos") {
        true => &[
            "backspace",
            "shift-backspace",
            "ctrl-h",
            "ctrl-backspace",
            "alt-backspace",
            "alt-shift-backspace",
            "ctrl-alt-backspace",
            "cmd-backspace",
            "cmd-shift-backspace",
        ],
        false => &["backspace", "shift-backspace", "ctrl-backspace"],
    };
    for key in keys {
        let mut keyed = Keyed::over_the_switcher(SwitcherScope::Commands);
        keyed.cx.simulate_input("a");
        keyed.cx.simulate_keystrokes(key);
        assert_eq!(keyed.switcher_text().as_deref(), Some(""), "{key}");
        assert_eq!(keyed.scope(), SwitcherScope::Commands, "{key}");

        keyed.cx.simulate_keystrokes(key);
        assert_eq!(keyed.scope(), SwitcherScope::All, "{key}");
    }
}

#[test]
fn text_still_being_composed_filters_nothing_until_it_is_kept() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::Commands);

    keyed.compose("ta");
    assert_eq!(keyed.switcher_text().as_deref(), Some(""));
    keyed.in_switcher_field(|field, window, cx| field.unmark_text(window, cx));
    assert_eq!(keyed.switcher_text().as_deref(), Some("ta"));

    keyed.compose("b");
    assert_eq!(keyed.switcher_text().as_deref(), Some("ta"));
    keyed.in_switcher_field(|field, window, cx| {
        field.replace_text_in_range(None, "b", window, cx);
    });
    assert_eq!(keyed.switcher_text().as_deref(), Some("tab"));
}

#[test]
fn a_prompt_typed_into_all_still_turns_it_to_commands_and_leaves_the_field() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::All);

    keyed.cx.simulate_input(">new");

    assert_eq!(keyed.scope(), SwitcherScope::Commands);
    assert_eq!(keyed.switcher_text().as_deref(), Some("new"));
}

#[test]
fn the_switchers_own_key_closes_it_and_the_other_scopes_key_changes_its_scope() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::All);
    keyed.cx.simulate_input("one");

    keyed.run(ShortcutCommand::QuickSwitcherCommands);
    assert_eq!(keyed.scope(), SwitcherScope::Commands);
    keyed.run(ShortcutCommand::QuickSwitcher);
    assert_eq!(keyed.scope(), SwitcherScope::All);

    keyed.run(ShortcutCommand::QuickSwitcher);
    assert_eq!(keyed.switcher_text(), None);
}

#[test]
fn typing_in_the_switcher_is_not_undone() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::All);
    keyed.cx.simulate_input("one");

    keyed.cx.simulate_keystrokes("secondary-z");
    keyed.run(ShortcutCommand::Undo);

    assert_eq!(keyed.switcher_text().as_deref(), Some("one"));
}

#[test]
fn a_pointer_moving_within_the_selected_row_redraws_nothing() {
    let mut keyed = Keyed::over_the_switcher(SwitcherScope::Commands);
    let center = keyed.center("switcher-row 2");
    keyed
        .cx
        .simulate_mouse_move(center, None, gpui::Modifiers::none());
    keyed.cx.run_until_parked();
    let switcher = keyed
        .window
        .read_with(&keyed.cx, |workspace, _| {
            workspace.quick_switcher().unwrap().clone()
        })
        .unwrap();
    let told = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = told.clone();
    keyed.cx.update(|_, cx| {
        cx.observe(&switcher, move |_, _| counted.set(counted.get() + 1))
            .detach();
    });
    for step in 1..=5 {
        let to = center + point(px(step as f32), px(0.0));
        keyed
            .cx
            .simulate_mouse_move(to, None, gpui::Modifiers::none());
        keyed.cx.run_until_parked();
    }
    assert_eq!(told.get(), 0, "redraws for 5 moves within one row");
}

#[test]
fn a_switcher_row_leading_nowhere_beeps_and_one_leading_to_a_worktree_does_not() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    let mut beeps_choosing = |target: SwitcherTarget| {
        let before = cx.read(beeps_for_test);
        window
            .update(&mut cx, |workspace, window, cx| {
                workspace.open_quick_switcher(SwitcherScope::All, window, cx);
                let (switcher, _) = workspace.quick_switcher.as_ref().unwrap();
                switcher.clone().update(cx, |_, cx| {
                    cx.emit(QuickSwitcherEvent::Chose(target));
                });
            })
            .unwrap();
        cx.run_until_parked();
        cx.read(beeps_for_test) - before
    };

    assert_eq!(
        beeps_choosing(SwitcherTarget::Worktree(WorktreeId::new("/gone"))),
        1
    );
    assert_eq!(
        beeps_choosing(SwitcherTarget::File {
            path: "a.txt".to_owned(),
            worktree: WorktreeId::new(FEATURE),
        }),
        1
    );
    assert_eq!(
        beeps_choosing(SwitcherTarget::Worktree(WorktreeId::new(FEATURE))),
        0
    );
}
