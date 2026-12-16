//! The tables under the tiles: what each was last read as, how it is sorted and
//! which of its rows are open, until Debug Info is shut.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use gpui::{AnyElement, App, Entity, Window, prelude::*};
use multishell_core::model::project::Project;
use multishell_core::model::workspace::Workspace as SavedWorkspace;

use super::DebugInfoView;
use super::app_activity_rows::{
    AppActivityColumn, AppActivityRow, app_activity_rows, app_activity_table,
};
use super::cli_activity_rows::{
    CliActivityColumn, CliActivityRow, cli_activity_rows, cli_activity_table,
};
use super::memory_rows::{MemoryColumn, MemoryRow, memory_breakdown, memory_rows};
use super::range::DebugRange;
use super::table::{TableLook, table_block};
use super::table_rows::OpenableRow;
use super::table_sort::TableSort;
use super::thread_rows::{
    ThreadColumn, ThreadGroupRow, cpu_breakdown, sort_thread_groups, thread_groups,
};
use crate::debug_tools::{DebugSample, MemoryTable, RunPlace, location};
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

pub(super) struct DebugTables {
    thread_sort: TableSort<ThreadColumn>,
    threads: Vec<ThreadGroupRow>,
    memory_sort: TableSort<MemoryColumn>,
    /// The last second's, whatever the range.
    memory_table: Option<MemoryTable>,
    memory: Vec<MemoryRow>,
    app_activity_sort: TableSort<AppActivityColumn>,
    app_activity: Vec<AppActivityRow>,
    cli_activity_sort: TableSort<CliActivityColumn>,
    cli_activity: Vec<CliActivityRow>,
    expanded: HashSet<OpenableRow>,
}

impl DebugTables {
    pub(super) fn new() -> DebugTables {
        DebugTables {
            thread_sort: TableSort::by(ThreadColumn::CpuTime),
            threads: Vec::new(),
            memory_sort: TableSort::by(MemoryColumn::TotalMemory),
            memory_table: None,
            memory: Vec::new(),
            app_activity_sort: TableSort::by(AppActivityColumn::TotalDuration),
            app_activity: Vec::new(),
            cli_activity_sort: TableSort::by(CliActivityColumn::TotalDuration),
            cli_activity: Vec::new(),
            expanded: HashSet::new(),
        }
    }

    pub(super) fn memory_table(&self) -> Option<&MemoryTable> {
        self.memory_table.as_ref()
    }

    /// `samples` are the newest the range covers.
    pub(super) fn read_samples(&mut self, samples: &[&DebugSample], cx: &App) {
        self.threads = thread_groups(samples, self.thread_sort);
        self.app_activity = app_activity_rows(samples, self.app_activity_sort);
        let locations = saved_workspace(cx)
            .map(worktree_locations)
            .unwrap_or_default();
        let location_of = |place: &RunPlace| location_of(place, &locations);
        self.cli_activity = cli_activity_rows(samples, &location_of, self.cli_activity_sort);
    }

    pub(super) fn show_memory(&mut self, table: Option<MemoryTable>) {
        self.memory = table
            .as_ref()
            .map(|table| memory_rows(table, self.memory_sort))
            .unwrap_or_default();
        self.memory_table = table;
    }

    fn sort_threads(&mut self, sort: TableSort<ThreadColumn>) {
        self.thread_sort = sort;
        sort_thread_groups(&mut self.threads, sort);
    }

    fn sort_memory(&mut self, sort: TableSort<MemoryColumn>) {
        self.memory_sort = sort;
        sort.sort(&mut self.memory);
    }

    fn sort_app_activity(&mut self, sort: TableSort<AppActivityColumn>) {
        self.app_activity_sort = sort;
        sort.sort(&mut self.app_activity);
    }

    fn sort_cli_activity(&mut self, sort: TableSort<CliActivityColumn>) {
        self.cli_activity_sort = sort;
        sort.sort(&mut self.cli_activity);
    }

    fn toggle(&mut self, row: OpenableRow) {
        if !self.expanded.remove(&row) {
            self.expanded.insert(row);
        }
    }

    pub(super) fn drawn(
        &self,
        range: DebugRange,
        look: TableLook,
        view: &Entity<DebugInfoView>,
    ) -> [AnyElement; 4] {
        let threads = cpu_breakdown(&self.threads, self.thread_sort, range, &self.expanded);
        let total_memory = self
            .memory_table
            .as_ref()
            .and_then(MemoryTable::total_memory);
        let memory = memory_breakdown(&self.memory, total_memory, self.memory_sort, &self.expanded);
        let app_activity = app_activity_table(&self.app_activity, self.app_activity_sort, range);
        let cli_activity = cli_activity_table(&self.cli_activity, self.cli_activity_sort, range);
        let toggle = telling(view, DebugTables::toggle);
        [
            table_block(
                threads,
                look,
                telling(view, DebugTables::sort_threads),
                toggle.clone(),
            )
            .into_any_element(),
            table_block(
                memory,
                look,
                telling(view, DebugTables::sort_memory),
                toggle.clone(),
            )
            .into_any_element(),
            table_block(
                app_activity,
                look,
                telling(view, DebugTables::sort_app_activity),
                toggle.clone(),
            )
            .into_any_element(),
            table_block(
                cli_activity,
                look,
                telling(view, DebugTables::sort_cli_activity),
                toggle,
            )
            .into_any_element(),
        ]
    }
}

#[cfg(test)]
impl DebugTables {
    pub(super) fn sorted_commands_for_test(&self) -> Vec<String> {
        let table = cli_activity_table(
            &self.cli_activity,
            self.cli_activity_sort,
            DebugRange::default(),
        );
        table
            .rows
            .iter()
            .map(|row| row.name_for_test().to_owned())
            .collect()
    }
}

/// A click's answer: `change` on the view's tables, then a redraw.
fn telling<T: 'static>(
    view: &Entity<DebugInfoView>,
    change: fn(&mut DebugTables, T),
) -> impl Fn(T, &mut Window, &mut App) + Clone + 'static {
    let view = view.downgrade();
    move |value, _, cx| {
        let _shut = view.update(cx, |view, cx| {
            change(&mut view.tables, value);
            cx.notify();
        });
    }
}

type WorktreeLocations<'a> = HashMap<(Option<&'a str>, &'a Path), String>;

/// Built once a reading rather than searched for at every row.
fn worktree_locations(workspace: &SavedWorkspace) -> WorktreeLocations<'_> {
    workspace
        .worktrees
        .iter()
        .map(|worktree| {
            let project = workspace.project(&worktree.project_id);
            let host = project.and_then(|project| project.host.as_deref());
            let name = project.map(Project::name);
            (
                (host, worktree.id().as_path()),
                location(name.as_deref(), &display_name(workspace, worktree)),
            )
        })
        .collect()
}

/// git runs at a worktree's root, so the path is matched whole. A folder in no
/// worktree is named by its own last part.
fn location_of(place: &RunPlace, locations: &WorktreeLocations<'_>) -> String {
    let directory = Path::new(&place.directory);
    locations
        .get(&(place.host.as_deref(), directory))
        .cloned()
        .unwrap_or_else(|| {
            let name = directory.file_name().unwrap_or(directory.as_os_str());
            name.to_string_lossy().into_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::store_with_one_project;

    #[test]
    fn a_run_is_placed_by_its_worktree_on_its_own_host_and_else_by_its_folder() {
        let (_folder, store) = store_with_one_project();
        let locations = worktree_locations(store.workspace());
        let said = |host: Option<&str>, directory: &str| {
            let place = RunPlace {
                host: host.map(str::to_owned),
                directory: directory.to_owned(),
            };
            location_of(&place, &locations)
        };
        assert_eq!(said(None, "/repos/demo"), "demo / main");
        assert_eq!(said(Some("build-box"), "/repos/demo"), "demo");
        assert_eq!(said(None, "/elsewhere/api"), "api");
    }
}
