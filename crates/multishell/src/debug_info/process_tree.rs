//! Who started whom among the processes under one row of Memory Breakdown.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use multishell_daemon::resource_usage::ProcessUsage;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProcessRow {
    pub(super) name: String,
    /// 0 for one whose parent is not among them, such as a pane's shell.
    pub(super) depth: usize,
    pub(super) self_memory: u64,
    /// With everything under it.
    pub(super) total_memory: u64,
}

struct Tree<'a> {
    children: HashMap<i32, Vec<&'a ProcessUsage>>,
    memory: HashMap<i32, u64>,
    rows: Vec<ProcessRow>,
    placed: HashSet<i32>,
}

/// Depth first, siblings by what their whole tree holds, so a small shell running
/// a large agent leads. `processes` are heaviest first, and one in a loop of
/// parents, which a reused pid can make, starts a tree at its heaviest.
pub(super) fn process_rows(processes: &[ProcessUsage]) -> Vec<ProcessRow> {
    let pids: HashSet<i32> = processes.iter().map(|process| process.pid).collect();
    let mut children: HashMap<i32, Vec<&ProcessUsage>> = HashMap::new();
    for process in processes {
        children.entry(process.parent).or_default().push(process);
    }
    let mut tree = Tree {
        children,
        memory: HashMap::new(),
        rows: Vec::new(),
        placed: HashSet::new(),
    };
    let tops = processes
        .iter()
        .filter(|process| !pids.contains(&process.parent))
        .collect();
    tree.place(tops, 0);
    for process in processes {
        tree.place(vec![process], 0);
    }
    tree.rows
}

impl<'a> Tree<'a> {
    fn place(&mut self, mut siblings: Vec<&'a ProcessUsage>, depth: usize) {
        siblings.retain(|process| !self.placed.contains(&process.pid));
        siblings.sort_by_key(|process| {
            let memory = self.tree_memory(process, &mut HashSet::new());
            (Reverse(memory), process.pid)
        });
        for process in siblings {
            if !self.placed.insert(process.pid) {
                continue;
            }
            let total_memory = self.tree_memory(process, &mut HashSet::new());
            self.rows.push(ProcessRow {
                name: process.name.clone(),
                depth,
                self_memory: process.footprint,
                total_memory,
            });
            let children = self.children.get(&process.pid).cloned().unwrap_or_default();
            self.place(children, depth + 1);
        }
    }

    fn tree_memory(&mut self, process: &ProcessUsage, visiting: &mut HashSet<i32>) -> u64 {
        if let Some(known) = self.memory.get(&process.pid) {
            return *known;
        }
        if !visiting.insert(process.pid) {
            return 0;
        }
        let children = self.children.get(&process.pid).cloned().unwrap_or_default();
        let under: u64 = children
            .into_iter()
            .map(|child| self.tree_memory(child, visiting))
            .sum();
        let memory = process.footprint + under;
        self.memory.insert(process.pid, memory);
        memory
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debug_tools::tests::weighing;

    fn child_of(parent: i32, pid: i32, footprint: u64) -> ProcessUsage {
        ProcessUsage {
            parent,
            ..weighing(pid, footprint)
        }
    }

    fn rows(processes: &[ProcessUsage]) -> Vec<(String, usize, u64)> {
        process_rows(processes)
            .into_iter()
            .map(|row| (row.name, row.depth, row.total_memory))
            .collect()
    }

    fn named(rows: &[(&str, usize, u64)]) -> Vec<(String, usize, u64)> {
        rows.iter()
            .map(|(name, depth, memory)| ((*name).to_owned(), *depth, *memory))
            .collect()
    }

    #[test]
    fn each_child_follows_its_parent_one_deeper_its_heaviest_tree_first() {
        let drawn = rows(&[
            child_of(2, 4, 90),
            child_of(1, 3, 30),
            child_of(0, 1, 10),
            child_of(1, 2, 5),
        ]);
        assert_eq!(
            drawn,
            named(&[("p1", 0, 135), ("p2", 1, 95), ("p4", 2, 90), ("p3", 1, 30)])
        );
    }

    #[test]
    fn two_panes_shells_are_two_trees_the_heavier_first() {
        let drawn = rows(&[child_of(0, 2, 20), child_of(2, 3, 5), child_of(0, 1, 22)]);
        assert_eq!(drawn, named(&[("p2", 0, 25), ("p3", 1, 5), ("p1", 0, 22)]));
    }

    #[test]
    fn pids_in_a_loop_are_still_listed_once_each() {
        let drawn = rows(&[child_of(2, 1, 10), child_of(1, 2, 5)]);
        let names: Vec<_> = drawn
            .iter()
            .map(|(name, depth, _)| (name, *depth))
            .collect();
        assert_eq!(names, [(&"p1".to_owned(), 0), (&"p2".to_owned(), 1)]);
    }
}
