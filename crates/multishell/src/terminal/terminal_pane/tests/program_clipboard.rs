use gpui::{ClipboardItem, ImageFormat};
use multishell_daemon::ClipboardRequest;
use multishell_terminal::config::ClipboardAccess;
use multishell_terminal::frame::FrameCursorShape;

use super::dropped_files::FilesOverPane;
use super::pasted_images::PaneWithDrops;
use super::*;

const READ: &str = "\x1b]52;c;?\x07";
const WRITE: &str = "\x1b]52;c;ZnJvbSBhIHByb2dyYW0=\x07";

fn print_asking(files: &mut FilesOverPane, reads_contents: bool, output: &str) {
    let request = ClipboardRequest {
        reads_contents,
        lists_types: false,
    };
    let updates = vec![
        SessionUpdate::ClipboardRequested(request),
        SessionUpdate::Output(output.as_bytes().to_vec()),
    ];
    files
        .pane
        .window
        .update(&mut files.pane.cx, |pane, _, cx| pane.apply(updates, cx))
        .unwrap();
}

fn allow_reads(files: &mut FilesOverPane) {
    files.change(|pane| pane.settings.clipboard_read = ClipboardAccess::Allow);
}

fn clipboard_of(files: &FilesOverPane) -> Option<String> {
    files.pane.cx.read_from_clipboard()?.text()
}

#[test]
fn a_programs_read_the_ghostty_file_does_not_allow_is_answered_with_nothing() {
    let mut files = FilesOverPane::of_a_live_pane();
    files
        .pane
        .cx
        .write_to_clipboard(ClipboardItem::new_string("hello".to_owned()));

    print_asking(&mut files, true, READ);

    let typed = files.typed_before_end();
    assert!(typed.contains("]52;c;"), "{typed:?}");
    assert!(!typed.contains("aGVsbG8="), "{typed:?}");
}

#[test]
fn a_programs_read_of_an_allowed_clipboard_is_sent_its_text() {
    let mut files = FilesOverPane::of_a_live_pane();
    files
        .pane
        .cx
        .write_to_clipboard(ClipboardItem::new_string("hello".to_owned()));
    allow_reads(&mut files);

    print_asking(&mut files, true, READ);

    let typed = files.typed_before_end();
    assert!(typed.contains("]52;c;aGVsbG8="), "{typed:?}");
}

#[test]
fn a_programs_read_hands_back_the_file_the_users_paste_saved_and_saves_none_itself() {
    let mut pane = PaneWithDrops::new(FilesOverPane::of_a_live_pane());
    allow_reads(&mut pane.files);
    pane.copy(&[(ImageFormat::Png, b"a png")], None);

    print_asking(&mut pane.files, true, READ);
    let saved_by_the_read = pane.saved();
    pane.paste();
    print_asking(&mut pane.files, true, READ);

    assert!(saved_by_the_read.is_empty());
    let saved = pane.saved();
    assert_eq!(saved.len(), 1);
    let typed = pane.typed_before_end();
    let handed_back = typed.rsplit_once("]52;c;").unwrap().1;
    let encoded: String = handed_back
        .chars()
        .take_while(|it| it.is_ascii_alphanumeric() || "+/=".contains(*it))
        .collect();
    assert!(encoded.len() > saved[0].as_os_str().len(), "{typed:?}");
}

#[test]
fn a_programs_write_reaches_the_clipboard_unless_the_ghostty_file_refuses_it() {
    let mut files = FilesOverPane::of_a_live_pane();
    files.change(|pane| pane.settings.clipboard_write = ClipboardAccess::Ask);
    print_asking(&mut files, false, WRITE);
    let refused = clipboard_of(&files);
    files.change(|pane| pane.settings.clipboard_write = ClipboardAccess::Allow);

    print_asking(&mut files, false, WRITE);

    assert_eq!(refused, None);
    assert_eq!(clipboard_of(&files).as_deref(), Some("from a program"));
}

#[test]
fn a_programs_write_of_nothing_leaves_nothing_to_paste() {
    let mut files = FilesOverPane::of_a_live_pane();
    let hello = ClipboardItem::new_string("hello".to_owned());
    files.pane.cx.write_to_clipboard(hello);

    print_asking(&mut files, false, "\x1b]52;c;\x07");

    let left = files.pane.cx.read_from_clipboard();
    let entries = left.map(|item| item.entries).unwrap_or_default();
    assert_eq!(entries, []);
    assert!(
        files
            .pane
            .cx
            .read(multishell_ui::clipboard::has_nothing_to_paste)
    );
}

#[test]
fn a_write_another_app_was_asked_to_make_is_not_made_here_too() {
    let mut files = FilesOverPane::of_a_live_pane();
    files
        .pane
        .window
        .update(&mut files.pane.cx, |pane, _, cx| {
            pane.print_for_test(WRITE, cx);
        })
        .unwrap();
    assert_eq!(clipboard_of(&files), None);
}

#[test]
fn a_paste_into_a_program_that_hears_of_pastes_types_none_of_the_text() {
    let mut files = FilesOverPane::of_a_live_pane();
    files
        .pane
        .cx
        .write_to_clipboard(ClipboardItem::new_string("two\nlines".to_owned()));
    print_asking(&mut files, false, "\x1b[?5522h");

    files.pane.press(KeybindAction::PasteFromClipboard);

    let typed = files.typed_before_end();
    assert!(typed.contains("]5522;"), "{typed:?}");
    assert!(!typed.contains("lines"), "{typed:?}");
}

#[test]
fn a_password_prompt_turns_the_cursor_to_a_lock_until_it_goes() {
    let mut files = FilesOverPane::of_a_live_pane();
    let mut shape_where = |is_up| {
        files
            .pane
            .window
            .update(&mut files.pane.cx, |pane, _, cx| {
                pane.apply(vec![SessionUpdate::PasswordPrompt(is_up)], cx);
                let screen = pane.screen.as_mut().unwrap();
                screen.frame().cursor.unwrap().shape
            })
            .unwrap()
    };
    assert_eq!(shape_where(true), FrameCursorShape::Lock);
    assert_ne!(shape_where(false), FrameCursorShape::Lock);
}

#[test]
fn a_theme_chosen_while_a_program_runs_is_what_it_is_told_on_asking() {
    let mut files = FilesOverPane::of_a_live_pane();
    let light = multishell_ui::theme::base_theme(false);
    files
        .pane
        .window
        .update(&mut files.pane.cx, |pane, _, cx| {
            pane.set_theme(light, cx);
            pane.send(b"\x1b[?996n\n".to_vec());
        })
        .unwrap();
    files.pane.cx.run_until_parked();

    let heard = files.session.as_ref().unwrap().echoed_through("997;2n");

    assert!(heard.contains("997;2n"), "{heard:?}");
}
