//! What the app's memory is held by: itself in parts, each tab with a live
//! shell, and what it started that no tab runs.

use gpui::App;
use multishell_core::model::project::Project;
use multishell_core::model::tabs::TabId;
use multishell_platform::resource_usage::{FootprintParts, ProcessUsage};

use super::sampler::{DebugSampler, PaneUsage};
use crate::tabs::pane_title;
use crate::words::t;
use crate::workspace::workspace_window;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MemoryTable {
    /// The whole footprint, the tabs' terminals included; `None` before the
    /// first sample or where the system would not say.
    pub(crate) app_memory: Option<u64>,
    /// Heaviest first.
    pub(crate) tabs: Vec<TabMemory>,
    pub(crate) unattributed: Vec<ProcessUsage>,
    pub(crate) file_tabs: FileTabMemory,
    app_parts: FootprintParts,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TabMemory {
    pub(crate) id: TabId,
    pub(crate) title: String,
    /// The project and worktree it is in.
    pub(crate) location: String,
    pub(crate) terminal_memory: Option<u64>,
    /// Heaviest first; none where its shell runs on another machine, or
    /// started since the last sample.
    pub(crate) processes: Vec<ProcessUsage>,
}

/// File and All changes tabs' text and images as the app keeps them, less
/// what drawing one adds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileTabMemory {
    pub(crate) tab_count: usize,
    pub(crate) content_memory: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppPart {
    Gpu,
    /// Less the file tabs'.
    HeapInUse,
    FileTabs,
    /// What the allocator keeps of the memory given back to it.
    FreedHeap,
    LibrariesAndOther,
}

impl TabMemory {
    /// `None` where neither its terminal nor a process was read.
    pub(crate) fn total_memory(&self) -> Option<u64> {
        if self.processes.is_empty() {
            return self.terminal_memory;
        }
        Some(self.terminal_memory.unwrap_or(0) + total_footprint(&self.processes))
    }
}

impl MemoryTable {
    /// Never below zero: a terminal's page counts at the size it was allocated.
    pub(crate) fn app_memory_outside_terminals(&self) -> Option<u64> {
        let terminals = self.tabs.iter().filter_map(|tab| tab.terminal_memory).sum();
        Some(self.app_memory?.saturating_sub(terminals))
    }

    /// The footprint and every child as measured, which the rows' own sum can
    /// pass where a terminal reads more than it occupies.
    pub(crate) fn total_memory(&self) -> Option<u64> {
        let tabs: u64 = self
            .tabs
            .iter()
            .map(|tab| total_footprint(&tab.processes))
            .sum();
        Some(self.app_memory? + tabs + total_footprint(&self.unattributed))
    }

    /// Each part is capped at what those before it left, so they add up to the app's row though
    /// read a moment apart. A part not read is left out and falls in the last.
    pub(crate) fn app_parts(&self) -> Vec<(AppPart, u64)> {
        let Some(mut left) = self.app_memory_outside_terminals() else {
            return Vec::new();
        };
        let mut take = |memory: u64| {
            let taken = memory.min(left);
            left -= taken;
            taken
        };
        let mut parts = Vec::new();
        if let Some(gpu) = self.app_parts.gpu {
            parts.push((AppPart::Gpu, take(gpu)));
        }
        let heap = self.app_parts.heap.map(|heap| {
            let held = take(heap.held);
            let in_use = heap.in_use.min(held);
            (in_use, held - in_use)
        });
        let file_tabs = (self.file_tabs.tab_count > 0).then(|| match heap {
            Some((in_use, _)) => self.file_tabs.content_memory.min(in_use),
            None => take(self.file_tabs.content_memory),
        });
        if let Some((in_use, _)) = heap {
            parts.push((AppPart::HeapInUse, in_use - file_tabs.unwrap_or(0)));
        }
        if let Some(file_tabs) = file_tabs {
            parts.push((AppPart::FileTabs, file_tabs));
        }
        if let Some((_, freed)) = heap {
            parts.push((AppPart::FreedHeap, freed));
        }
        if !parts.is_empty() {
            parts.push((AppPart::LibrariesAndOther, left));
        }
        parts
    }

    pub(crate) fn file_tab_count(&self) -> usize {
        self.file_tabs.tab_count
    }

    fn new(
        app_memory: Option<u64>,
        usage: &PaneUsage,
        mut tabs: Vec<TabMemory>,
        mut unattributed: Vec<ProcessUsage>,
        file_tabs: FileTabMemory,
    ) -> MemoryTable {
        tabs.sort_by(|a, b| (b.total_memory(), &a.title).cmp(&(a.total_memory(), &b.title)));
        sort_heaviest_first(&mut unattributed);
        MemoryTable {
            app_memory,
            tabs,
            unattributed,
            file_tabs,
            app_parts: usage.app_parts,
        }
    }
}

fn total_footprint(processes: &[ProcessUsage]) -> u64 {
    processes.iter().map(|process| process.footprint).sum()
}

fn sort_heaviest_first(processes: &mut [ProcessUsage]) {
    processes.sort_by_key(|process| (std::cmp::Reverse(process.footprint), process.pid));
}

/// From the last sample. `None` while the tools are off or the window shut.
pub(crate) fn memory_table(cx: &App) -> Option<MemoryTable> {
    let sampler = cx.try_global::<DebugSampler>()?;
    let usage = sampler.last_look();
    let saved = saved_workspace(cx)?;
    let workspace = workspace_window(cx)?.read(cx).ok()?;
    let panes = workspace.panes().read(cx);
    let mut unclaimed = usage.processes_by_pane.clone();
    let mut tabs = Vec::new();
    for tab in &saved.tabs {
        let live: Vec<_> = tab
            .session_ids()
            .into_iter()
            .filter(|&pane| panes.has_shell(pane))
            .collect();
        let Some(worktree) = saved
            .worktree(&tab.worktree_id)
            .filter(|_| !live.is_empty())
        else {
            continue;
        };
        let project = saved.project(&worktree.project_id);
        let terminals: Vec<u64> = live
            .iter()
            .filter_map(|pane| usage.terminal_memory_by_pane.get(pane).copied())
            .collect();
        let mut processes: Vec<ProcessUsage> = live
            .iter()
            .filter_map(|pane| unclaimed.remove(pane))
            .flatten()
            .collect();
        sort_heaviest_first(&mut processes);
        tabs.push(TabMemory {
            id: tab.id,
            title: pane_title(
                tab,
                saved.session(tab.focused_session_id),
                panes.summary(tab.focused_session_id),
                cx,
            ),
            location: location(
                project.map(Project::name).as_deref(),
                &display_name(saved, worktree),
            ),
            terminal_memory: (!terminals.is_empty()).then(|| terminals.iter().sum()),
            processes,
        });
    }
    // A pane closed since the sample has no tab; what it ran stays in the total.
    let mut unattributed = usage.unattributed.clone();
    unattributed.extend(unclaimed.into_values().flatten());
    let file_tabs = FileTabMemory {
        tab_count: saved.file_tabs.len() + saved.all_changes_tabs.len(),
        content_memory: workspace
            .tab_areas()
            .map(|(_, area)| area.read(cx).file_content_memory(cx))
            .sum(),
    };
    Some(MemoryTable::new(
        sampler.latest().and_then(|sample| sample.app_memory),
        usage,
        tabs,
        unattributed,
        file_tabs,
    ))
}

/// As the sidebar names a worktree, or one in no project by itself.
pub(crate) fn location(project: Option<&str>, worktree: &str) -> String {
    match project {
        Some(project) => t!("debug-location", project = project, worktree = worktree),
        None => worktree.to_owned(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use super::super::sampler::tests::process;
    use multishell_platform::resource_usage::HeapMemory;

    use super::*;

    pub(crate) fn weighing(pid: i32, footprint: u64) -> ProcessUsage {
        ProcessUsage {
            footprint,
            ..process(pid, Duration::ZERO)
        }
    }

    pub(crate) fn tab(
        title: &str,
        terminal_memory: Option<u64>,
        processes: Vec<ProcessUsage>,
    ) -> TabMemory {
        TabMemory {
            id: TabId::new(),
            title: title.to_owned(),
            location: "demo / main".to_owned(),
            terminal_memory,
            processes,
        }
    }

    pub(crate) fn table(
        app_memory: u64,
        tabs: Vec<TabMemory>,
        file_tabs: FileTabMemory,
        app_parts: FootprintParts,
    ) -> MemoryTable {
        let usage = PaneUsage {
            app_parts,
            ..PaneUsage::default()
        };
        MemoryTable::new(
            Some(app_memory),
            &usage,
            tabs,
            vec![weighing(8, 5), weighing(9, 20)],
            file_tabs,
        )
    }

    #[test]
    fn a_tabs_terminal_counts_in_its_row_and_not_the_apps_and_the_total_is_as_measured() {
        let table = table(
            1_000,
            vec![
                tab("light", Some(100), vec![weighing(1, 50)]),
                tab("heavy", Some(200), vec![weighing(2, 70)]),
                tab("away", Some(10), Vec::new()),
                tab("unknown", None, Vec::new()),
            ],
            FileTabMemory::default(),
            FootprintParts::default(),
        );

        let totals: Vec<_> = table
            .tabs
            .iter()
            .map(|tab| (tab.title.as_str(), tab.total_memory()))
            .collect();
        assert_eq!(
            totals,
            [
                ("heavy", Some(270)),
                ("light", Some(150)),
                ("away", Some(10)),
                ("unknown", None)
            ]
        );
        assert_eq!(table.app_memory_outside_terminals(), Some(690));
        assert_eq!(table.total_memory(), Some(1_000 + 120 + 25));
        assert_eq!(table.unattributed[0].pid, 9);
    }

    #[test]
    fn the_apps_parts_add_up_to_its_row_with_the_file_tabs_taken_out_of_the_heap() {
        let table = table(
            1_000,
            vec![tab("a", Some(100), Vec::new())],
            FileTabMemory {
                tab_count: 2,
                content_memory: 50,
            },
            FootprintParts {
                gpu: Some(300),
                heap: Some(HeapMemory {
                    held: 400,
                    in_use: 320,
                }),
            },
        );

        assert_eq!(
            table.app_parts(),
            [
                (AppPart::Gpu, 300),
                (AppPart::HeapInUse, 270),
                (AppPart::FileTabs, 50),
                (AppPart::FreedHeap, 80),
                (AppPart::LibrariesAndOther, 200),
            ]
        );
    }

    #[test]
    fn parts_reading_more_than_the_row_holds_are_capped_at_it() {
        let table = table(
            500,
            Vec::new(),
            FileTabMemory::default(),
            FootprintParts {
                gpu: Some(400),
                heap: Some(HeapMemory {
                    held: 400,
                    in_use: 390,
                }),
            },
        );

        assert_eq!(
            table.app_parts(),
            [
                (AppPart::Gpu, 400),
                (AppPart::HeapInUse, 100),
                (AppPart::FreedHeap, 0),
                (AppPart::LibrariesAndOther, 0),
            ]
        );
    }

    #[test]
    fn a_part_the_system_would_not_give_is_left_out_and_the_file_tabs_still_show() {
        let file_tabs = FileTabMemory {
            tab_count: 1,
            content_memory: 50,
        };
        let without_parts = table(500, Vec::new(), file_tabs, FootprintParts::default());
        assert_eq!(
            without_parts.app_parts(),
            [(AppPart::FileTabs, 50), (AppPart::LibrariesAndOther, 450)]
        );

        let without_tabs = table(
            500,
            Vec::new(),
            FileTabMemory::default(),
            FootprintParts::default(),
        );
        assert_eq!(without_tabs.app_parts(), []);
    }

    #[test]
    fn the_apps_row_stops_at_zero_where_its_terminals_read_more_than_its_footprint() {
        let table = table(
            100,
            vec![tab("a", Some(300), Vec::new())],
            FileTabMemory::default(),
            FootprintParts::default(),
        );
        assert_eq!(table.app_memory_outside_terminals(), Some(0));
        assert_eq!(table.total_memory(), Some(125));
    }
}
