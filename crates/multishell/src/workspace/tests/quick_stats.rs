use std::path::Path;

use gpui::{Modifiers, VisualTestContext};

use super::*;
use crate::debug_tools::set_debug_tools_on;
use crate::debug_tools::tests::{land_samples, read_by_a_fake, sample};
use crate::spoken::nodes_for_test::SpokenNodes;
use crate::window_requests::MainWindow;
use crate::worktrees::AutoRenameState;

struct Shown {
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    _folder: TempDir,
}

impl Shown {
    fn with_tools_on() -> Shown {
        let (folder, mut store) = store_with_one_project();
        store.select_worktree(Some(Path::new(REPOSITORY)));
        let (mut cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
        read_by_a_fake(&mut cx);
        cx.update(|cx| set_debug_tools_on(true, cx));
        let cx = VisualTestContext::from_window(window.into(), &cx);
        cx.run_until_parked();
        let mut shown = Shown {
            cx,
            window,
            _folder: folder,
        };
        shown.land(0);
        shown.land(1);
        shown
    }

    fn land(&mut self, second: usize) {
        let mut landed = sample(second);
        landed.app_cpu_percent = Some(second as f64);
        self.cx.update(|_, cx| land_samples(vec![landed], cx));
        self.cx.run_until_parked();
    }

    fn sidebar_draws(&mut self, change: impl FnOnce(&mut Shown)) -> usize {
        let count = |shown: &Shown| {
            let read = |workspace: &Workspace, cx: &App| workspace.sidebar.read(cx).draw_count;
            shown.window.read_with(&shown.cx, read).unwrap()
        };
        let before = count(self);
        change(self);
        self.cx.run_until_parked();
        count(self) - before
    }

    fn quick_stats_draws(&self) -> usize {
        let read = |workspace: &Workspace, cx: &App| workspace.quick_stats.read(cx).draw_count;
        self.window.read_with(&self.cx, read).unwrap()
    }
}

#[test]
fn a_sample_redraws_the_quick_stats_and_not_the_sidebar() {
    let mut shown = Shown::with_tools_on();
    let before = shown.quick_stats_draws();
    assert_eq!(shown.sidebar_draws(|shown| shown.land(2)), 0);
    assert_eq!(shown.quick_stats_draws(), before + 1);
}

#[test]
fn a_change_the_sidebar_draws_redraws_it() {
    let mut shown = Shown::with_tools_on();
    let notified = shown.sidebar_draws(|shown| {
        let notify = |_: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| cx.notify();
        shown.window.update(&mut shown.cx, notify).unwrap();
    });
    assert!(notified > 0);
    let renamed = shown.sidebar_draws(|shown| {
        shown.cx.update(|_, cx| {
            let worktree = Path::new(FEATURE);
            crate::worktrees::set_auto_rename_state_for_test(
                worktree,
                AutoRenameState::Running,
                cx,
            );
        });
    });
    assert!(renamed > 0);
    let saved = shown.sidebar_draws(|shown| {
        shown.cx.update(|_, cx| {
            change(cx, |store| {
                store.set_custom_name(Path::new(FEATURE), Some("Search"))
            })
        });
    });
    assert!(saved > 0);
    assert_eq!(shown.sidebar_draws(|shown| shown.land(2)), 0);
}

#[test]
fn the_quick_stats_show_only_while_the_tools_are_on_and_open_debug_info() {
    let mut shown = Shown::with_tools_on();
    let spoken = SpokenNodes::of(&mut shown.cx);
    let label = "Debug Info, 1% CPU";
    assert!(spoken.labels("Button").contains(&label));

    let place = shown.cx.debug_bounds("quick-stats").unwrap().center();
    shown.cx.simulate_click(place, Modifiers::default());
    shown.cx.run_until_parked();
    let opened = shown
        .window
        .read_with(&shown.cx, |workspace, _| workspace.debug_info_for_test());
    assert!(opened.unwrap().is_some());
    let spoken = SpokenNodes::of(&mut shown.cx);
    let selected = format!("{label}, selected");
    assert!(spoken.labels("Button").contains(&&*selected));

    shown.cx.update(|_, cx| set_debug_tools_on(false, cx));
    shown.cx.run_until_parked();
    assert!(shown.cx.debug_bounds("quick-stats").is_none());
}
