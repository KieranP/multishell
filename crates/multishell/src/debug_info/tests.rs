use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use gpui::{
    Entity, Modifiers, MouseExitEvent, TestAppContext, VisualTestContext, WindowHandle, point, px,
    size,
};

use super::*;
use crate::debug_tools::set_debug_tools_on;
use crate::debug_tools::tests::{
    land_samples, read_by_a_fake, sample, tally_of, thread_cpu_by_name,
};
use crate::detail_cover::shown_cover;
use crate::spoken::nodes_for_test::SpokenNodes;
use crate::window_requests::MainWindow;
use crate::workspace::Workspace;
use crate::workspace::tests::{store_with_one_project, window_over};

struct Panel {
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
    _state: tempfile::TempDir,
}

impl Panel {
    /// Over a window with the tools on, a sample a second having stood for `seconds`.
    fn opened_after(seconds: usize) -> Panel {
        let (state, store) = store_with_one_project();
        let (mut cx, window) = window_over(store);
        cx.update(|cx| cx.set_global(MainWindow(window)));
        read_by_a_fake(&mut cx);
        cx.update(|cx| set_debug_tools_on(true, cx));
        land(0..seconds, &mut cx);
        cx.update(show_debug_info);
        let cx = VisualTestContext::from_window(window.into(), &cx);
        cx.simulate_resize(size(px(1_400.0), px(1_000.0)));
        cx.run_until_parked();
        Panel {
            cx,
            window,
            _state: state,
        }
    }

    fn view(&self) -> Entity<DebugInfoView> {
        let view = self
            .window
            .read_with(&self.cx, |workspace, _| workspace.debug_info_for_test());
        view.unwrap().expect("Debug Info is not up")
    }

    fn read<T>(&self, read: impl FnOnce(&DebugInfoView) -> T) -> T {
        self.view().read_with(&self.cx, |view, _| read(view))
    }

    fn newest_runs_a_second(&self) -> f64 {
        self.read(|view| {
            let slot = view.timeline.shown_slot(None).unwrap();
            slot.runs_started_per_second
        })
    }

    fn click(&mut self, selector: &'static str) {
        let place = self.cx.debug_bounds(selector).expect(selector).center();
        self.cx.simulate_click(place, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn point_along(&mut self, chart: &'static str, share: f32) {
        let bounds = self.cx.debug_bounds(chart).expect(chart);
        let place = point(bounds.left() + bounds.size.width * share, bounds.center().y);
        self.cx
            .simulate_mouse_move(place, None, Modifiers::default());
        self.cx.run_until_parked();
    }
}

/// Each second starting as many runs as its number.
fn land(seconds: std::ops::Range<usize>, cx: &mut TestAppContext) {
    let samples = seconds
        .map(|second| {
            let mut landed = sample(second);
            landed.taken_at = SystemTime::UNIX_EPOCH + Duration::from_secs(second as u64);
            landed.runs_started = second as u64;
            landed.app_cpu_percent = Some(second as f64);
            landed.app_memory = Some(1_000 + second as u64);
            landed.thread_cpu = Some(thread_cpu_by_name(&[("main", 9), ("worker", 1)]));
            landed.runs = HashMap::from([
                ("git fast".to_owned(), tally_of(1, "/repos/demo", None)),
                ("git slow".to_owned(), tally_of(9, "/repos/demo", None)),
            ]);
            landed
        })
        .collect();
    cx.update(|cx| land_samples(samples, cx));
    cx.run_until_parked();
}

#[test]
fn the_panel_draws_every_tile_in_place_of_the_panes_two_to_a_row() {
    let mut panel = Panel::opened_after(3);

    let first = panel.cx.debug_bounds("debug-tile FrameRate").unwrap();
    let second = panel.cx.debug_bounds("debug-tile Cpu").unwrap();
    let third = panel.cx.debug_bounds("debug-tile Memory").unwrap();
    assert_eq!(first.top(), second.top());
    assert_eq!(first.size.height, second.size.height);
    assert!((first.size.width - second.size.width).abs() <= px(1.0));
    assert!(second.left() > first.right());
    assert!(third.top() > first.bottom());
    assert_eq!(panel.read(|view| view.charts.len()), 12);
}

#[test]
fn the_panel_opens_only_while_the_tools_are_on_and_goes_with_them() {
    let panel = Panel::opened_after(1);
    let mut cx = panel.cx;
    assert_eq!(
        cx.update(|_, cx| shown_cover(cx)),
        Some(DetailCover::DebugInfo)
    );

    cx.update(|_, cx| pause(None, cx));
    cx.update(|_, cx| set_debug_tools_on(false, cx));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| (shown_cover(cx), is_paused(cx))),
        (None, false)
    );
    assert!(cx.debug_bounds("debug-info").is_none());

    cx.update(|_, cx| show_debug_info(cx));
    assert_eq!(cx.update(|_, cx| shown_cover(cx)), None);
}

#[test]
fn each_sample_is_drawn_as_it_lands_and_none_while_the_panel_is_paused() {
    let mut panel = Panel::opened_after(3);
    assert_eq!(panel.newest_runs_a_second(), 2.0);
    land(3..4, &mut panel.cx);
    assert_eq!(panel.newest_runs_a_second(), 3.0);

    panel.click("segment Pause");
    land(4..8, &mut panel.cx);
    assert_eq!(panel.newest_runs_a_second(), 3.0);
    panel.click("segment 5 min");
    assert_eq!(panel.newest_runs_a_second(), 2.5);

    panel.click("segment 1 min");
    panel.click("segment Pause");
    assert_eq!(panel.newest_runs_a_second(), 7.0);
}

#[test]
fn a_pointer_over_one_chart_marks_its_second_for_them_all_until_it_leaves() {
    let mut panel = Panel::opened_after(60);

    panel.point_along("debug-chart Cpu", 0.5);
    let hovered = |panel: &Panel| panel.read(|view| view.hovered);
    assert_eq!(
        hovered(&panel),
        Some(HoveredSlot {
            chart: DebugMetric::Cpu,
            slot: 30
        })
    );
    panel.point_along("debug-chart Disk", 0.25);
    assert_eq!(hovered(&panel).unwrap().slot, 15);

    panel.point_along("debug-info-header", 0.5);
    assert_eq!(hovered(&panel), None);

    panel.point_along("debug-chart Memory", 0.5);
    panel.cx.simulate_event(MouseExitEvent::default());
    assert_eq!(hovered(&panel), None);
}

#[test]
fn another_range_lets_go_of_the_pointers_second_and_the_panel_reopens_on_the_first() {
    let mut panel = Panel::opened_after(60);
    panel.point_along("debug-chart Cpu", 0.5);
    let view = panel.view();
    panel.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.set_range(DebugRange::FifteenMinutes, cx)
        })
    });
    let shown = panel.read(|view| (view.range, view.timeline.slots.len(), view.hovered));
    assert_eq!(shown, (DebugRange::FifteenMinutes, 180, None));

    for show in [hide_debug_info, show_debug_info] {
        panel.cx.update(|_, cx| show(cx));
        panel.cx.run_until_parked();
    }
    assert_eq!(panel.read(|view| view.range), DebugRange::OneMinute);
}

#[test]
fn a_heading_sorts_its_table_and_turns_round_at_a_second_click() {
    let mut panel = Panel::opened_after(3);
    let order = |panel: &Panel| panel.read(|view| view.tables.sorted_commands_for_test());
    assert_eq!(order(&panel), ["git slow", "git fast"]);

    panel.click("cli-activity Command");
    assert_eq!(order(&panel), ["git fast", "git slow"]);
    panel.click("cli-activity Command");
    assert_eq!(order(&panel), ["git slow", "git fast"]);

    land(3..4, &mut panel.cx);
    assert_eq!(order(&panel), ["git slow", "git fast"]);
}

#[test]
fn the_memory_rows_are_read_as_the_panel_opens_and_held_while_it_is_paused() {
    let mut panel = Panel::opened_after(1);
    let app_memory = |panel: &Panel| {
        panel.read(|view| {
            view.tables
                .memory_table()
                .and_then(|table| table.app_memory)
        })
    };
    assert_eq!(app_memory(&panel), Some(1_000));

    panel.click("segment Pause");
    land(1..2, &mut panel.cx);
    assert_eq!(app_memory(&panel), Some(1_000));
    panel.click("segment 1 min");
    assert_eq!(app_memory(&panel), Some(1_000));

    panel.click("segment Pause");
    assert_eq!(app_memory(&panel), Some(1_001));
}

#[test]
fn a_click_on_a_thread_group_lists_its_threads_and_another_puts_them_away() {
    let mut panel = Panel::opened_after(1);
    let closed = panel.cx.debug_bounds("cpu-breakdown").unwrap().size.height;

    panel.click("Threads(Other)");
    let open = panel.cx.debug_bounds("cpu-breakdown").unwrap().size.height;
    assert!(open > closed);
    panel.click("Threads(Other)");
    let closed_again = panel.cx.debug_bounds("cpu-breakdown").unwrap().size.height;
    assert_eq!(closed_again, closed);
}

#[test]
fn a_narrow_panel_stacks_a_tables_rows_and_drops_its_headings() {
    let mut panel = Panel::opened_after(1);
    assert!(panel.cx.debug_bounds("cli-activity Runs").is_some());

    panel.cx.simulate_resize(size(px(900.0), px(1_000.0)));
    panel.cx.run_until_parked();
    assert!(panel.cx.debug_bounds("cli-activity").is_some());
    assert!(panel.cx.debug_bounds("cli-activity Runs").is_none());
}

#[test]
fn a_screen_reader_is_given_each_tile_heading_and_row_whole() {
    let mut panel = Panel::opened_after(3);

    let spoken = SpokenNodes::of(&mut panel.cx);
    let memory = spoken.labelled("Memory");
    assert_eq!(memory.len(), 1);
    assert_eq!(memory[0].role, "Label");
    assert!(
        memory[0].value.starts_with("0.98 KB"),
        "{}",
        memory[0].value
    );
    assert!(spoken.labels("Heading").contains(&"CPU Breakdown"));
    assert_eq!(spoken.labelled("Total, sorted descending").len(), 3);
    let row = "Other threads, 1 thread, mean 0% CPU, 3 ms CPU time, collapsed";
    assert_eq!(spoken.labelled(row)[0].role, "Button");
    let command = "git slow, 27 ms total, 3 runs · mean 9 ms · slowest 9 ms in demo";
    let values = spoken.values("Label");
    let command_row = values.iter().find(|it| it.starts_with("git slow"));
    assert!(command_row.unwrap().starts_with(command), "{command_row:?}");
}
