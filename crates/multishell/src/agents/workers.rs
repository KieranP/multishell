//! What a pane's chip and its list say of the workers its agent has out.
//! See Docs/design/agents/subagents.md.

use std::collections::{HashMap, HashSet};

use multishell_daemon::{SessionState, WorkerSummary};

use crate::words::t;

/// Out and not failed, each place counted as the workers it stands for.
pub(crate) fn out_count<'a>(workers: impl IntoIterator<Item = &'a WorkerSummary>) -> usize {
    workers
        .into_iter()
        .filter(|worker| !worker.has_failed)
        .map(|worker| worker.occurrences as usize)
        .sum()
}

fn failed_count(workers: &[WorkerSummary]) -> usize {
    workers.iter().filter(|worker| worker.has_failed).count()
}

/// Subagents, background shells and failed workers, counted apart.
pub(crate) fn worker_count_text(workers: &[WorkerSummary]) -> String {
    let shells = out_count(workers.iter().filter(|worker| worker.is_shell));
    let subagents = out_count(workers) - shells;
    let failed = failed_count(workers);
    [
        (subagents > 0).then(|| t!("count-subagents", count = subagents)),
        (shells > 0).then(|| t!("count-background-shells", count = shells)),
        (failed > 0).then(|| t!("count-failed-workers", count = failed)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

/// What is out, or with nothing out the failed rows still drawn.
pub(crate) fn chip_count(workers: &[WorkerSummary]) -> usize {
    match out_count(workers) {
        0 => failed_count(workers),
        out => out,
    }
}

pub(crate) fn chip_state(workers: &[WorkerSummary]) -> SessionState {
    if out_count(workers) > 0 {
        SessionState::Running
    } else {
        SessionState::Failed
    }
}

/// The dot a worker's row draws.
pub(crate) fn worker_state(worker: &WorkerSummary) -> SessionState {
    if worker.has_failed {
        SessionState::Failed
    } else {
        SessionState::Running
    }
}

pub(crate) fn worker_name(worker: &WorkerSummary) -> String {
    match (&worker.name, &worker.kind) {
        (Some(name), _) | (None, Some(name)) => name.clone(),
        (None, None) if worker.is_shell => t!("worker-background-shell"),
        (None, None) => t!("worker-unnamed"),
    }
}

/// How many workers the place stands for, where that is more than one.
pub(crate) fn occurrence_text(worker: &WorkerSummary) -> Option<String> {
    (worker.occurrences > 1).then(|| t!("worker-occurrences", count = worker.occurrences))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NestedWorker<'a> {
    pub(crate) worker: &'a WorkerSummary,
    pub(crate) depth: usize,
}

/// Each worker after its parent, siblings in the order they started. One
/// whose parent is not out starts a tree; then whatever a loop of parents left.
pub(crate) fn nested(workers: &[WorkerSummary]) -> Vec<NestedWorker<'_>> {
    let ids: HashSet<&str> = workers.iter().map(|worker| worker.id.as_str()).collect();
    let mut children: HashMap<&str, Vec<&WorkerSummary>> = HashMap::new();
    for worker in workers {
        if let Some(parent) = worker.parent.as_deref().filter(|it| ids.contains(it)) {
            children.entry(parent).or_default().push(worker);
        }
    }
    let mut placed = HashSet::new();
    let mut ordered = Vec::new();
    let roots = workers.iter().filter(|worker| {
        !worker
            .parent
            .as_deref()
            .is_some_and(|parent| ids.contains(parent))
    });
    for worker in roots.chain(workers) {
        place(worker, 0, &children, &mut placed, &mut ordered);
    }
    ordered
}

fn place<'a>(
    worker: &'a WorkerSummary,
    depth: usize,
    children: &HashMap<&str, Vec<&'a WorkerSummary>>,
    placed: &mut HashSet<&'a str>,
    ordered: &mut Vec<NestedWorker<'a>>,
) {
    if !placed.insert(worker.id.as_str()) {
        return;
    }
    ordered.push(NestedWorker { worker, depth });
    for child in children.get(worker.id.as_str()).into_iter().flatten() {
        place(child, depth + 1, children, placed, ordered);
    }
}

#[cfg(test)]
pub(crate) fn sample_worker(id: &str) -> WorkerSummary {
    WorkerSummary {
        id: id.to_owned(),
        kind: None,
        name: None,
        description: None,
        parent: None,
        age: None,
        occurrences: 1,
        is_shell: false,
        has_failed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn under(id: &str, parent: &str) -> WorkerSummary {
        WorkerSummary {
            parent: Some(parent.to_owned()),
            ..sample_worker(id)
        }
    }

    fn drawn_order(workers: &[WorkerSummary]) -> Vec<String> {
        nested(workers)
            .iter()
            .map(|it| format!("{}{}", "  ".repeat(it.depth), it.worker.id))
            .collect()
    }

    fn explorer(id: &str) -> WorkerSummary {
        WorkerSummary {
            kind: Some("Explore".to_owned()),
            ..sample_worker(id)
        }
    }

    fn shell(id: &str) -> WorkerSummary {
        WorkerSummary {
            is_shell: true,
            ..sample_worker(id)
        }
    }

    #[test]
    fn each_worker_follows_its_parent_and_siblings_keep_their_start_order() {
        let out = [
            sample_worker("review"),
            sample_worker("package"),
            under("angle-a", "review"),
            under("deep", "angle-a"),
            under("angle-b", "review"),
        ];
        assert_eq!(
            drawn_order(&out),
            ["review", "  angle-a", "    deep", "  angle-b", "package"]
        );
    }

    #[test]
    fn a_worker_whose_parent_is_not_out_is_drawn_at_the_top() {
        let out = [sample_worker("a"), under("b", "gone")];
        assert_eq!(drawn_order(&out), ["a", "b"]);
    }

    #[test]
    fn workers_naming_each_other_are_all_drawn_once() {
        let out = [under("a", "b"), under("b", "a"), under("c", "c")];
        assert_eq!(drawn_order(&out), ["a", "  b", "c"]);
    }

    #[test]
    fn the_count_names_subagents_and_background_shells_apart() {
        let out = [explorer("a"), shell("shell:500"), shell("shell:501")];
        assert_eq!(worker_count_text(&out), "1 subagent, 2 background shells");
        assert_eq!(worker_count_text(&out[1..2]), "1 background shell");
    }

    #[test]
    fn a_failed_worker_is_counted_apart_and_alone_turns_the_chip_failed() {
        let failed = WorkerSummary {
            has_failed: true,
            ..explorer("b")
        };
        let out = [explorer("a"), failed.clone()];
        assert_eq!(worker_count_text(&out), "1 subagent, 1 failed");
        assert_eq!(chip_count(&out), 1);
        assert_eq!(chip_state(&out), SessionState::Running);
        assert_eq!(chip_count(std::slice::from_ref(&failed)), 1);
        assert_eq!(
            chip_state(std::slice::from_ref(&failed)),
            SessionState::Failed
        );
    }

    #[test]
    fn a_place_standing_for_several_unnamed_workers_counts_each_and_says_how_many() {
        let several = WorkerSummary {
            occurrences: 3,
            ..sample_worker("anonymous")
        };
        assert_eq!(chip_count(std::slice::from_ref(&several)), 3);
        assert_eq!(occurrence_text(&several).as_deref(), Some("×3"));
        assert_eq!(occurrence_text(&sample_worker("one")), None);
    }

    #[test]
    fn a_worker_is_named_by_its_name_else_its_kind_else_what_it_is() {
        let named = WorkerSummary {
            name: Some("Reviewer".to_owned()),
            ..explorer("a")
        };
        assert_eq!(worker_name(&named), "Reviewer");
        assert_eq!(worker_name(&explorer("b")), "Explore");
        assert_eq!(worker_name(&shell("c")), "background shell");
        assert_eq!(worker_name(&sample_worker("d")), "subagent");
    }
}
