use gpui::{ClipboardItem, VisualTestContext};
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_platform::turn_keyboard_navigation_on_for_test;
use multishell_ui::components::keyboard_control::keys_for_test::{press_and_let_go, reached_by};

use super::*;
use crate::terminal::{PASTE_KEY, unsafe_paste_sheet};
use crate::words::t;

struct Pasting {
    _folder: TempDir,
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    pane: PaneId,
}

fn over_a_pane_in_front() -> Pasting {
    let (folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.update(|cx| {
        multishell_ui::key_binding::bind_keys_in(
            unsafe_paste_sheet::KEY_CONTEXT,
            unsafe_paste_sheet::shortcuts(),
            cx,
        );
    });
    cx.run_until_parked();
    window
        .update(&mut cx, |workspace, window, cx| {
            window.activate_window();
            let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
            pane.update(cx, |pane, cx| pane.print_for_test("$ ", cx));
        })
        .unwrap();
    let cx = VisualTestContext::from_window(window.into(), &cx);
    cx.run_until_parked();
    Pasting {
        _folder: folder,
        cx,
        window,
        pane,
    }
}

impl Pasting {
    fn paste(&mut self, text: &str) {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        self.cx.simulate_keystrokes(PASTE_KEY);
        self.cx.run_until_parked();
    }

    fn sheet_kind(&mut self) -> Option<PresentationKind> {
        self.window
            .update(&mut self.cx, |workspace, _, _| {
                workspace.sheet.as_ref().map(|sheet| sheet.kind)
            })
            .unwrap()
    }
}

#[test]
fn pasting_lines_asks_first_and_escape_gives_the_keyboard_back_to_the_pane() {
    let mut pasting = over_a_pane_in_front();

    pasting.paste("one line");
    assert_eq!(pasting.sheet_kind(), None);

    for _ in 0..2 {
        pasting.paste("git pull\nrm -rf build\n");
        assert_eq!(pasting.sheet_kind(), Some(PresentationKind::UnsafePaste));
        assert!(pasting.cx.debug_bounds("unsafe-paste-text").is_some());

        pasting.cx.simulate_keystrokes("escape");
        assert_eq!(pasting.sheet_kind(), None);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn cmd_period_refuses_an_unsafe_paste() {
    let mut pasting = over_a_pane_in_front();
    pasting.paste("a\nb");
    assert_eq!(pasting.sheet_kind(), Some(PresentationKind::UnsafePaste));

    pasting.cx.simulate_keystrokes("cmd-.");

    assert_eq!(pasting.sheet_kind(), None);
}

#[test]
fn space_on_a_paste_questions_cancel_gives_the_pane_the_keyboard() {
    turn_keyboard_navigation_on_for_test();
    let mut pasting = over_a_pane_in_front();
    pasting.paste("a\nb");
    let shortcuts = ShortcutOverrides::on(ShortcutPlatform::Mac);
    pasting
        .cx
        .update(|_, cx| crate::app::bind_keys(&shortcuts, &[], cx));

    let (cancel, paste) = (t!("action-cancel"), t!("paste-unsafe-paste"));
    let reached = reached_by("tab", 3, &mut pasting.cx);
    assert_eq!(reached, [cancel.clone(), paste, cancel]);
    press_and_let_go("space", &mut pasting.cx);

    assert_eq!(pasting.sheet_kind(), None);
    let pane = pasting.pane;
    let has_keyboard = pasting.window.update(&mut pasting.cx, |it, window, cx| {
        let pane = it.panes().read(cx).pane(pane).unwrap();
        pane.focus_handle(cx).is_focused(window)
    });
    assert!(has_keyboard.unwrap());
}

#[test]
fn the_paste_question_goes_when_its_pane_closes() {
    let mut pasting = over_a_pane_in_front();
    pasting.paste("a\nb");
    assert_eq!(pasting.sheet_kind(), Some(PresentationKind::UnsafePaste));

    let pane = pasting.pane;
    pasting
        .cx
        .update(|_, cx| change(cx, |store| store.close_session(pane)));
    pasting.cx.run_until_parked();

    assert_eq!(pasting.sheet_kind(), None);
}
