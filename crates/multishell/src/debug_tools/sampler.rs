//! A look at the app each second while the debug tools are on, and what the
//! last one found under each pane.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui::{App, AppContext, AsyncApp, Global, Task};
use multishell_core::shared::id::SessionId as PaneId;
use multishell_daemon::resource_usage::{
    FootprintParts, ProcessTree, ProcessUsage, ResourceReading, read_own_resources,
};
use multishell_daemon::{DebugCounts, SessionId, SessionUsage};

use super::activity_meter::ActivityMeter;
use super::cpu_meter::CpuMeter;
use super::frame_watch::{FrameWatch, time_main_thread};
use super::history::{DebugHistory, DebugSample};
use super::thread_cpu::ThreadCpuMeter;
use crate::hosts::Hosts;
use crate::window_requests::MainWindow;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

type ReadResources = Arc<dyn Fn() -> ResourceReading + Send + Sync>;

pub(super) struct DebugSampler {
    history: DebugHistory,
    last_look: PaneUsage,
    /// Dropping it stops the sampling, a look under way included.
    run: Option<SamplingRun>,
    read_resources: ReadResources,
}

struct SamplingRun {
    meters: Meters,
    _samples: Task<()>,
    _main_thread_times: Task<()>,
}

/// What each figure is measured from.
struct Meters {
    frames: Rc<FrameWatch>,
    cpu: CpuMeter,
    threads: ThreadCpuMeter,
    activity: ActivityMeter,
    file_events: Option<u64>,
    last_sample_at: Instant,
}

/// What the last look found the panes running and holding.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PaneUsage {
    pub(super) processes_by_pane: HashMap<PaneId, Vec<ProcessUsage>>,
    /// A git, hook or `ssh` the app started, or a pane's the daemon did not name.
    pub(super) unattributed: Vec<ProcessUsage>,
    pub(super) terminal_memory_by_pane: HashMap<PaneId, u64>,
    pub(super) app_parts: FootprintParts,
}

/// A pane whose shell has started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LivePane {
    pub(crate) pane: PaneId,
    pub(crate) session: SessionId,
    /// Whether its shell runs on this machine, and so in this process's tree.
    pub(crate) is_local: bool,
    /// The window's own copy of its terminal.
    pub(crate) terminal_memory: Option<u64>,
}

struct Look {
    resources: ResourceReading,
    panes: Vec<LivePane>,
    /// `None` where this machine's daemon did not answer.
    counts: Option<DebugCounts>,
}

impl Global for DebugSampler {}

impl Default for DebugSampler {
    fn default() -> DebugSampler {
        DebugSampler {
            history: DebugHistory::default(),
            last_look: PaneUsage::default(),
            run: None,
            read_resources: Arc::new(read_own_resources),
        }
    }
}

impl DebugSampler {
    pub(super) fn frames(&self) -> Option<&FrameWatch> {
        self.run.as_ref().map(|run| &*run.meters.frames)
    }

    pub(super) fn latest(&self) -> Option<&DebugSample> {
        self.history.latest()
    }

    pub(super) fn last_look(&self) -> &PaneUsage {
        &self.last_look
    }

    fn append(&mut self, look: Look) {
        let Some(run) = &mut self.run else {
            return;
        };
        let sample = run.meters.measure(&look, self.history.next_sequence());
        self.history.append(sample);
        self.last_look = pane_usage(look);
    }
}

/// The newest `count`, oldest first.
pub(crate) fn newest_samples(count: usize, cx: &App) -> impl Iterator<Item = &DebugSample> {
    cx.try_global::<DebugSampler>()
        .into_iter()
        .flat_map(move |sampler| sampler.history.newest(count))
}

/// Looks once for what the first sample is measured from, then once a second.
pub(super) fn start(cx: &mut App) {
    let frames = Rc::new(FrameWatch::default());
    let main_thread_times = time_main_thread(frames.clone(), cx);
    let samples = cx.spawn(async move |cx| {
        let first = look(cx).await;
        cx.update_global(|sampler: &mut DebugSampler, _| {
            if let Some(run) = &mut sampler.run {
                run.meters.start_from(&first);
            }
        });
        loop {
            cx.background_executor().timer(SAMPLE_INTERVAL).await;
            let look = look(cx).await;
            cx.update_global(|sampler: &mut DebugSampler, _| sampler.append(look));
        }
    });
    cx.default_global::<DebugSampler>().run = Some(SamplingRun {
        meters: Meters::from_now(frames),
        _samples: samples,
        _main_thread_times: main_thread_times,
    });
}

pub(super) fn stop_and_clear(cx: &mut App) {
    let sampler = cx.default_global::<DebugSampler>();
    sampler.run = None;
    sampler.history.clear();
    sampler.last_look = PaneUsage::default();
}

async fn look(cx: &mut AsyncApp) -> Look {
    let (panes, client, read_resources) = cx.update(|cx| {
        let read_resources = cx.default_global::<DebugSampler>().read_resources.clone();
        (live_panes(cx), Hosts::client(None, cx), read_resources)
    });
    let counts = match client {
        Some(client) => client.read_debug_counts().await.ok(),
        None => None,
    };
    Look {
        resources: cx.background_spawn(async move { read_resources() }).await,
        panes,
        counts,
    }
}

fn live_panes(cx: &App) -> Vec<LivePane> {
    cx.try_global::<MainWindow>()
        .and_then(|main| main.0.read(cx).ok())
        .map(|workspace| workspace.panes().read(cx).live_panes(cx).collect())
        .unwrap_or_default()
}

impl Meters {
    fn from_now(frames: Rc<FrameWatch>) -> Meters {
        Meters {
            frames,
            cpu: CpuMeter::default(),
            threads: ThreadCpuMeter::default(),
            activity: ActivityMeter::default(),
            file_events: None,
            last_sample_at: Instant::now(),
        }
    }

    fn start_from(&mut self, look: &Look) {
        self.measure(look, 0);
    }

    fn measure(&mut self, look: &Look, sequence: usize) -> DebugSample {
        let resources = &look.resources;
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.last_sample_at);
        self.last_sample_at = now;
        let children = || resources.trees.iter().flat_map(|tree| &tree.processes);
        let percents = self.cpu.take_reading(
            resources.own.iter().chain(children()),
            resources.cpu_read_at,
        );
        let file_events = look.counts.as_ref().map(|counts| counts.file_events);
        let events_before = match file_events {
            Some(count) => self.file_events.replace(count),
            None => None,
        };
        DebugSample {
            sequence,
            taken_at: SystemTime::now(),
            elapsed,
            frame_rate: self.frames.take_reading(elapsed),
            app_cpu_percent: resources
                .own
                .as_ref()
                .and_then(|own| percents.get(&own.pid).copied()),
            children_cpu_percent: children()
                .filter_map(|child| percents.get(&child.pid))
                .sum(),
            thread_cpu: self
                .threads
                .take_reading(&resources.threads, resources.cpu_read_at),
            app_memory: resources.own.as_ref().map(|own| own.footprint),
            terminal_memory: terminal_memory_by_pane(&look.panes, sessions(look))
                .values()
                .sum(),
            children_memory: children().map(|child| child.footprint).sum(),
            peak_memory: resources.activity.peak_footprint,
            activity: self.activity.take_reading(&resources.activity),
            open_file_count: resources.open_file_count,
            memory_pressure: resources.memory_pressure,
            file_event_count: file_events
                .zip(events_before)
                .map(|(now, before)| now.saturating_sub(before)),
        }
    }
}

fn sessions(look: &Look) -> &[SessionUsage] {
    look.counts
        .as_ref()
        .map(|counts| counts.sessions.as_slice())
        .unwrap_or_default()
}

/// The window's copy of each terminal and, on this machine, the daemon's,
/// both being in this process. A pane neither was read for is left out.
fn terminal_memory_by_pane(panes: &[LivePane], sessions: &[SessionUsage]) -> HashMap<PaneId, u64> {
    panes
        .iter()
        .filter_map(|live| {
            let daemons = session_of(live, sessions).and_then(|session| session.terminal_memory);
            let held = [live.terminal_memory, daemons];
            held.iter()
                .any(Option::is_some)
                .then(|| (live.pane, held.into_iter().flatten().sum()))
        })
        .collect()
}

fn session_of<'a>(live: &LivePane, sessions: &'a [SessionUsage]) -> Option<&'a SessionUsage> {
    sessions
        .iter()
        .find(|usage| live.is_local && usage.session == live.session)
}

/// Each tree goes to the pane whose program is at its root.
fn pane_usage(look: Look) -> PaneUsage {
    let sessions = sessions(&look);
    let panes_by_pid: HashMap<i32, PaneId> = look
        .panes
        .iter()
        .filter_map(|live| Some((session_of(live, sessions)?.pid?, live.pane)))
        .collect();
    let terminal_memory_by_pane = terminal_memory_by_pane(&look.panes, sessions);
    let mut processes_by_pane = HashMap::new();
    let mut unattributed = Vec::new();
    for ProcessTree { root, processes } in look.resources.trees {
        match panes_by_pid.get(&root) {
            Some(&pane) => {
                processes_by_pane.insert(pane, processes);
            }
            None => unattributed.extend(processes),
        }
    }
    PaneUsage {
        processes_by_pane,
        unattributed,
        terminal_memory_by_pane,
        app_parts: look.resources.parts,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use gpui::TestAppContext;
    use multishell_daemon::resource_usage::ProcessActivity;

    use super::*;
    use crate::debug_tools::{are_debug_tools_on, set_debug_tools_on};

    const OWN_PID: i32 = 100;

    pub(crate) fn process(pid: i32, cpu_time: Duration) -> ProcessUsage {
        ProcessUsage {
            pid,
            parent: OWN_PID,
            name: format!("p{pid}"),
            footprint: 10,
            cpu_time,
        }
    }

    fn reading(trees: Vec<ProcessTree>) -> ResourceReading {
        ResourceReading {
            own: Some(ProcessUsage {
                footprint: 1_000,
                ..process(OWN_PID, Duration::ZERO)
            }),
            activity: ProcessActivity::default(),
            parts: FootprintParts::default(),
            threads: Vec::new(),
            open_file_count: Some(7),
            memory_pressure: None,
            trees,
            cpu_read_at: Instant::now(),
        }
    }

    fn tree(root: i32, children: &[i32]) -> ProcessTree {
        let processes = std::iter::once(&root)
            .chain(children)
            .map(|&pid| process(pid, Duration::ZERO))
            .collect();
        ProcessTree { root, processes }
    }

    /// Counts the looks, so a test can tell one was taken.
    fn read_by_a_fake(cx: &mut TestAppContext) -> Arc<AtomicU64> {
        let looks = Arc::new(AtomicU64::new(0));
        let counted = looks.clone();
        cx.update(|cx| {
            cx.set_global(DebugSampler {
                read_resources: Arc::new(move || {
                    counted.fetch_add(1, Ordering::Relaxed);
                    reading(Vec::new())
                }),
                ..DebugSampler::default()
            });
        });
        looks
    }

    fn pass_seconds(seconds: u32, cx: &mut TestAppContext) {
        for _ in 0..seconds {
            cx.executor().advance_clock(SAMPLE_INTERVAL);
            cx.run_until_parked();
        }
    }

    fn numbers(cx: &mut TestAppContext) -> Vec<usize> {
        cx.update(|cx| newest_samples(100, cx).map(|it| it.sequence).collect())
    }

    #[gpui::test]
    fn a_sample_is_taken_each_second_while_on_and_every_one_dropped_once_off(
        cx: &mut TestAppContext,
    ) {
        let looks = read_by_a_fake(cx);
        pass_seconds(2, cx);
        assert_eq!(looks.load(Ordering::Relaxed), 0);

        cx.update(|cx| set_debug_tools_on(true, cx));
        cx.run_until_parked();
        assert_eq!(numbers(cx), Vec::<usize>::new());
        pass_seconds(3, cx);
        assert_eq!(numbers(cx), [0, 1, 2]);

        cx.update(|cx| set_debug_tools_on(false, cx));
        let taken = looks.load(Ordering::Relaxed);
        pass_seconds(3, cx);
        assert_eq!(numbers(cx), Vec::<usize>::new());
        assert_eq!(looks.load(Ordering::Relaxed), taken);

        cx.update(|cx| set_debug_tools_on(true, cx));
        cx.run_until_parked();
        pass_seconds(1, cx);
        assert_eq!(numbers(cx), [3]);
    }

    #[gpui::test]
    fn a_look_under_way_as_the_tools_go_off_and_on_lands_nowhere(cx: &mut TestAppContext) {
        read_by_a_fake(cx);
        cx.update(|cx| set_debug_tools_on(true, cx));
        cx.run_until_parked();
        cx.executor().advance_clock(SAMPLE_INTERVAL);
        cx.update(|cx| {
            set_debug_tools_on(false, cx);
            set_debug_tools_on(true, cx);
        });
        cx.run_until_parked();

        assert_eq!(numbers(cx), Vec::<usize>::new());
        assert!(cx.update(|cx| are_debug_tools_on(cx)));
    }

    #[test]
    fn the_first_sample_after_the_first_look_has_figures_and_a_missing_one_stays_missing() {
        let look = |cpu_time, at, file_events| {
            let mut resources = reading(Vec::new());
            resources.own = Some(process(OWN_PID, cpu_time));
            resources.cpu_read_at = at;
            Look {
                resources,
                panes: Vec::new(),
                counts: Some(DebugCounts {
                    sessions: Vec::new(),
                    file_events,
                }),
            }
        };
        let start = Instant::now();
        let mut meters = Meters::from_now(Rc::default());
        meters.start_from(&look(Duration::from_secs(40), start, 900));

        let second = start + Duration::from_secs(1);
        let sample = meters.measure(&look(Duration::from_millis(40_100), second, 905), 0);

        assert_eq!(sample.app_cpu_percent, Some(10.0));
        assert_eq!(sample.file_event_count, Some(5));
        assert_eq!(sample.open_file_count, Some(7));
        assert_eq!(sample.activity.interrupt_wakeups, None);
        assert_eq!(sample.thread_cpu, None);
    }

    #[test]
    fn a_tree_goes_to_the_pane_whose_program_is_at_its_root_and_the_rest_to_none() {
        let [local, remote] = [PaneId::new(), PaneId::new()];
        let ids: [SessionId; 2] =
            [1, 2].map(|id| serde_json::from_value(serde_json::json!(id)).unwrap());
        let live = |pane, session, is_local, terminal_memory| LivePane {
            pane,
            session,
            is_local,
            terminal_memory,
        };
        let usage = |session, pid| SessionUsage {
            session,
            pid: Some(pid),
            terminal_memory: Some(30),
        };

        let found = pane_usage(Look {
            resources: reading(vec![tree(1, &[5]), tree(2, &[]), tree(3, &[6])]),
            panes: vec![
                live(local, ids[0], true, Some(4)),
                live(remote, ids[1], false, None),
            ],
            counts: Some(DebugCounts {
                sessions: vec![usage(ids[0], 1), usage(ids[1], 2)],
                file_events: 0,
            }),
        });

        let pids = |processes: &[ProcessUsage]| -> Vec<i32> {
            processes.iter().map(|it| it.pid).collect()
        };
        assert_eq!(found.processes_by_pane.len(), 1);
        assert_eq!(pids(&found.processes_by_pane[&local]), [1, 5]);
        assert_eq!(pids(&found.unattributed), [2, 3, 6]);
        assert_eq!(found.terminal_memory_by_pane, HashMap::from([(local, 34)]));
    }
}
