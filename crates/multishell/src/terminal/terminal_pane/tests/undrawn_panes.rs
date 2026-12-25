use std::time::Duration;

use multishell_test_support::scratch::write_script;
use multishell_test_support::wait::poll_until;

use super::*;
use crate::hosts::Hosts;

#[test]
fn a_pane_no_one_has_looked_at_starts_its_shell_at_800_by_600_points() {
    let mut shown = DrawnPane::new("", (None, 13.0));
    shown.cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let script = "echo started > started\nexec cat";
    let shell = write_script(script, &folder.path().join("shell")).unwrap();
    let home = ShellHome {
        directory: folder.path().to_path_buf(),
        shell: Some(shell),
        ..ShellHome::default()
    };

    shown.cx.update(Hosts::start_for_test);
    let behind = shown
        .window
        .update(&mut shown.cx, |_, window, cx| {
            cx.new(|cx| TerminalPane::new(PaneId::new(), home, RunFirst::Nothing, None, window, cx))
        })
        .unwrap();

    let is_up = poll_until(Duration::from_secs(20), || {
        shown.cx.executor().advance_clock(Duration::from_millis(20));
        shown.cx.run_until_parked();
        behind.read_with(&shown.cx, |pane, _| pane.screen.is_some())
            && folder.path().join("started").exists()
    });
    assert!(is_up);
    let cell_width = shown.cell_width();
    behind.read_with(&shown.cx, |pane, _| {
        let size = pane.screen.as_ref().unwrap().size();
        let width = f32::from(size.columns) * cell_width;
        assert!((700.0..=800.0).contains(&width), "{size:?}");
        assert_eq!(pane.drawn_bounds(), None);
    });
}
