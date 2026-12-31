//! What each pane's programs and terminal use, the last look's processes and memory tied to the
//! panes they belong to.

use std::collections::HashMap;

use multishell_core::shared::id::PaneId;
use multishell_daemon::{SessionId, SessionUsage};
use multishell_platform::resource_usage::{FootprintParts, ProcessTree, ProcessUsage};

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

/// The window's copy of each terminal and, on this machine, the daemon's,
/// both being in this process. A pane neither was read for is left out.
pub(super) fn terminal_memory_by_pane(
    panes: &[LivePane],
    sessions: &[SessionUsage],
) -> HashMap<PaneId, u64> {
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
pub(super) fn pane_usage(
    panes: &[LivePane],
    sessions: &[SessionUsage],
    trees: Vec<ProcessTree>,
    app_parts: FootprintParts,
) -> PaneUsage {
    let panes_by_pid: HashMap<i32, PaneId> = panes
        .iter()
        .filter_map(|live| Some((session_of(live, sessions)?.pid?, live.pane)))
        .collect();
    let terminal_memory_by_pane = terminal_memory_by_pane(panes, sessions);
    let mut processes_by_pane = HashMap::new();
    let mut unattributed = Vec::new();
    for ProcessTree { root, processes } in trees {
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
        app_parts,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::sampler::tests::process;
    use super::*;

    fn tree(root: i32, children: &[i32]) -> ProcessTree {
        let processes = std::iter::once(&root)
            .chain(children)
            .map(|&pid| process(pid, Duration::ZERO))
            .collect();
        ProcessTree { root, processes }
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

        let found = pane_usage(
            &[
                live(local, ids[0], true, Some(4)),
                live(remote, ids[1], false, None),
            ],
            &[usage(ids[0], 1), usage(ids[1], 2)],
            vec![tree(1, &[5]), tree(2, &[]), tree(3, &[6])],
            FootprintParts::default(),
        );

        let pids = |processes: &[ProcessUsage]| -> Vec<i32> {
            processes.iter().map(|it| it.pid).collect()
        };
        assert_eq!(found.processes_by_pane.len(), 1);
        assert_eq!(pids(&found.processes_by_pane[&local]), [1, 5]);
        assert_eq!(pids(&found.unattributed), [2, 3, 6]);
        assert_eq!(found.terminal_memory_by_pane, HashMap::from([(local, 34)]));
    }
}
