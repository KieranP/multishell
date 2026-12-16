use multishell_daemon::terminal_snapshot;

use super::*;

fn snapshot_showing(output: &str) -> Vec<u8> {
    let mut terminal = libghostty_vt::Terminal::new(60, 10).unwrap();
    terminal.vt_write(output.as_bytes());
    terminal_snapshot::taken_of(&mut terminal).unwrap()
}

fn output(text: &str) -> SessionUpdate {
    SessionUpdate::Output(text.as_bytes().to_vec())
}

fn text_after(updates: Vec<SessionUpdate>) -> String {
    let mut pane = PointedPane::printing("");
    pane.pane
        .window
        .update(&mut pane.pane.cx, |pane, _, cx| {
            pane.apply(updates, cx);
            pane.screen.as_ref().unwrap().text(true).unwrap()
        })
        .unwrap()
}

#[test]
fn output_sent_ahead_of_its_snapshot_is_drawn_once() {
    let early: String = (1..=12).map(|line| format!("{line}\r\n")).collect();
    let text = text_after(vec![
        output(&early),
        SessionUpdate::Snapshot(snapshot_showing(&early)),
        output("late"),
    ]);
    let drawn: Vec<&str> = text.lines().map(str::trim_end).collect();
    let once: Vec<String> = (1..=12)
        .map(|line| line.to_string())
        .chain(["late".to_owned()])
        .collect();
    assert_eq!(drawn, once);
}

#[test]
fn a_snapshot_that_cannot_be_read_leaves_a_notice_and_a_pane_that_still_draws() {
    let mut snapshot = snapshot_showing("before");
    snapshot.truncate(snapshot.len() / 2);
    for unreadable in [snapshot, b"not a snapshot".to_vec(), Vec::new()] {
        let text = text_after(vec![SessionUpdate::Snapshot(unreadable), output("$ ls")]);
        let lines: Vec<&str> = text.trim_end().lines().map(str::trim_end).collect();
        assert_eq!(lines.len(), 2, "{text:?}");
        assert!(lines[0].contains("could not bring back"), "{text:?}");
        assert_eq!(lines[1], "$ ls");
    }
}
