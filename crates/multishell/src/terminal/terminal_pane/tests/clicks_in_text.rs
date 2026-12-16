use super::mouse_settings::{configure, right_click, selected};
use super::program_keys::ListeningProgram;
use super::*;

const ARROW_PROMPT: &str = "\x1b]133;A;cl=line\x07$ \x1b]133;B\x07";
const CURSOR_ON_THE_E_OF_HELLO: &str = "\x1b[1;4H";

fn click(pane: &mut PointedPane, column: u16) {
    pane.press(column, Modifiers::none());
    pane.release(column, Modifiers::none());
}

fn arrows(program: &mut ListeningProgram) -> (usize, usize) {
    let heard = program.heard();
    (
        heard.matches("ESC[D").count(),
        heard.matches("ESC[C").count(),
    )
}

#[test]
fn a_click_in_a_typed_command_moves_the_cursor_there_by_arrow_keys() {
    let typed = format!("{ARROW_PROMPT}hello");
    let mut program = ListeningProgram::printing(&typed);
    click(&mut program.pane, 3);
    assert_eq!(arrows(&mut program), (4, 0));

    let mut program = ListeningProgram::printing(&(typed + CURSOR_ON_THE_E_OF_HELLO));
    click(&mut program.pane, 5);
    assert_eq!(arrows(&mut program), (0, 2));
}

#[test]
fn a_click_past_a_typed_command_moves_the_cursor_to_its_end() {
    let typed = format!("{ARROW_PROMPT}hello{CURSOR_ON_THE_E_OF_HELLO}");
    let mut program = ListeningProgram::printing(&typed);

    click(&mut program.pane, 30);

    assert_eq!(arrows(&mut program), (0, 4));
}

#[test]
fn a_wide_character_in_a_command_is_passed_in_one_step() {
    let mut program = ListeningProgram::printing(&format!("{ARROW_PROMPT}a漢b"));

    click(&mut program.pane, 2);

    assert_eq!(arrows(&mut program), (3, 0));
}

#[test]
fn a_click_moves_by_the_arrows_the_programs_cursor_key_mode_asks_for() {
    let mut program = ListeningProgram::printing(&format!("{ARROW_PROMPT}hello\x1b[?1h"));

    click(&mut program.pane, 5);

    let heard = program.heard();
    assert_eq!(heard.matches("ESCOD").count(), 2, "{heard}");
}

#[test]
fn a_shell_that_takes_clicks_is_sent_the_cell_clicked() {
    for (asked, row) in [("click_events=1", 2), ("click_events=2;cl=line", 1)] {
        let prompt = format!("done\r\n\x1b]133;A;{asked}\x07$ \x1b]133;B\x07hello");
        let mut program = ListeningProgram::printing(&prompt);
        let before_the_prompt = program.pane.cell(3);
        let in_the_command = before_the_prompt + point(px(0.0), program.pane.row_height());

        for position in [in_the_command, before_the_prompt] {
            let none = Modifiers::none();
            let visual = &mut program.pane.visual;
            visual.simulate_mouse_down(position, MouseButton::Left, none);
            visual.simulate_mouse_up(position, MouseButton::Left, none);
        }

        let heard = program.heard();
        assert!(heard.contains(&format!("ESC[<0;4;{row}M")), "{heard}");
        assert_eq!(heard.matches("ESC").count(), 1, "{heard}");
    }
}

#[test]
fn a_prompt_mark_split_between_two_writes_is_read_whole() {
    let mut program = ListeningProgram::printing("\x1b]133;A;cl=l");
    program.pane.print("ine\x07$ \x1b]133;B\x1b");
    program.pane.print("\\hello");

    click(&mut program.pane, 6);

    assert_eq!(arrows(&mut program), (1, 0));
}

#[test]
fn a_click_moves_nothing_once_the_command_runs_or_where_it_ends_a_selection() {
    let running = format!("{ARROW_PROMPT}hello\x1b]133;C\x07");
    let mut program = ListeningProgram::printing(&running);
    click(&mut program.pane, 3);
    assert_eq!(arrows(&mut program), (0, 0));

    let mut program = ListeningProgram::printing(&format!("{ARROW_PROMPT}hello"));
    program.pane.press(3, Modifiers::none());
    let end = program.pane.cell(5);
    program
        .pane
        .visual
        .simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    program.pane.release(5, Modifiers::none());
    assert_eq!(arrows(&mut program), (0, 0));
}

#[test]
fn a_click_at_a_prompt_moves_nothing_where_the_ghostty_file_says_not_to() {
    let mut program = ListeningProgram::printing(&format!("{ARROW_PROMPT}hello"));
    configure(&mut program.pane, |settings| {
        settings.cursor_click_to_move = false;
    });

    click(&mut program.pane, 3);

    assert_eq!(arrows(&mut program), (0, 0));
}

#[test]
fn shift_click_extends_the_selection_to_the_cell_clicked() {
    let mut pane = PointedPane::printing("one two three");
    configure(&mut pane, |settings| {
        settings.click_repeat_interval = Some(std::time::Duration::ZERO);
    });
    pane.press(0, Modifiers::none());
    let end = pane.cell(1);
    pane.visual
        .simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    pane.release(1, Modifiers::none());

    pane.press(8, Modifiers::shift());
    pane.release(8, Modifiers::shift());

    let text = selected(&mut pane).unwrap_or_default();
    assert!(text.starts_with("one two"), "{text:?}");
}

#[test]
fn shift_click_with_nothing_selected_selects_nothing() {
    let mut pane = PointedPane::printing("one two three");
    click(&mut pane, 0);

    pane.press(8, Modifiers::shift());
    pane.release(8, Modifiers::shift());

    assert_eq!(selected(&mut pane), None);
}

#[test]
fn a_double_click_on_a_link_selects_it_all_and_beside_it_a_word() {
    let mut pane = PointedPane::printing(LINK_LINE);
    click(&mut pane, LINK_COLUMN);
    click(&mut pane, LINK_COLUMN);
    let link = selected(&mut pane);

    let mut pane = PointedPane::printing(LINK_LINE);
    click(&mut pane, PLAIN_COLUMN);
    click(&mut pane, PLAIN_COLUMN);

    assert_eq!(link.as_deref(), Some("https://example.com"));
    assert_eq!(selected(&mut pane).as_deref(), Some("see"));
}

#[test]
fn a_triple_click_with_the_link_key_selects_a_commands_whole_output() {
    let output = "\x1b]133;C\x07first line\r\nsecond line\r\n\x1b]133;D\x07";
    let mut pane = PointedPane::printing(&format!("{output}{ARROW_PROMPT}"));
    let link_key = pane.link_key();

    for _ in 0..3 {
        pane.press(1, link_key);
        pane.release(1, link_key);
    }

    let text = selected(&mut pane).unwrap_or_default();
    assert_eq!(text.trim_end(), "first line\nsecond line");
}

#[test]
fn a_right_click_with_the_link_key_selects_the_link_under_it() {
    let mut pane = PointedPane::printing(LINK_LINE);
    let link_key = pane.link_key();
    let position = pane.cell(LINK_COLUMN);

    pane.visual
        .simulate_mouse_down(position, MouseButton::Right, link_key);
    pane.visual
        .simulate_mouse_up(position, MouseButton::Right, link_key);
    let with_key = selected(&mut pane);
    pane.pane.press(KeybindAction::SelectAll);
    click(&mut pane, PLAIN_COLUMN);
    right_click(&mut pane, LINK_COLUMN);

    assert_eq!(with_key.as_deref(), Some("https://example.com"));
    assert_ne!(selected(&mut pane), with_key);
}
