use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use super::*;
use crate::hosts::Hosts;

#[test]
fn a_pane_no_one_has_looked_at_starts_its_shell_at_800_by_600_points() {
    let mut shown = DrawnPane::new("", (None, 13.0));
    shown.cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let shell = folder.path().join("shell");
    std::fs::write(&shell, "#!/bin/sh\necho started > started\nexec cat\n").unwrap();
    std::fs::set_permissions(&shell, PermissionsExt::from_mode(0o755)).unwrap();
    let home = ShellHome {
        directory: folder.path().to_path_buf(),
        shell: Some(shell),
        ..ShellHome::default()
    };

    shown.cx.update(Hosts::start_for_test);
    let behind = shown
        .window
        .update(&mut shown.cx, |_, window, cx| {
            cx.new(|cx| {
                TerminalPane::new(Uuid::new_v4(), home, RunFirst::Nothing, None, window, cx)
            })
        })
        .unwrap();

    let is_up = |cx: &TestAppContext| {
        behind.read_with(cx, |pane, _| pane.screen.is_some())
            && folder.path().join("started").exists()
    };
    for _ in 0..500 {
        shown.cx.executor().advance_clock(Duration::from_millis(20));
        shown.cx.run_until_parked();
        if is_up(&shown.cx) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(is_up(&shown.cx));
    let cell_width = shown.cell_width();
    behind.read_with(&shown.cx, |pane, _| {
        let size = pane.screen.as_ref().unwrap().size();
        let width = f32::from(size.columns) * cell_width;
        assert!((700.0..=800.0).contains(&width), "{size:?}");
        assert_eq!(pane.drawn_bounds(), None);
    });
}
