use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use libghostty_vt::fmt::Format;
use multishell_platform::default_application_opens_for_test;
use multishell_terminal::config::{FileUse, WrittenFile, WrittenPart};
use multishell_test_support::scratch::scratch_dir;

use super::program_keys::ListeningProgram;
use super::*;
use crate::drops_directory::DropsDirectory;

impl PointedPane {
    fn run(&mut self, keybind: &str) -> bool {
        let action = KeybindAction::parse(keybind).unwrap();
        let performed = self
            .pane
            .window
            .update(&mut self.pane.cx, |pane, window, cx| {
                pane.run_keybind(action, InputSource::User, window, cx)
            });
        self.visual.run_until_parked();
        performed.unwrap()
    }

    fn copied(&mut self) -> Option<String> {
        self.visual.read_from_clipboard()?.text()
    }

    fn read<R>(&mut self, read: impl FnOnce(&mut TerminalPane) -> R) -> R {
        let window = &self.pane.window;
        window
            .update(&mut self.pane.cx, |pane, _, _| read(pane))
            .unwrap()
    }

    fn find_text(&mut self) -> Option<String> {
        self.read(|pane| pane.find_bar_report().map(|bar| bar.text))
    }

    fn top_row(&mut self) -> Option<u32> {
        self.read(|pane| pane.screen.as_ref()?.top_row_in_view())
    }
}

fn numbered_lines(count: usize) -> String {
    (1..=count).map(|line| format!("line {line}\r\n")).collect()
}

#[test]
fn text_from_a_keybind_scrolls_to_where_it_goes() {
    let mut pane = PointedPane::printing(&numbered_lines(40));
    let bottom = pane.top_row();
    for keybind in ["text:x", "csi:A", "cursor_key:a,b"] {
        pane.run("scroll_to_top");
        assert_eq!(pane.top_row(), Some(0));
        assert!(pane.run(keybind));
        assert_eq!(pane.top_row(), bottom, "{keybind}");
    }
}

#[test]
fn a_cursor_key_follows_the_mode_the_program_set() {
    let mut program = ListeningProgram::printing("");
    program.pane.run("cursor_key:normal,application");
    program.pane.print("\x1b[?1h");
    program.pane.run("cursor_key:normal,application");

    let heard = program.heard();
    assert!(heard.contains("normalapplicationthe end"), "{heard}");
}

#[test]
fn a_selection_is_copied_with_its_colours_only_where_asked() {
    let mut pane = PointedPane::printing("\x1b[31mred\x1b[0m");
    assert!(!pane.run("copy_to_clipboard:vt"));
    pane.run("select_all");

    assert!(pane.run("copy_to_clipboard:html"));
    assert_eq!(pane.copied().unwrap().trim_end(), "red");
    assert!(pane.run("copy_to_clipboard:vt"));
    let copied = pane.copied().unwrap();
    assert!(copied.contains("\x1b["), "{copied:?}");
    assert!(copied.contains("red"), "{copied:?}");
}

#[test]
fn a_link_is_copied_from_under_the_pointer() {
    let mut pane = PointedPane::printing("see https://example.com/page now");
    let link_key = pane.link_key();
    pane.hover(0, link_key);
    assert!(!pane.run("copy_url_to_clipboard"));

    pane.hover(8, link_key);
    assert!(pane.run("copy_url_to_clipboard"));
    assert_eq!(pane.copied().as_deref(), Some("https://example.com/page"));
}

#[test]
fn a_title_is_copied_once_there_is_one() {
    let mut pane = PointedPane::printing("");
    assert!(!pane.run("copy_title_to_clipboard"));
    pane.read(|pane| pane.summary.title = Some("vim notes".to_owned()));

    assert!(pane.run("copy_title_to_clipboard"));
    assert_eq!(pane.copied().as_deref(), Some("vim notes"));
}

#[test]
fn a_font_size_set_by_key_stays_within_ghosttys_limits() {
    let mut pane = DrawnPane::new("", (None, 13.0));
    pane.press(KeybindAction::SetFontSize(20.0));
    assert_eq!(pane.cell_width(), 12.0);
    pane.press(KeybindAction::SetFontSize(999.0));
    assert_eq!(pane.cell_width(), 255.0 * 12.0 / 20.0);
}

#[test]
fn the_search_actions_act_only_where_there_is_something_to_find() {
    let mut pane = PointedPane::printing("one two one");
    assert!(!pane.run("navigate_search:next"));
    assert!(!pane.run("end_search"));
    assert!(!pane.run("search:"));
    assert!(!pane.run("search_selection"));

    assert!(pane.run("search:one"));
    assert_eq!(pane.find_text().as_deref(), Some("one"));
    assert!(pane.run("navigate_search:next"));
    assert!(pane.run("search:"));
    assert_eq!(pane.find_text(), None);

    pane.run("select_all");
    assert!(pane.run("search_selection"));
    assert_eq!(pane.find_text().as_deref(), Some("one two one"));
    assert!(pane.run("end_search"));
    assert_eq!(pane.find_text(), None);
}

const DROPS: &str = "Application Support";

struct WritingPane {
    program: ListeningProgram,
    scratch: TempDir,
}

impl WritingPane {
    fn printing(output: &str) -> WritingPane {
        let program = ListeningProgram::printing(output);
        let scratch = scratch_dir("written");
        let drops = DropsDirectory(scratch.path().join(DROPS));
        program.pane.pane.cx.update(|cx| cx.set_global(drops));
        WritingPane { program, scratch }
    }

    fn written(&self) -> Vec<PathBuf> {
        let entries = |folder: &Path| {
            let entries = std::fs::read_dir(folder).into_iter().flatten();
            entries
                .map(|entry| entry.unwrap().path())
                .collect::<Vec<_>>()
        };
        let folders = entries(&self.scratch.path().join(DROPS));
        folders.iter().flat_map(|folder| entries(folder)).collect()
    }
}

#[test]
fn the_screen_is_written_to_a_file_only_its_user_reads_and_its_path_copied() {
    let mut pane = WritingPane::printing("one\r\ntwo");
    assert!(pane.program.pane.run("write_screen_file:copy"));

    let copied = pane.program.pane.copied().unwrap();
    assert_eq!(pane.written(), [PathBuf::from(&copied)]);
    assert!(copied.ends_with("/screen.txt"), "{copied}");
    let text = std::fs::read_to_string(&copied).unwrap();
    let lines: Vec<_> = text.lines().map(str::trim_end).take(2).collect();
    assert_eq!(lines, ["one", "two"]);
    let mode = std::fs::metadata(&copied).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_written_files_path_is_typed_or_the_file_opened() {
    let mut pane = WritingPane::printing("one");
    pane.program.pane.run("write_screen_file:open,html");
    let opened = default_application_opens_for_test(&pane.program.pane.pane.cx.app.borrow());
    assert_eq!(opened, pane.written());
    assert!(opened[0].ends_with("screen.html"));

    pane.program.pane.run("write_screen_file:paste");
    let heard = pane.program.heard().replace("\r\n", "");
    let written = pane.written();
    let text = written.iter().find(|it| it.ends_with("screen.txt"));
    let typed = format!("'{}'the end", text.unwrap().display());
    assert!(heard.contains(&typed), "{heard}");
}

#[test]
fn with_nothing_selected_no_file_is_written() {
    let mut pane = WritingPane::printing("one");
    let file = WrittenFile {
        part: WrittenPart::Selection,
        format: Format::Plain,
        then: FileUse::CopyPath,
    };
    pane.program.pane.pane.press(KeybindAction::WriteFile(file));
    assert_eq!(pane.written(), Vec::<PathBuf>::new());
}
