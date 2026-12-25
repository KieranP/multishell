use multishell_test_support::random_seeds::random_seeds;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

use super::*;
use crate::model::settings::ProjectSettings;
use crate::shared::layout::{SplitAxis, TabPlacement};

const STEPS: usize = 300;

fn either<T>(rng: &mut ChaCha8Rng, first: T, second: T) -> T {
    if rng.random() { first } else { second }
}

fn random_placement(rng: &mut ChaCha8Rng) -> TabPlacement {
    either(rng, TabPlacement::Before, TabPlacement::After)
}

/// Eighths, as serde_json reads a longer fraction back one bit out.
fn random_weights(rng: &mut ChaCha8Rng, count: usize) -> Vec<f64> {
    (0..count)
        .map(|_| f64::from(rng.random_range(1..=24)) / 8.0)
        .collect()
}

fn listed_worktrees(project: &str) -> [Worktree; 3] {
    let project = ProjectId::new(project);
    ["main", "feat", "spike"].map(|name| {
        let folder = project.join(name);
        Worktree::new(&folder, project.clone(), name.to_owned())
    })
}

fn change_tabs(store: &mut WorkspaceStore, rng: &mut ChaCha8Rng, worktree: &WorktreeId) {
    let workspace = store.workspace();
    let terminal = workspace.tabs.choose(rng).map(|it| it.id);
    let session = workspace.sessions.choose(rng).map(|it| it.id);
    match rng.random_range(0..9) {
        0..=2 => drop(store.open_tab(worktree, None, None)),
        3 => drop(store.open_all_changes_tab(worktree)),
        4 => {
            let paths = ["README.md", "src/a.rs", "lib/a.rs", "../out", ""];
            store.open_file_tab(paths.choose(rng).unwrap(), worktree);
        }
        5 | 6 => {
            let axis = either(rng, SplitAxis::Horizontal, SplitAxis::Vertical);
            if let Some(terminal) = terminal {
                store.split_focused_pane(terminal, axis);
            }
        }
        _ => {
            if let Some(session) = session {
                if rng.random_ratio(2, 3) {
                    store.focus_session(session);
                } else {
                    store.close_session(session);
                }
            }
        }
    }
}

fn arrange_tabs(store: &mut WorkspaceStore, rng: &mut ChaCha8Rng, worktree: &WorktreeId) {
    let workspace = store.workspace();
    let tabs: Vec<TabId> = workspace
        .tabs
        .iter()
        .map(|it| it.id)
        .chain(workspace.file_tabs.iter().map(|it| it.id))
        .chain(workspace.all_changes_tabs.iter().map(|it| it.id))
        .collect();
    let terminal = workspace.tabs.choose(rng).map(|it| it.id);
    let group = workspace.tab_groups.choose(rng).map(|it| it.id);
    let (Some(tab), Some(anchor), Some(group)) = (tabs.choose(rng), tabs.choose(rng), group) else {
        return;
    };
    match rng.random_range(0..9) {
        0 => store.close_tab(*tab),
        1 => drop(store.activate_tab(*tab)),
        2 => drop(store.move_tab(*tab, random_placement(rng), *anchor)),
        3 => drop(store.move_tab_to_new_group(*tab, random_placement(rng), group)),
        4 => drop(store.move_tab_to_end_of(*tab, group)),
        5 => drop(terminal.map(|it| store.move_tab_to_worktree(it, worktree))),
        6 => drop(store.focus_group(group)),
        7 => {
            let count = rng.random_range(1..=3);
            store.set_group_weights(&random_weights(rng, count), worktree);
        }
        _ => {
            if let Some(terminal) = terminal {
                store.set_split_weights(&random_weights(rng, 2), &[], terminal);
            }
        }
    }
}

fn change_worktrees_and_settings(
    store: &mut WorkspaceStore,
    rng: &mut ChaCha8Rng,
    worktree: &Worktree,
) {
    let project = worktree.project_id.clone();
    match rng.random_range(0..6) {
        0 => {
            let names = ["Checkout flow", "  ", "", "Spike"];
            store.set_custom_name(worktree.id(), names.choose(rng).copied());
        }
        1 => store.set_hidden(worktree.id(), rng.random()),
        2 => store.set_port_block_start(*[80, 3000, 65_520, 65_535].choose(rng).unwrap()),
        3 => store.set_port_block_size(*[0, 1, 10, 30_000].choose(rng).unwrap()),
        4 => {
            let mut settings = ProjectSettings::default();
            let values = [None, Some("team/"), Some(""), Some("  "), Some("../trees")];
            let mut value = || values.choose(rng).unwrap().map(str::to_owned);
            settings.branch_prefix = value();
            settings.worktree_directory = value();
            settings.default_branch = value();
            store.set_project_settings(&project, settings);
        }
        _ => {
            let mut listed = listed_worktrees(project.to_str().unwrap()).to_vec();
            listed.retain(|_| rng.random());
            store.replace_worktrees(listed, &project, &BTreeSet::new());
            store.select_worktree(Some(worktree.id()));
        }
    }
}

#[test]
fn any_run_of_changes_keeps_the_workspace_consistent_and_loads_back_as_it_was_left() {
    let projects = ["/repos/a", "/repos/b"];
    let worktrees = projects.map(listed_worktrees).concat();
    for seed in random_seeds(&[1, 2, 3, 5, 8, 13]) {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let directory = scratch_dir("random-operations");
        let file = directory.path().join("state.json");
        let (mut store, _) = store_at(&file);
        for project in projects {
            let listed = listed_worktrees(project).to_vec();
            store.add_project(Path::new(project), None);
            store.replace_worktrees(listed, &ProjectId::new(project), &BTreeSet::new());
        }

        for step in 0..STEPS {
            let worktree = worktrees.choose(&mut rng).unwrap();
            match rng.random_range(0..10) {
                0..=3 => change_tabs(&mut store, &mut rng, worktree.id()),
                4..=7 => arrange_tabs(&mut store, &mut rng, worktree.id()),
                _ => change_worktrees_and_settings(&mut store, &mut rng, worktree),
            }
            check_invariants(store.workspace(), &format!("seed {seed} step {step}"));
        }

        store.save().unwrap();
        let saved = StateFile::new(file.clone()).load().unwrap();
        assert_eq!(saved, *store.workspace(), "seed {seed}: the file differs");
        let (reloaded, _) = store_at(&file);
        assert_eq!(
            reloaded.workspace(),
            store.workspace(),
            "seed {seed}: repair changed a consistent workspace"
        );
    }
}
