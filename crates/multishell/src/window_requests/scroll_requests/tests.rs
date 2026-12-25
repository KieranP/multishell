use multishell_core::model::worktree::WorktreeId;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gpui::{AppContext, TestAppContext, VisualTestContext, WindowHandle, WindowVisibility, size};
use multishell_daemon::control::ResizablePanel;

use super::*;
use crate::files::{all_changes_scrolls, file_tab_scrolls};
use crate::files_panel::PanelPage;
use crate::scratch_project::{Scratch, git, scratch};
use crate::window_requests::tests::{TwoPanes, a_pane_in_each_worktree};
use crate::workspace::Workspace;
use crate::workspace::tests::{show_window_in, store_with_one_project, window_over};
use crate::workspace_state::change;

const FRAME: Duration = Duration::from_millis(10);
const REPOSITORY: &str = "/repos/demo";
const SIDEBAR: ScrollTarget = ScrollTarget::Panel {
    panel: ResizablePanel::Sidebar,
};
const FILES_PANEL: ScrollTarget = ScrollTarget::Panel {
    panel: ResizablePanel::FilesPanel,
};

fn half_a_second_over(target: ScrollTarget, points_per_second: f64) -> ScrollOrder {
    ScrollOrder {
        target,
        points_per_second,
        seconds: 0.5,
    }
}

struct Answering(Rc<Cell<Option<ControlReply>>>);

impl Answering {
    fn told(&self) -> Option<ControlReply> {
        self.0.take()
    }
}

fn ask(
    order: &ScrollOrder,
    is_withdrawn: impl Fn() -> bool + 'static,
    cx: &TestAppContext,
) -> Answering {
    let reply = Rc::new(Cell::new(None));
    let answer = reply.clone();
    cx.update(|cx| match wheel_over(order, cx) {
        Err(refusal) => reply.set(Some(ControlReply::refused(refusal))),
        Ok((wheel, duration)) => cx
            .spawn(async move |cx| {
                let reply = match wheel.turn_for(duration, is_withdrawn, cx).await {
                    Ok(scrolled) => json_reply(&scrolled.record()),
                    Err(refusal) => ControlReply::refused(refusal),
                };
                answer.set(Some(reply));
            })
            .detach(),
    });
    Answering(reply)
}

fn draw_a_frame(window: WindowHandle<Workspace>, cx: &mut TestAppContext) {
    cx.executor().advance_clock(FRAME);
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.simulate_next_frame(cx)
    })
    .unwrap();
    cx.run_until_parked();
}

fn scrolled(
    order: &ScrollOrder,
    window: WindowHandle<Workspace>,
    cx: &mut TestAppContext,
) -> Value {
    let answering = ask(order, || false, cx);
    for _ in 0..60 {
        draw_a_frame(window, cx);
    }
    let reply = answering.told().unwrap();
    assert_eq!(reply.refusal, None);
    serde_json::from_str(&reply.output.unwrap()).unwrap()
}

fn refusal_to_scroll(order: &ScrollOrder, cx: &TestAppContext) -> Option<ControlRefusal> {
    ask(order, || false, cx).told()?.refusal
}

fn frames(told: &Value) -> u64 {
    told["frames"].as_u64().unwrap()
}

fn sized(window: WindowHandle<Workspace>, cx: &TestAppContext) {
    let visual = VisualTestContext::from_window(window.into(), cx);
    visual.simulate_resize(size(px(1400.0), px(600.0)));
    visual.run_until_parked();
}

fn many_projects() -> (TestAppContext, WindowHandle<Workspace>) {
    let (_folder, mut store) = store_with_one_project();
    for number in 0..80 {
        store.add_project(Path::new(&format!("/repos/other-{number}")), None);
    }
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (cx, window) = window_over(store);
    sized(window, &cx);
    (cx, window)
}

fn top_of_first_project(window: WindowHandle<Workspace>, cx: &TestAppContext) -> f32 {
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    let row = visual.debug_bounds("project-row /repos/demo").unwrap();
    f32::from(row.top())
}

#[test]
fn a_scroll_turns_the_wheel_until_its_time_is_up_and_tells_how_the_frames_came() {
    let (mut cx, window) = many_projects();
    let top = top_of_first_project(window, &cx);

    let told = scrolled(&half_a_second_over(SIDEBAR, 1_000.0), window, &mut cx);

    assert_eq!(told["turns"], 62);
    assert_eq!(told["seconds"], 0.504);
    let moved = frames(&told);
    assert!((48..=50).contains(&moved), "{told}");
    for figure in ["median", "percentile95", "worst"] {
        assert_eq!(told["frameMilliseconds"][figure], 10.0, "{told}");
    }
    let gone_up = top - top_of_first_project(window, &cx);
    assert!((gone_up - 496.0).abs() < 1.0, "{gone_up}");

    scrolled(&half_a_second_over(SIDEBAR, -1_000.0), window, &mut cx);
    assert_eq!(top_of_first_project(window, &cx), top);
}

#[test]
fn a_wheel_that_moves_nothing_draws_no_frames_to_time() {
    let mut opened = pane_with_scrollback();
    let pane = half_a_second_over(
        ScrollTarget::Pane {
            id: opened.in_view.uuid(),
        },
        -1.0,
    );

    let told = scrolled(&pane, opened.window, &mut opened.cx);

    assert_eq!(told["turns"], 62);
    assert_eq!(told["frames"], 0);
    assert_eq!(told.get("frameMilliseconds"), None);
    assert_eq!(told.get("missedRefreshes"), None);
}

#[test]
fn a_frame_that_took_three_refreshes_is_the_worst_and_two_of_them_were_missed() {
    let scrolled = Scrolled {
        lasted: Duration::from_millis(60),
        turns: 4,
        frame_times: vec![FRAME, FRAME, FRAME * 3, FRAME],
        refresh: Some(FRAME),
    };

    assert_eq!(
        scrolled.record(),
        json!({
            "seconds": 0.06,
            "turns": 4,
            "frames": 4,
            "refreshMilliseconds": 10.0,
            "missedRefreshes": 2,
            "frameMilliseconds": { "median": 10.0, "percentile95": 30.0, "worst": 30.0 },
        })
    );
}

fn pane_with_scrollback() -> TwoPanes {
    let mut opened = a_pane_in_each_worktree();
    let pane = opened.in_view;
    let lines: String = (0..500).map(|line| format!("line {line}\r\n")).collect();
    opened
        .window
        .update(&mut opened.cx, |workspace, _, cx| {
            let pane = workspace.panes().read(cx).pane(pane).unwrap().clone();
            pane.update(cx, |pane, cx| {
                pane.hold_shell_for_test(cx);
                pane.print_for_test(&lines, cx);
            });
        })
        .unwrap();
    opened.cx.run_until_parked();
    opened
}

#[test]
fn a_pane_draws_a_frame_for_each_row_the_wheel_takes_it_past() {
    let mut opened = pane_with_scrollback();
    let pane = ScrollTarget::Pane {
        id: opened.in_view.uuid(),
    };
    let mut frames_at = |points_per_second| {
        let order = half_a_second_over(pane, points_per_second);
        frames(&scrolled(&order, opened.window, &mut opened.cx))
    };

    let (slow, fast) = (frames_at(-100.0), frames_at(-1_000.0));

    assert!((1..=5).contains(&slow), "{slow}");
    assert!((12..=40).contains(&fast), "{fast}");
}

#[test]
fn a_pane_out_of_view_is_refused_by_its_tab_and_one_that_is_none_by_its_own_id() {
    let opened = pane_with_scrollback();
    let over = |id| half_a_second_over(ScrollTarget::Pane { id }, 1_000.0);
    let tab = opened.cx.read(|cx| {
        let saved = saved_workspace(cx).unwrap();
        saved.tab_owning(opened.out_of_view).unwrap().id.uuid()
    });
    let missing = Uuid::from_u128(9);

    assert_eq!(
        refusal_to_scroll(&over(opened.out_of_view.uuid()), &opened.cx),
        Some(ControlRefusal::TabNotShown { id: tab })
    );
    assert_eq!(
        refusal_to_scroll(&over(missing), &opened.cx),
        Some(ControlRefusal::NoPane { id: missing })
    );
}

/// `long.txt` of 600 lines, changed throughout since its commit.
fn long_changed_file() -> (Scratch, WindowHandle<Workspace>) {
    let mut scratch = scratch();
    let repository = WorktreeId::new(&scratch.repository);
    let lines =
        |word: &str| -> String { (0..600).map(|line| format!("{word} {line}\n")).collect() };
    std::fs::write(repository.join("long.txt"), lines("was")).unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-q", "-m", "long"]);
    std::fs::write(repository.join("long.txt"), lines("is")).unwrap();
    let window = show_window_in(&mut scratch.cx);
    scratch
        .cx
        .update(|cx| change(cx, |store| store.select_worktree(Some(&repository))));
    sized(window, &scratch.cx);
    (scratch, window)
}

fn until_taken(order: &ScrollOrder, scratch: &mut Scratch) {
    let is_ready = |cx: &mut TestAppContext| {
        let place = cx.update(|cx| middle_of(order.target, cx));
        !matches!(place, Err(ControlRefusal::FileTabNotRead { .. }))
    };
    scratch.until(is_ready);
}

#[test]
fn a_file_tab_scrolls_down_its_lines() {
    let (mut scratch, window) = long_changed_file();
    let repository = WorktreeId::new(&scratch.repository);
    let tab = scratch.cx.update(|cx| {
        change(cx, |store| store.open_file_tab("long.txt", &repository))
            .flatten()
            .unwrap()
            .id
    });
    let order = half_a_second_over(ScrollTarget::Tab { id: tab.uuid() }, 4_000.0);
    until_taken(&order, &mut scratch);

    let told = scrolled(&order, window, &mut scratch.cx);

    let line = scratch.cx.read(|cx| file_tab_scrolls(cx)[&tab].line);
    assert!(line > 50, "{line}: {told}");
    assert!(frames(&told) > 40, "{told}");
}

#[test]
fn an_all_changes_tab_scrolls_down_its_files() {
    let (mut scratch, window) = long_changed_file();
    let repository = WorktreeId::new(&scratch.repository);
    let tab = scratch.cx.update(|cx| {
        change(cx, |store| store.open_all_changes_tab(&repository))
            .flatten()
            .unwrap()
            .id
    });
    let order = half_a_second_over(ScrollTarget::Tab { id: tab.uuid() }, 4_000.0);
    until_taken(&order, &mut scratch);
    let place =
        |cx: &TestAppContext| cx.read(|cx| all_changes_scrolls(cx).get(&repository).cloned());
    let has_rows = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                let area = workspace.tab_area_of(&repository, cx).unwrap();
                area.read(cx).file_content_memory(cx) > 0
            })
            .unwrap()
    };
    scratch.until(has_rows);
    let before = place(&scratch.cx);

    let told = scrolled(&order, window, &mut scratch.cx);

    assert_ne!(place(&scratch.cx), before, "{told}");
    assert!(frames(&told) > 40, "{told}");
}

#[test]
fn the_files_panel_is_refused_while_it_is_shut_and_scrolled_over_once_open() {
    let (mut scratch, window) = long_changed_file();
    let repository = scratch.repository.clone();
    for number in 0..200 {
        std::fs::write(repository.join(format!("file-{number}")), "").unwrap();
    }
    let order = half_a_second_over(FILES_PANEL, 1_000.0);
    let set_shown = |is_shown| {
        scratch
            .cx
            .update(|cx| change(cx, |store| store.set_shows_files_panel(is_shown)));
        scratch.cx.run_until_parked();
    };
    set_shown(false);
    assert_eq!(
        refusal_to_scroll(&order, &scratch.cx),
        Some(ControlRefusal::FilesPanelListsNoFiles {})
    );

    set_shown(true);
    scratch.until(|cx| {
        let rows = window.update(cx, |workspace, _, cx| {
            let panel = workspace.files_panel().clone();
            panel.update(cx, |panel, cx| panel.rows(PanelPage::Files, cx))
        });
        rows.unwrap().len() > 200
    });

    let told = scrolled(&order, window, &mut scratch.cx);
    assert!(frames(&told) > 40, "{told}");
}

#[test]
fn a_covered_window_is_refused_at_once_and_one_covered_midway_once_the_scroll_ends() {
    let (mut cx, window) = many_projects();
    let order = half_a_second_over(SIDEBAR, 1_000.0);
    let covered = Some(ControlRefusal::WindowCovered {});

    let answering = ask(&order, || false, &cx);
    draw_a_frame(window, &mut cx);
    cx.simulate_window_visibility_change(window.into(), WindowVisibility::Hidden);
    pass_half_a_second_without_a_frame(&cx);
    assert_eq!(answering.told().unwrap().refusal, covered);

    assert_eq!(refusal_to_scroll(&order, &cx), covered);
}

#[test]
fn a_window_no_display_asks_for_frames_is_covered_whatever_it_says_of_itself() {
    let (cx, _window) = many_projects();

    let answering = ask(&half_a_second_over(SIDEBAR, 1_000.0), || false, &cx);
    pass_half_a_second_without_a_frame(&cx);

    assert_eq!(
        answering.told().unwrap().refusal,
        Some(ControlRefusal::WindowCovered {})
    );
}

fn pass_half_a_second_without_a_frame(cx: &TestAppContext) {
    for _ in 0..60 {
        cx.executor().advance_clock(FRAME);
        cx.run_until_parked();
    }
}

#[test]
fn a_window_closed_midway_is_said_to_be_closed() {
    let (mut cx, window) = many_projects();
    let answering = ask(&half_a_second_over(SIDEBAR, 1_000.0), || false, &cx);
    draw_a_frame(window, &mut cx);

    window
        .update(&mut cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.executor().advance_clock(FRAME);
    cx.run_until_parked();

    assert_eq!(
        answering.told(),
        Some(ControlReply::refused(ControlRefusal::NoWindow {}))
    );
}

#[test]
fn a_helper_that_hangs_up_stops_the_wheel() {
    let (mut cx, window) = many_projects();
    let has_hung_up = Rc::new(Cell::new(false));
    let hung_up = has_hung_up.clone();
    let order = half_a_second_over(SIDEBAR, 1_000.0);
    let answering = ask(&order, move || hung_up.get(), &cx);
    for _ in 0..5 {
        draw_a_frame(window, &mut cx);
    }
    assert!(answering.told().is_none());

    has_hung_up.set(true);
    draw_a_frame(window, &mut cx);

    let told = answering.told().unwrap().output.unwrap();
    let told: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(told["turns"], 6);
}

#[test]
fn a_scroll_of_no_length_or_speed_is_refused_naming_which() {
    let (cx, _window) = many_projects();
    let refused_for = |order: ScrollOrder| match refusal_to_scroll(&order, &cx) {
        Some(ControlRefusal::InvalidValue { key, .. }) => key,
        refusal => panic!("{refusal:?}"),
    };
    let order = half_a_second_over(SIDEBAR, 1_000.0);

    assert_eq!(
        refused_for(ScrollOrder {
            seconds: 0.0,
            ..order.clone()
        }),
        "seconds"
    );
    assert_eq!(
        refused_for(ScrollOrder {
            points_per_second: 0.0,
            ..order
        }),
        "speed"
    );
}
