//! A look at the app each second while the debug tools are on, and what the
//! last one found under each pane.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui::{App, AppContext, AsyncApp, Global, Task};
use multishell_core::model::project::HostName;
use multishell_daemon::{Client, DebugCounts, SessionUsage};
use multishell_platform::resource_usage::{ResourceReading, read_own_resources};

use super::activity_meter::ActivityMeter;
use super::are_debug_tools_on;
use super::cpu_meter::CpuMeter;
use super::frame_watch::{FrameWatch, time_main_thread};
use super::history::{DebugHistory, DebugSample};
use super::pane_usage::{LivePane, PaneUsage, pane_usage, terminal_memory_by_pane};
use super::pending_work::PendingWork;
use super::run_log::{LoggedRun, RunLog, tallies_by_command};
use super::thread_cpu::ThreadCpuMeter;
use crate::hosts::Hosts;
use crate::workspace::open_workspace;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

type ReadResources = Arc<dyn Fn() -> ResourceReading + Send + Sync>;

pub(super) struct DebugSampler {
    history: DebugHistory,
    runs: RunLog,
    last_look: PaneUsage,
    /// Dropping it stops the sampling, a look under way included.
    sampling: Option<Sampling>,
    read_resources: ReadResources,
}

struct Sampling {
    meters: Meters,
    pending: PendingWork,
    /// Each away daemon's answer, which a slow link holds up past a sample.
    remote_reads: HashMap<HostName, Task<()>>,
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

struct Look {
    resources: ResourceReading,
    panes: Vec<LivePane>,
    /// `None` where this machine's daemon did not answer.
    counts: Option<DebugCounts>,
}

impl Global for DebugSampler {}

/// Told once a sample is in the history. Apart from the sampler, which marks,
/// saves and other hosts' answers change between two samples.
#[derive(Default)]
pub(crate) struct SampleLanded;

impl Global for SampleLanded {}

impl Default for DebugSampler {
    fn default() -> DebugSampler {
        DebugSampler {
            history: DebugHistory::default(),
            runs: RunLog::default(),
            last_look: PaneUsage::default(),
            sampling: None,
            read_resources: Arc::new(read_own_resources),
        }
    }
}

impl DebugSampler {
    pub(super) fn frames(&self) -> Option<&FrameWatch> {
        self.sampling
            .as_ref()
            .map(|sampling| &*sampling.meters.frames)
    }

    pub(super) fn latest(&self) -> Option<&DebugSample> {
        self.history.latest()
    }

    pub(super) fn last_look(&self) -> &PaneUsage {
        &self.last_look
    }

    fn append(&mut self, mut look: Look) {
        let Some(sampling) = &mut self.sampling else {
            return;
        };
        if let Some(counts) = &mut look.counts {
            sampling.pending.add(None, std::mem::take(&mut counts.work));
        }
        let work = sampling.pending.take();
        let sequence = self.history.next_sequence();
        self.history
            .append(sampling.meters.measure(&look, &work, sequence));
        for (host, run) in work.finished_runs {
            self.runs.append(LoggedRun {
                sample: sequence,
                host,
                run,
            });
        }
        self.last_look = pane_usage(
            &look.panes,
            sessions_of(look.counts.as_ref()),
            look.resources.trees,
            look.resources.parts,
        );
    }
}

/// The newest `count` runs, oldest first.
pub(crate) fn newest_runs(count: usize, cx: &App) -> impl Iterator<Item = &LoggedRun> {
    cx.try_global::<DebugSampler>()
        .into_iter()
        .flat_map(move |sampler| sampler.runs.newest(count))
}

/// The number of the sample `name` will be in, `None` while the tools are off.
pub(crate) fn mark_next_sample(name: String, cx: &mut App) -> Option<usize> {
    let sampler = cx.default_global::<DebugSampler>();
    sampler.sampling.as_mut()?.pending.marks.push(name);
    Some(sampler.history.next_sequence())
}

/// A state file written, from its encoding to its last byte.
pub(crate) fn note_state_save(duration: Duration, bytes_written: usize, cx: &mut App) {
    if !are_debug_tools_on(cx) {
        return;
    }
    if let Some(sampling) = &mut cx.default_global::<DebugSampler>().sampling {
        sampling
            .pending
            .state_saves
            .add(duration, bytes_written as u64);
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
            if let Some(sampling) = &mut sampler.sampling {
                sampling.meters.start_from(&first);
            }
        });
        loop {
            cx.background_executor().timer(SAMPLE_INTERVAL).await;
            let look = look(cx).await;
            cx.update_global(|sampler: &mut DebugSampler, _| sampler.append(look));
            cx.update(|cx| cx.set_global(SampleLanded));
        }
    });
    cx.default_global::<DebugSampler>().sampling = Some(Sampling {
        meters: Meters::from_now(frames),
        pending: PendingWork::default(),
        remote_reads: HashMap::new(),
        _samples: samples,
        _main_thread_times: main_thread_times,
    });
}

pub(super) fn stop_and_clear(cx: &mut App) {
    let remotes = Hosts::connected_remotes(cx);
    for client in remotes
        .into_iter()
        .map(|(_, client)| client)
        .chain(Hosts::client(None, cx))
    {
        client.end_debug_counts();
    }
    let sampler = cx.default_global::<DebugSampler>();
    sampler.sampling = None;
    sampler.history.clear();
    sampler.runs = RunLog::default();
    sampler.last_look = PaneUsage::default();
}

/// One ask at a time of each, what it tells going in whichever sample is next.
fn ask_remotes(cx: &mut App) {
    let remotes: HashMap<HostName, Client> = Hosts::connected_remotes(cx).into_iter().collect();
    let Some(sampling) = &mut cx.default_global::<DebugSampler>().sampling else {
        return;
    };
    sampling
        .pending
        .keep_hosts(|host| remotes.contains_key(host));
    sampling
        .remote_reads
        .retain(|host, read| remotes.contains_key(host) && !read.is_ready());
    let asked: Vec<(HostName, Client)> = remotes
        .into_iter()
        .filter(|(host, _)| !sampling.remote_reads.contains_key(host))
        .collect();
    for (host, client) in asked {
        let counts = client.read_debug_counts();
        let hearing = host.clone();
        let read = cx.spawn(async move |cx| {
            let Ok(counts) = counts.await else { return };
            cx.update_global(|sampler: &mut DebugSampler, _| {
                if let Some(sampling) = &mut sampler.sampling {
                    sampling.pending.add(Some(&hearing), counts.work);
                }
            });
        });
        if let Some(sampling) = &mut cx.default_global::<DebugSampler>().sampling {
            sampling.remote_reads.insert(host, read);
        }
    }
}

async fn look(cx: &mut AsyncApp) -> Look {
    let (panes, client, read_resources) = cx.update(|cx| {
        ask_remotes(cx);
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

fn sessions_of(counts: Option<&DebugCounts>) -> &[SessionUsage] {
    counts.map_or(&[], |counts| &counts.sessions)
}

fn live_panes(cx: &App) -> Vec<LivePane> {
    open_workspace(cx)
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
        self.measure(look, &PendingWork::default(), 0);
    }

    fn measure(&mut self, look: &Look, work: &PendingWork, sequence: usize) -> DebugSample {
        let resources = &look.resources;
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.last_sample_at);
        self.last_sample_at = now;
        let children = || resources.trees.iter().flat_map(|tree| &tree.processes);
        // Another host's runs are no children of this process.
        let exited = work
            .finished_runs
            .iter()
            .filter(|(host, _)| host.is_none())
            .filter_map(|(_, run)| run.exit_usage.as_ref());
        let cpu = self.cpu.take_reading(
            resources.own.iter().chain(children()),
            exited,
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
                .and_then(|own| cpu.by_pid.get(&own.pid).copied()),
            children_cpu_percent: cpu.exited
                + children()
                    .filter_map(|child| cpu.by_pid.get(&child.pid))
                    .sum::<f64>(),
            thread_cpu: self
                .threads
                .take_reading(&resources.threads, resources.cpu_read_at),
            app_memory: resources.own.as_ref().map(|own| own.footprint),
            terminal_memory: terminal_memory_by_pane(
                &look.panes,
                sessions_of(look.counts.as_ref()),
            )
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
            runs_started: work.runs_started,
            runs_under_way: work.runs_under_way(),
            runs: tallies_by_command(&work.finished_runs),
            state_reports: work.state_reports,
            state_saves: work.state_saves,
            marks: work.marks.clone(),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use gpui::{BorrowAppContext, TestAppContext};
    use multishell_daemon::RecordedWork;
    use multishell_platform::resource_usage::{
        FootprintParts, ProcessActivity, ProcessTree, ProcessUsage,
    };

    use super::super::run_log::tests::run as run_of;
    use super::*;
    use crate::debug_tools::set_debug_tools_on;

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

    /// As if each were the newest look's.
    pub(crate) fn land_samples(samples: Vec<DebugSample>, cx: &mut App) {
        for sample in samples {
            cx.update_global(|sampler: &mut DebugSampler, _| sampler.history.append(sample));
            cx.set_global(SampleLanded);
        }
    }

    /// Counts the looks, so a test can tell one was taken.
    pub(crate) fn read_by_a_fake(cx: &mut TestAppContext) -> Arc<AtomicU64> {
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

    #[gpui::test]
    fn marks_saves_and_runs_go_in_the_next_sample_alone_and_none_while_off(
        cx: &mut TestAppContext,
    ) {
        read_by_a_fake(cx);
        let save = |cx: &mut App| note_state_save(Duration::from_millis(4), 900, cx);
        cx.update(|cx| {
            save(cx);
            assert_eq!(mark_next_sample("early".to_owned(), cx), None);
            set_debug_tools_on(true, cx);
        });
        cx.run_until_parked();

        cx.update(|cx| {
            save(cx);
            assert_eq!(mark_next_sample("click".to_owned(), cx), Some(0));
            let sampling = cx.global_mut::<DebugSampler>().sampling.as_mut().unwrap();
            let work = RecordedWork {
                runs_started: 1,
                finished_runs: vec![run_of("git fetch", 30, Some(70))],
                ..RecordedWork::default()
            };
            sampling.pending.add(Some(&"build-box".to_owned()), work);
        });
        pass_seconds(2, cx);

        cx.update(|cx| {
            let samples: Vec<&DebugSample> = newest_samples(5, cx).collect();
            assert_eq!(samples[0].marks, ["click"]);
            assert_eq!(samples[0].state_saves.count, 1);
            assert_eq!(samples[0].state_saves.bytes_written, 900);
            assert_eq!(samples[0].runs["git fetch"].peak_memory, Some(70));
            assert!(samples[0].children_cpu_percent.abs() < f64::EPSILON);
            assert!(samples[1].marks.is_empty() && samples[1].runs.is_empty());
            assert_eq!(samples[1].state_saves.count, 0);
            let logged: Vec<&LoggedRun> = newest_runs(5, cx).collect();
            assert_eq!(logged.len(), 1);
            assert_eq!(logged[0].sample, 0);
            assert_eq!(logged[0].host.as_deref(), Some("build-box"));
            set_debug_tools_on(false, cx);
            assert_eq!(newest_runs(5, cx).count(), 0);
        });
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
                    file_events,
                    ..DebugCounts::default()
                }),
            }
        };
        let start = Instant::now();
        let mut meters = Meters::from_now(Rc::default());
        meters.start_from(&look(Duration::from_secs(40), start, 900));

        let second = start + Duration::from_secs(1);
        let sample = meters.measure(
            &look(Duration::from_millis(40_100), second, 905),
            &PendingWork::default(),
            0,
        );

        assert_eq!(sample.app_cpu_percent, Some(10.0));
        assert_eq!(sample.file_event_count, Some(5));
        assert_eq!(sample.open_file_count, Some(7));
        assert_eq!(sample.activity.interrupt_wakeups, None);
        assert_eq!(sample.thread_cpu, None);
    }
}
