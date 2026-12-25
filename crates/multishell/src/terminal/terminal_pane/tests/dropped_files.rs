use gpui::{ClipboardEntry, ClipboardItem, ExternalPaths, FileDropEvent};
use multishell_daemon::control::ControlKey;

use super::*;
use crate::terminal::PASTE_KEY;

pub(super) struct FilesOverPane {
    pub(super) pane: DrawnPane,
    pub(super) session: Option<DaemonSession>,
}

impl FilesOverPane {
    pub(super) fn of_a_live_pane() -> FilesOverPane {
        let mut pane = DrawnPane::new("", (None, 13.0));
        let session = Some(DaemonSession::opened_in(&mut pane));
        FilesOverPane { pane, session }
    }

    pub(super) fn of_a_pane_with_no_shell() -> FilesOverPane {
        FilesOverPane {
            pane: DrawnPane::new("", (None, 13.0)),
            session: None,
        }
    }

    pub(super) fn with_claude_in(directory: &str) -> FilesOverPane {
        let mut files = FilesOverPane::of_a_live_pane();
        files.change(|pane| {
            pane.home.directory = PathBuf::from(directory);
            pane.summary.agent = Some("claude".to_owned());
        });
        files
    }

    pub(super) fn change(&mut self, change: impl FnOnce(&mut TerminalPane)) {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, _, _| change(pane))
            .unwrap();
    }

    fn visual(&mut self) -> VisualTestContext {
        let visual = VisualTestContext::from_window(self.pane.window.into(), &self.pane.cx);
        visual.run_until_parked();
        visual
    }

    fn drag_in(&mut self, paths: &[&str]) {
        let position = point(px(40.0), px(40.0));
        let paths = external(paths);
        self.visual()
            .simulate_event(FileDropEvent::Entered { position, paths });
    }

    fn drop_in(&mut self, paths: &[&str]) {
        self.drag_in(paths);
        let position = point(px(40.0), px(40.0));
        self.visual()
            .simulate_event(FileDropEvent::Submit { position });
    }

    fn is_bordered(&mut self) -> bool {
        self.visual().update(|window, cx| {
            let highlight = cx.global::<Appearance>().theme.interface_color(
                multishell_ui::theme::InterfaceColorKey::Selection,
                multishell_ui::theme::InterfaceSection::TerminalTab,
            );
            let mut strips = window
                .painted_quads()
                .into_iter()
                .filter(|quad| quad.border_color == highlight)
                .peekable();
            let thickness = px(2.0).scale(window.scale_factor());
            strips.peek().is_some()
                && strips.all(|strip| {
                    let drawn = strip.content_mask.bounds.size;
                    drawn.width.min(drawn.height) == thickness
                })
        })
    }

    fn has_keyboard(&mut self) -> bool {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, window, _| {
                pane.focus_handle.is_focused(window)
            })
            .unwrap()
    }

    fn copy(&mut self, paths: &[&str], text: &str) {
        let mut item = ClipboardItem::new_string(text.to_owned());
        item.entries
            .insert(0, ClipboardEntry::ExternalPaths(external(paths)));
        self.pane.cx.write_to_clipboard(item);
    }

    pub(super) fn press_paste_from_helper(&mut self) {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, window, cx| {
                pane.press_from_helper(&[ControlKey::parse(PASTE_KEY).unwrap()], window, cx)
            })
            .unwrap();
    }

    pub(super) fn typed_before_end(&mut self) -> String {
        self.pane
            .window
            .update(&mut self.pane.cx, |pane, window, cx| {
                pane.type_from_helper("end", false, window, cx)
            })
            .unwrap();
        let session = self.session.as_ref().unwrap();
        session.echoed_through("end");
        let whole_line = session.echoed_through("end");
        whole_line.split_once("end").unwrap().0.to_owned()
    }
}

fn external(paths: &[&str]) -> ExternalPaths {
    ExternalPaths(paths.iter().map(PathBuf::from).collect())
}

#[test]
fn files_dropped_on_a_shell_are_typed_quoted_with_a_space_after_and_take_the_keyboard() {
    let mut files = FilesOverPane::of_a_live_pane();
    assert!(!files.has_keyboard());

    files.drop_in(&["/drops/a.md", "/drops/shot one.png"]);

    assert!(files.has_keyboard());
    let typed = files.typed_before_end();
    assert!(
        typed.ends_with("/drops/a.md '/drops/shot one.png' "),
        "{typed:?}"
    );
}

#[test]
fn files_dropped_on_an_agent_are_mentioned_from_where_it_said_it_runs() {
    let mut files = FilesOverPane::with_claude_in("/repos/demo");
    files.drop_in(&["/repos/demo/app/a.rs"]);
    files.change(|pane| pane.agent_directory = Some(PathBuf::from("/repos/demo/app")));
    files.drop_in(&["/repos/demo/app/a.rs"]);

    let typed = files.typed_before_end();
    assert!(typed.ends_with("@app/a.rs @a.rs "), "{typed:?}");
}

#[test]
fn an_agent_moving_directory_redraws_nothing() {
    let mut files = FilesOverPane::of_a_live_pane();
    let pane = files.pane.window.root(&mut files.pane.cx).unwrap();
    let (sender, redraws) = std::sync::mpsc::channel();
    let _observed = files
        .pane
        .cx
        .update(|cx| cx.observe(&pane, move |_, _| sender.send(()).unwrap()));
    let moved = SessionUpdate::AgentDirectoryMoved(Some(PathBuf::from("/repos/demo/app")));

    pane.update(&mut files.pane.cx, |pane, cx| pane.apply(vec![moved], cx));
    files.pane.cx.run_until_parked();
    assert_eq!(redraws.try_iter().count(), 0);
    assert_eq!(
        pane.read_with(&files.pane.cx, |pane, _| pane.agent_directory.clone()),
        Some(PathBuf::from("/repos/demo/app"))
    );

    let summary = SessionUpdate::Changed(SessionSummary::default());
    pane.update(&mut files.pane.cx, |pane, cx| pane.apply(vec![summary], cx));
    files.pane.cx.run_until_parked();
    assert_ne!(redraws.try_iter().count(), 0);
}

#[test]
fn a_file_dropped_on_an_agent_on_another_host_is_mentioned_by_its_whole_path() {
    let mut files = FilesOverPane::with_claude_in("/repos/demo");
    files.change(|pane| pane.home.host = Some("build.example".into()));
    files.drop_in(&["/repos/demo/a.rs"]);

    let typed = files.typed_before_end();
    assert!(typed.ends_with("@/repos/demo/a.rs "), "{typed:?}");
}

#[test]
fn a_drop_with_every_name_left_out_types_nothing_and_takes_no_keyboard() {
    let mut files = FilesOverPane::of_a_live_pane();

    files.drop_in(&["/drops/two\nlines.md"]);

    assert!(!files.has_keyboard());
    assert!(!files.typed_before_end().contains("drops"));
}

#[test]
fn a_pane_is_bordered_while_files_are_over_it_and_not_once_they_leave_or_land() {
    let mut files = FilesOverPane::of_a_live_pane();
    assert!(!files.is_bordered());

    files.drag_in(&["/drops/a.md"]);
    assert!(files.is_bordered());
    files.visual().simulate_event(FileDropEvent::Exited);
    assert!(!files.is_bordered());

    files.drop_in(&["/drops/a.md"]);
    assert!(!files.is_bordered());
}

#[test]
fn a_pane_with_no_shell_yet_offers_no_drop() {
    let mut files = FilesOverPane::of_a_pane_with_no_shell();

    files.drag_in(&["/drops/a.md"]);

    assert!(!files.is_bordered());
}

#[test]
fn copied_files_paste_as_a_drop_words_them_with_no_space_after() {
    let mut files = FilesOverPane::with_claude_in("/repos/demo");
    files.copy(&["/repos/demo/a b.rs"], "a b.rs");

    files.pane.press(KeybindAction::PasteFromClipboard);

    let typed = files.typed_before_end();
    assert!(typed.ends_with(r"@a\ b.rs"), "{typed:?}");
}

#[test]
fn a_paste_key_the_helper_presses_types_copied_files_as_quoted_paths_at_an_agent_too() {
    let mut files = FilesOverPane::with_claude_in("/repos/demo");
    files.copy(&["/repos/demo/a b.rs"], "a b.rs");

    files.press_paste_from_helper();

    let typed = files.typed_before_end();
    assert!(typed.ends_with("'/repos/demo/a b.rs'"), "{typed:?}");
}

#[test]
fn copied_files_all_left_out_paste_nothing_though_their_names_are_beside_them() {
    let mut files = FilesOverPane::of_a_live_pane();
    files.copy(&["/drops/two\nlines.md"], "lines.md");

    files.pane.press(KeybindAction::PasteFromClipboard);

    assert!(!files.typed_before_end().contains("lines"));
}
