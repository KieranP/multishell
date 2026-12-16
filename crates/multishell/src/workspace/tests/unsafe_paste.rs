use gpui::{ClipboardItem, VisualTestContext};
use multishell_core::model::settings::ShortcutPlatform;

use super::*;
use crate::terminal::unsafe_paste_sheet;
use crate::window_requests::MainWindow;

struct Pasting {
    _folder: TempDir,
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    pane: SessionId,
}

fn over_a_pane_in_front() -> Pasting {
    let (folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.update(|cx| {
        cx.set_global(MainWindow(window));
        crate::app::bind_keys_in(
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
        self.cx
            .simulate_keystrokes(match ShortcutPlatform::CURRENT {
                ShortcutPlatform::Linux => "ctrl-shift-v",
                ShortcutPlatform::Mac => "cmd-v",
            });
        self.cx.run_until_parked();
    }

    fn sheet_shown(&mut self) -> Option<&'static str> {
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
    assert_eq!(pasting.sheet_shown(), None);

    for _ in 0..2 {
        pasting.paste("git pull\nrm -rf build\n");
        assert_eq!(pasting.sheet_shown(), Some("unsafe-paste"));
        assert!(pasting.cx.debug_bounds("unsafe-paste-text").is_some());

        pasting.cx.simulate_keystrokes("escape");
        assert_eq!(pasting.sheet_shown(), None);
    }
}

#[test]
fn the_paste_question_goes_when_its_pane_closes() {
    let mut pasting = over_a_pane_in_front();
    pasting.paste("a\nb");
    assert_eq!(pasting.sheet_shown(), Some("unsafe-paste"));

    let pane = pasting.pane;
    pasting
        .cx
        .update(|_, cx| change(cx, |store| store.close_session(pane)));
    pasting.cx.run_until_parked();

    assert_eq!(pasting.sheet_shown(), None);
}
