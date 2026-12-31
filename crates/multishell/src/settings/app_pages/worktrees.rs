//! All Projects' Worktrees pages: how a new worktree is made, and how those there are counted,
//! removed and updated.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Window};
use multishell_core::model::port_block;
use multishell_core::model::settings::{DiffAlgorithm, GitStatusIndicator, WorktreeSettings};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::store::WorkspaceStore;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::form::FormRow;

use crate::settings::page_controls::{FieldSpec, write_store};
use crate::settings::page_rows::{
    NumberSetting, PopUpSetting, SwitchSetting, number_row, pop_up_row, saved, switch_row, titled,
};
use crate::settings::window::SettingsView;
use crate::words::t;

/// "A branch typed as "tabs" is named feature/tabs."
fn prefix_example(defaults: &WorktreeSettings) -> Option<String> {
    let defaults = defaults.trimmed();
    if defaults.branch_prefix.is_empty() {
        return None;
    }
    let typed = t!("worktrees-example-branch-name");
    Some(t!(
        "worktrees-prefix-example",
        branch = defaults.qualified_branch(&typed),
        typed = typed
    ))
}

fn change_worktree_defaults(change: impl FnOnce(&mut WorktreeSettings), cx: &mut App) {
    let mut defaults = saved(cx, |it| it.worktree_defaults.clone());
    change(&mut defaults);
    write_store(|store| store.set_worktree_defaults(defaults), cx);
}

pub(super) fn new_worktrees(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let path = view.field_row(
        "worktrees-path",
        t!("worktrees-path"),
        Some(t!("worktrees-path-info")),
        FieldSpec::new(
            |cx| saved(cx, |it| it.worktree_defaults.worktree_directory.clone()),
            |text, cx| change_worktree_defaults(|it| it.worktree_directory = text.to_owned(), cx),
        ),
        window,
        cx,
    );
    let prefix = view.field_row(
        "worktrees-branch-prefix",
        t!("worktrees-branch-prefix"),
        Some(t!("worktrees-branch-prefix-info")),
        FieldSpec::new(
            |cx| saved(cx, |it| it.worktree_defaults.branch_prefix.clone()),
            |text, cx| change_worktree_defaults(|it| it.branch_prefix = text.to_owned(), cx),
        )
        .placeholder(t!("worktrees-prefix-none")),
        window,
        cx,
    );
    let example = prefix_example(&workspace.worktree_defaults)
        .map(|example| FormRow::Caption(example.into()));
    let timeout = number_row(
        view,
        "worktrees-hook-timeout",
        t!("worktrees-hook-timeout"),
        t!("worktrees-hook-timeout-info"),
        Some(t!("worktrees-seconds")),
        NumberSetting {
            read: |it| it.project_hook_timeout_seconds,
            write: WorkspaceStore::set_project_hook_timeout_seconds,
        },
        colors,
        window,
        cx,
    );
    let start = number_row(
        view,
        "worktrees-port-block-start",
        t!("worktrees-port-block-start"),
        t!("worktrees-port-block-start-info"),
        None,
        NumberSetting {
            read: |it| it.port_block_start,
            write: WorkspaceStore::set_port_block_start,
        },
        colors,
        window,
        cx,
    );
    let size = number_row(
        view,
        "worktrees-port-block-size",
        t!("worktrees-port-block-size"),
        t!("worktrees-port-block-size-info"),
        Some(t!("worktrees-ports")),
        NumberSetting {
            read: |it| it.port_block_size,
            write: WorkspaceStore::set_port_block_size,
        },
        colors,
        window,
        cx,
    );
    let without_ports = worktrees_without_ports_caption(workspace);
    let ports = [start, size]
        .into_iter()
        .chain(without_ports.map(|it| FormRow::Caption(it.into())))
        .collect();
    vec![
        titled(
            t!("worktrees-section-creating"),
            [Some(path), Some(prefix), example, Some(timeout)]
                .into_iter()
                .flatten()
                .collect(),
            colors,
        ),
        titled(t!("worktrees-section-ports"), ports, colors),
    ]
}

/// The worktrees no block was left for; `None` while every one has its ports.
fn worktrees_without_ports_caption(workspace: &SavedWorkspace) -> Option<String> {
    let names: Vec<String> = workspace
        .worktrees_without_ports()
        .into_iter()
        .map(|worktree| {
            let name = workspace.display_name_of(worktree);
            match workspace.project(&worktree.project_id) {
                Some(project) => t!(
                    "worktrees-without-ports-name",
                    worktree = name,
                    project = project.name()
                ),
                None => name,
            }
        })
        .collect();
    (!names.is_empty()).then(|| {
        t!(
            "worktrees-without-ports",
            highest = port_block::HIGHEST_PORT.to_string(),
            names = listed_in_a_sentence(&names)
        )
    })
}

fn listed_in_a_sentence(names: &[String]) -> String {
    match names {
        [first, last] => t!(
            "worktrees-without-ports-two",
            first = first.as_str(),
            last = last.as_str()
        ),
        [others @ .., last] if !others.is_empty() => t!(
            "worktrees-without-ports-many",
            names = others.join(", "),
            last = last.as_str()
        ),
        _ => names.concat(),
    }
}

fn indicator_title(indicator: GitStatusIndicator) -> String {
    match indicator {
        GitStatusIndicator::StagedAndUnstaged => t!("indicator-staged-unstaged"),
        GitStatusIndicator::StagedOnly => t!("indicator-staged"),
    }
}

fn algorithm_title(algorithm: DiffAlgorithm) -> String {
    match algorithm {
        DiffAlgorithm::Histogram => t!("diff-algorithm-histogram"),
        DiffAlgorithm::Minimal => t!("diff-algorithm-minimal"),
        DiffAlgorithm::Myers => t!("diff-algorithm-myers"),
        DiffAlgorithm::Patience => t!("diff-algorithm-patience"),
    }
}

pub(super) fn existing_worktrees(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let indicator_row = pop_up_row(
        PopUpSetting {
            id: "worktrees-indicator",
            label: t!("worktrees-indicator"),
            info: t!("worktrees-indicator-info"),
            options: GitStatusIndicator::ALL
                .iter()
                .map(|&it| (indicator_title(it), it))
                .collect(),
            chosen: &workspace.git_status_indicator,
            is_enabled: true,
            write: Rc::new(|it, cx| write_store(|store| store.set_git_status_indicator(it), cx)),
            beside: None,
        },
        view,
        colors,
        cx,
    );
    let algorithm_row = pop_up_row(
        PopUpSetting {
            id: "worktrees-diff-algorithm",
            label: t!("worktrees-diff-algorithm"),
            info: t!("worktrees-diff-algorithm-info"),
            options: DiffAlgorithm::ALL
                .iter()
                .map(|&it| (algorithm_title(it), it))
                .collect(),
            chosen: &workspace.diff_algorithm,
            is_enabled: true,
            write: Rc::new(|it, cx| write_store(|store| store.set_diff_algorithm(it), cx)),
            beside: None,
        },
        view,
        colors,
        cx,
    );
    let removing = vec![
        switch_row(
            SwitchSetting {
                id: "worktrees-confirm-removal",
                label: t!("worktrees-confirm-removal"),
                info: t!("worktrees-confirm-removal-info"),
                is_on: workspace.confirms_worktree_removal,
                is_enabled: true,
                write: |is_on, cx| {
                    write_store(|store| store.set_confirms_worktree_removal(is_on), cx)
                },
            },
            colors,
        ),
        switch_row(
            SwitchSetting {
                id: "worktrees-delete-branch",
                label: t!("worktrees-delete-branch"),
                info: t!("worktrees-delete-branch-info"),
                is_on: workspace.deletes_branch_with_worktree,
                is_enabled: true,
                write: |is_on, cx| {
                    write_store(|store| store.set_deletes_branch_with_worktree(is_on), cx)
                },
            },
            colors,
        ),
        switch_row(
            SwitchSetting {
                id: "worktrees-trash-removed",
                label: t!("worktrees-trash-removed"),
                info: t!("worktrees-trash-removed-info"),
                is_on: workspace.trashes_removed_worktrees,
                is_enabled: true,
                write: |is_on, cx| {
                    write_store(|store| store.set_trashes_removed_worktrees(is_on), cx)
                },
            },
            colors,
        ),
    ];
    let has_agent = workspace.global_agent_id().is_some();
    let mut updating = vec![switch_row(
        SwitchSetting {
            id: "worktrees-send-conflicts",
            label: t!("worktrees-send-conflicts"),
            info: t!("worktrees-send-conflicts-info"),
            is_on: workspace.sends_conflicts_to_preferred_agent,
            is_enabled: has_agent,
            write: |is_on, cx| {
                write_store(
                    |store| store.set_sends_conflicts_to_preferred_agent(is_on),
                    cx,
                )
            },
        },
        colors,
    )];
    if !has_agent {
        updating.push(FormRow::Caption(
            t!("settings-agent-needed-all-projects").into(),
        ));
    }
    vec![
        titled(
            t!("worktrees-section-change-counts"),
            vec![indicator_row, algorithm_row],
            colors,
        ),
        titled(t!("worktrees-section-removing"), removing, colors),
        titled(t!("worktrees-section-updating"), updating, colors),
    ]
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::{Worktree, WorktreeId};

    use super::*;

    fn with_prefix(branch_prefix: &str) -> WorktreeSettings {
        WorktreeSettings {
            branch_prefix: branch_prefix.to_owned(),
            ..WorktreeSettings::default()
        }
    }

    #[test]
    fn the_prefix_example_names_the_branch_with_the_prefix_put_before() {
        let example = prefix_example(&with_prefix("kp/ ")).unwrap_or_default();
        assert!(example.contains("kp/tabs"), "{example}");
    }

    #[test]
    fn a_name_that_already_starts_with_the_prefix_is_not_given_it_again() {
        let example = prefix_example(&with_prefix("ta")).unwrap_or_default();
        assert!(example.ends_with("is named tabs."), "{example}");
    }

    #[test]
    fn a_blank_prefix_has_no_example() {
        assert_eq!(prefix_example(&with_prefix(" ")), None);
    }

    #[test]
    fn the_worktrees_no_block_was_left_for_are_named_with_their_project() {
        let mut workspace = SavedWorkspace::default();
        assert_eq!(worktrees_without_ports_caption(&workspace), None);

        let project = Project::new(Path::new("/repos/acme"));
        for folder in ["/repos/acme", "/trees/login"] {
            let mut worktree =
                Worktree::new(Path::new(folder), project.id().clone(), "abc".to_owned());
            worktree.branch = Some("login".to_owned());
            workspace.worktrees.push(worktree);
        }
        workspace.projects.push(project);
        workspace
            .port_blocks
            .insert(WorktreeId::new("/repos/acme"), 0);

        let caption = worktrees_without_ports_caption(&workspace).unwrap_or_default();
        assert_eq!(
            caption,
            t!(
                "worktrees-without-ports",
                highest = "65535",
                names = "login (acme)"
            )
        );
    }

    #[test]
    fn worktrees_no_block_was_left_for_are_listed_as_a_sentence_lists_them() {
        let mut workspace = SavedWorkspace::default();
        let project = Project::new(Path::new("/repos/acme"));
        let mut listed_with = |branch: &str| {
            let folder = Path::new("/trees").join(branch);
            let mut worktree = Worktree::new(&folder, project.id().clone(), "abc".to_owned());
            worktree.branch = Some(branch.to_owned());
            workspace.worktrees.push(worktree);
            worktrees_without_ports_caption(&workspace).unwrap_or_default()
        };
        for (branch, names) in [
            ("a", "for a,"),
            ("b", "for a and b,"),
            ("c", "for a, b, and c,"),
            ("d", "for a, b, c, and d,"),
        ] {
            let caption = listed_with(branch);
            assert!(caption.contains(names), "{caption}");
        }
    }
}
