use gpui::VisualTestContext;
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_core::model::tabs::{PaneNode, TerminalTab};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::shared::layout::SplitAxis;

use super::closing_and_quitting::one_shell_open;
use super::*;
use crate::terminal::KeybindAction;
use crate::window_requests::MainWindow;

const KEY: &str = "ctrl-b";

fn bind(keybinds: &[&str], cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        crate::terminal::change_settings_for_test(
            |settings| {
                for keybind in keybinds {
                    settings.keybinds.apply(keybind).unwrap();
                }
            },
            cx,
        );
        window.refresh();
    });
    cx.run_until_parked();
}

pub(super) struct Keyed {
    pub(super) folder: TempDir,
    pub(super) cx: VisualTestContext,
    pub(super) window: WindowHandle<Workspace>,
}

impl Keyed {
    pub(super) fn over(prepare: impl FnOnce(&mut WorkspaceStore)) -> Keyed {
        let (folder, mut store) = store_with_one_project();
        prepare(&mut store);
        store.select_worktree(Some(Path::new(REPOSITORY)));
        store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
        let (cx, window) = window_over(store);
        cx.update(|cx| {
            cx.set_global(MainWindow(window));
            crate::menus::init(cx);
        });
        let mut cx = VisualTestContext::from_window(window.into(), &cx);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        Keyed { folder, cx, window }
    }

    pub(super) fn over_tabs(count: usize) -> Keyed {
        Keyed::over(|store| {
            for _ in 0..count {
                store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
            }
        })
    }

    pub(super) fn over_one_split(axes: &[SplitAxis]) -> Keyed {
        Keyed::over(|store| {
            let tab = store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
            for axis in axes {
                store.split_focused_pane(tab.id, *axis).unwrap();
            }
        })
    }

    pub(super) fn turn_to_settings(&mut self) -> VisualTestContext {
        self.cx.update(|_, cx| crate::settings::show(None, cx));
        self.cx.run_until_parked();
        let main = self.window.window_id();
        let settings = self.cx.update(|_, cx| {
            let mut windows = cx.windows().into_iter();
            windows.find(|it| it.window_id() != main).unwrap()
        });
        let mut in_settings = VisualTestContext::from_window(settings, &self.cx);
        in_settings.update(|window, _| window.activate_window());
        in_settings.run_until_parked();
        assert!(in_settings.update(|_, cx| crate::settings::is_in_front(cx)));
        in_settings
    }

    pub(super) fn press(&mut self, action: &str) {
        bind(&[&format!("ctrl+b={action}")], &mut self.cx);
        self.cx.simulate_keystrokes(KEY);
        self.cx.run_until_parked();
    }

    fn can_run(&mut self, action: &str) -> bool {
        let pane = self.tab().focused_session_id;
        self.can_run_from(pane, action)
    }

    fn can_run_from(&mut self, pane: SessionId, action: &str) -> bool {
        let Some(KeybindAction::InWindow(action)) = KeybindAction::parse(action) else {
            panic!("{action}")
        };
        let pane = pane.uuid();
        self.cx
            .update(|_, cx| crate::window_keybinds::run(action, pane, cx))
    }

    pub(super) fn saved<R>(&mut self, read: impl FnOnce(&SavedWorkspace) -> R) -> R {
        self.cx.update(|_, cx| read(saved_workspace(cx).unwrap()))
    }

    pub(super) fn strip(&mut self) -> Vec<TabId> {
        self.saved(|workspace| {
            let group = workspace.focused_group(Path::new(REPOSITORY)).unwrap();
            group.tab_order.clone()
        })
    }

    pub(super) fn tab(&mut self) -> TerminalTab {
        self.saved(|workspace| {
            let tab = workspace.active_tab(Path::new(REPOSITORY));
            tab.unwrap().clone()
        })
    }

    fn shown(&mut self) -> usize {
        let (tab, strip) = (self.tab().id, self.strip());
        strip.iter().position(|id| *id == tab).unwrap()
    }

    fn focused(&mut self) -> usize {
        let tab = self.tab();
        let panes = tab.root.session_ids();
        let focused = |id: &SessionId| *id == tab.focused_session_id;
        panes.iter().position(focused).unwrap()
    }

    fn weights(&mut self) -> Vec<f64> {
        match self.tab().root {
            PaneNode::Split { weights, .. } => weights,
            PaneNode::Terminal(_) => Vec::new(),
        }
    }

    pub(super) fn has_keyboard_in_focused_pane(&mut self) -> bool {
        let pane = self.tab().focused_session_id;
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap();
                pane.focus_handle(cx).is_focused(window)
            })
            .unwrap()
    }
}

#[test]
fn tabs_are_opened_and_stepped_through_by_keybind() {
    let mut keyed = Keyed::over_tabs(2);
    keyed.press("new_tab");
    assert_eq!((keyed.strip().len(), keyed.shown()), (3, 2));
    for (action, shown) in [
        ("next_tab", 0),
        ("previous_tab", 2),
        ("goto_tab:2", 1),
        ("last_tab", 2),
        ("goto_tab:0", 2),
        ("goto_tab:1", 0),
        ("goto_tab:9", 2),
    ] {
        keyed.press(action);
        assert_eq!(keyed.shown(), shown, "{action}");
        assert!(keyed.has_keyboard_in_focused_pane(), "{action}");
    }
}

#[test]
fn a_tab_moves_along_its_strip_and_round_its_ends() {
    let mut keyed = Keyed::over_tabs(3);
    let [a, b, c] = keyed.strip()[..] else {
        panic!("three tabs")
    };
    for (action, strip) in [
        ("move_tab:-1", [a, c, b]),
        ("move_tab:-2", [a, b, c]),
        ("move_tab:1", [c, a, b]),
        ("move_tab:3", [c, a, b]),
        ("move_tab:-1", [a, b, c]),
    ] {
        keyed.press(action);
        assert_eq!(keyed.strip(), strip, "{action}");
        assert_eq!(keyed.tab().id, c);
    }
}

#[test]
fn a_pane_splits_right_down_or_along_its_longer_side() {
    for (action, axis) in [
        ("new_split:right", SplitAxis::Horizontal),
        ("new_split:down", SplitAxis::Vertical),
        ("new_split", SplitAxis::Horizontal),
    ] {
        let mut keyed = Keyed::over_tabs(1);
        keyed.press(action);
        let root = keyed.tab().root;
        assert_eq!(root.split_at(&[]).unwrap().0, axis, "{action}");
        assert_eq!(keyed.focused(), 1, "{action}");
        assert!(keyed.has_keyboard_in_focused_pane(), "{action}");
    }
    let mut columns = Keyed::over_one_split(&[SplitAxis::Horizontal; 3]);
    columns.press("new_split:auto");
    let root = columns.tab().root;
    assert_eq!(root.split_at(&[3]).unwrap().0, SplitAxis::Vertical);
}

#[test]
fn the_keyboard_goes_to_the_pane_beside_and_stays_where_there_is_none() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal, SplitAxis::Vertical]);
    for (action, focused) in [
        ("goto_split:up", 1),
        ("goto_split:up", 1),
        ("goto_split:left", 0),
        ("goto_split:right", 1),
        ("goto_split:bottom", 2),
        ("goto_split:next", 0),
        ("goto_split:previous", 2),
    ] {
        keyed.press(action);
        assert_eq!(keyed.focused(), focused, "{action}");
        assert!(keyed.has_keyboard_in_focused_pane(), "{action}");
    }
}

#[test]
fn a_split_is_resized_by_keybind_no_further_than_by_drag_and_made_equal_again() {
    let mut keyed = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    keyed.press("resize_split:left,40");
    let [left, right] = keyed.weights()[..] else {
        panic!("two panes")
    };
    assert!(left < right, "{left} {right}");
    keyed.press("resize_split:right,40");
    let [left, right] = keyed.weights()[..] else {
        panic!("two panes")
    };
    assert!((left - right).abs() < 1e-9, "{left} {right}");

    keyed.press("resize_split:up,40");
    let unmoved = keyed.weights();
    assert_eq!(unmoved, [left, right]);

    keyed.press("resize_split:left,9999");
    let first = keyed.tab().root.session_ids()[0];
    let narrowest = keyed
        .window
        .read_with(&keyed.cx, |workspace, cx| {
            let pane = workspace.panes().read(cx).pane(first).unwrap();
            pane.read(cx).drawn_bounds().unwrap().size.width
        })
        .unwrap();
    assert_eq!(f32::from(narrowest).round(), 80.0);
    keyed.press("equalize_splits");
    let [left, right] = keyed.weights()[..] else {
        panic!("two panes")
    };
    assert_eq!(left, right);
}

#[test]
fn a_tab_is_named_by_keybind_or_in_its_name_field() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.press("set_tab_title:build: web");
    assert_eq!(keyed.tab().custom_title.as_deref(), Some("build: web"));
    keyed.press("prompt_tab_title");
    assert!(!keyed.has_keyboard_in_focused_pane());
    keyed.cx.simulate_input("tests");
    keyed.cx.simulate_keystrokes("enter");
    assert_eq!(keyed.tab().custom_title.as_deref(), Some("tests"));
    assert!(keyed.has_keyboard_in_focused_pane());
    keyed.press("set_tab_title:");
    assert_eq!(keyed.tab().custom_title, None);
}

#[test]
fn closing_by_keybind_asks_over_a_working_agent_as_the_menu_does() {
    for (action, title, button) in [
        ("close_surface", "Close this pane?", "Close Pane"),
        ("close_tab", "Close this tab?", "Close Tab"),
        ("close_tab:this", "Close this tab?", "Close Tab"),
    ] {
        let mut open = one_shell_open(None);
        open.set_agent_working(true);
        bind(&[&format!("ctrl+b={action}")], &mut open.cx);

        open.press(KEY);
        assert_eq!(open.question().unwrap().0, title, "{action}");
        open.answer("Cancel");
        assert!(open.is_tab_open(), "{action}");
        open.press(KEY);
        open.answer(button);
        assert!(!open.is_tab_open(), "{action}");
    }
}

#[test]
fn closing_every_other_tab_has_nothing_here_to_do_it() {
    let mut keyed = Keyed::over_tabs(3);
    keyed.press("close_tab:other");
    keyed.press("close_tab:right");
    assert_eq!(keyed.strip().len(), 3);
}

#[test]
fn quitting_by_keybind_asks_while_a_shell_is_open() {
    let mut open = one_shell_open(None);
    bind(&["ctrl+b=quit"], &mut open.cx);

    open.press(KEY);
    assert_eq!(open.question().unwrap().0, "Quit Multishell?");
    open.answer("Cancel");
    assert_eq!(open.quits(), 0);
    open.press(KEY);
    open.answer("Quit");
    assert_eq!(open.quits(), 1);
}

#[test]
fn a_keybind_for_every_pane_does_what_the_window_does_once() {
    let mut keyed = Keyed::over_tabs(3);
    bind(
        &["all:ctrl+b=new_tab", "all:ctrl+g=close_surface"],
        &mut keyed.cx,
    );
    keyed.cx.simulate_keystrokes(KEY);
    assert_eq!(keyed.strip().len(), 4);
    keyed.cx.simulate_keystrokes("ctrl-g");
    assert_eq!(keyed.strip().len(), 3);
}

#[test]
fn the_window_and_the_command_palette_answer_to_keybinds() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.press("toggle_fullscreen");
    assert!(keyed.cx.update(|window, _| window.is_fullscreen()));
    keyed.press("toggle_command_palette");
    let is_open = keyed.window.read_with(&keyed.cx, |workspace, _| {
        workspace.quick_switcher().is_some()
    });
    assert!(is_open.unwrap());
}

#[test]
fn settings_open_by_keybind() {
    let mut keyed = Keyed::over_tabs(1);
    keyed.press("open_config");
    assert!(
        keyed
            .cx
            .update(|_, cx| crate::settings::is_open_for_test(cx))
    );
}

#[test]
fn rereading_the_ghostty_file_brings_back_what_it_says() {
    let mut keyed = Keyed::over_tabs(1);
    bind(&["ctrl+g=new_tab", "ctrl+b=reload_config"], &mut keyed.cx);
    keyed.cx.simulate_keystrokes("ctrl-g");
    assert_eq!(keyed.strip().len(), 2);
    keyed.cx.simulate_keystrokes(KEY);
    keyed.cx.run_until_parked();

    keyed.cx.simulate_keystrokes("ctrl-g");
    assert_eq!(keyed.strip().len(), 2);
}

#[test]
fn one_key_can_split_twice_and_the_second_split_is_of_the_new_pane() {
    let mut keyed = Keyed::over_tabs(1);
    bind(
        &["ctrl+b=new_split:right", "chain=new_split:down"],
        &mut keyed.cx,
    );
    keyed.cx.simulate_keystrokes(KEY);
    let root = keyed.tab().root;
    assert_eq!(root.split_at(&[1]).unwrap().0, SplitAxis::Vertical);
}

#[test]
fn an_action_with_nowhere_to_go_leaves_its_key_to_the_program() {
    let mut split = Keyed::over_one_split(&[SplitAxis::Horizontal]);
    for (action, performed) in [
        ("goto_split:left", true),
        ("goto_split:up", false),
        ("resize_split:up,10", false),
        ("resize_split:left,10", true),
        ("equalize_splits", true),
        ("next_tab", false),
        ("move_tab:1", false),
        ("goto_tab:0", false),
        ("new_tab", true),
    ] {
        assert_eq!(split.can_run(action), performed, "{action}");
    }
    let mut alone = Keyed::over_tabs(1);
    for action in ["goto_split:next", "goto_split:left", "equalize_splits"] {
        assert!(!alone.can_run(action), "{action}");
    }
}

#[test]
fn a_pane_without_the_keyboard_never_acts_on_the_one_that_has_it() {
    let mut keyed = Keyed::over_tabs(2);
    let behind = keyed.saved(|workspace| workspace.tabs[0].focused_session_id);
    assert!(!keyed.can_run_from(behind, "close_surface"));
    assert_eq!(keyed.strip().len(), 2);
}
