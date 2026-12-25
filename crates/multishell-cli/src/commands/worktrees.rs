//! `worktrees list`, `add`, `remove`, `update`, `show`, `rename`, `select`,
//! `auto-rename`, `hide`, `unhide`, `clear-status` and `resize-groups`.

use multishell_daemon::control::{
    ControlRequest, NewWorktreeOrder, ProjectReference, WorktreeControlId, WorktreeRemovalOrder,
    WorktreeUpdateOrder, control_id,
};
use multishell_git::UpdateMethod;

use super::WORKTREES;
use crate::Environment;
use crate::arguments::{
    absolute_path, given_name, no_options, positionals, project_id, shares, worktree_id,
};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::outcome::{Outcome, UsageError};
use crate::usage::misread_words;

pub(super) fn run_worktrees(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("list", [] | [_]) => {
            no_options(&option_words)?;
            let project = words.first().map(|it| project_id(it)).transpose()?;
            ask(&ControlRequest::ListWorktrees { project }, environment)
        }
        ("add", [only]) if control_id::is_project(only) => {
            Err(UsageError::new("worktrees add needs a BRANCH after the PROJECT_ID").into())
        }
        ("add", [_] | [_, _]) => {
            let project = match words.as_slice() {
                [project, _] => ProjectReference::Id {
                    id: project_id(project)?,
                },
                _ => ProjectReference::Holding {
                    directory: absolute_path(".").display().to_string(),
                },
            };
            let branch = words[words.len() - 1].clone();
            let order = worktree_order(branch, project, &option_words)?;
            ask_without_timeout(&ControlRequest::NewWorktree { order }, environment)
        }
        ("remove", [id]) => {
            let order = removal_order(worktree_id(id)?, &option_words)?;
            ask_without_timeout(&ControlRequest::RemoveWorktree { order }, environment)
        }
        ("update", [id]) => {
            let order = update_order(worktree_id(id)?, &option_words)?;
            ask_without_timeout(&ControlRequest::UpdateWorktree { order }, environment)
        }
        ("show", [id]) => {
            no_options(&option_words)?;
            let worktree = worktree_id(id)?;
            ask(&ControlRequest::DescribeWorktree { worktree }, environment)
        }
        ("rename", [_] | [_, _]) => {
            no_options(&option_words)?;
            let worktree = worktree_id(&words[0])?;
            let name = given_name(words.get(1));
            ask(
                &ControlRequest::RenameWorktree { worktree, name },
                environment,
            )
        }
        ("auto-rename", [id]) => {
            no_options(&option_words)?;
            let worktree = worktree_id(id)?;
            ask(
                &ControlRequest::AutoRenameWorktree { worktree },
                environment,
            )
        }
        ("select", [id]) => {
            no_options(&option_words)?;
            let worktree = worktree_id(id)?;
            ask(&ControlRequest::SelectWorktree { worktree }, environment)
        }
        (word @ ("hide" | "unhide"), [id]) => {
            no_options(&option_words)?;
            let request = ControlRequest::SetWorktreeHidden {
                worktree: worktree_id(id)?,
                hidden: word == "hide",
            };
            ask(&request, environment)
        }
        ("clear-status", [id]) => {
            no_options(&option_words)?;
            let worktree = worktree_id(id)?;
            ask(
                &ControlRequest::ClearWorktreeState { worktree },
                environment,
            )
        }
        ("resize-groups", [_]) => {
            Err(UsageError::new("worktrees resize-groups takes a SHARE for each group").into())
        }
        ("resize-groups", [id, given @ ..]) => {
            no_options(&option_words)?;
            let request = ControlRequest::ResizeGroups {
                worktree: worktree_id(id)?,
                shares: shares(given)?,
            };
            ask(&request, environment)
        }
        _ => Err(misread_words(WORKTREES, subcommand, needs_a_subcommand()).into()),
    }
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "worktrees needs: list, add, show, rename, remove, update, select, auto-rename, hide, \
         unhide, clear-status or resize-groups",
    )
}

fn worktree_order(
    branch: String,
    project: ProjectReference,
    option_words: &[String],
) -> Result<NewWorktreeOrder, UsageError> {
    let options = CommandOptions::parse(
        option_words,
        &["from", "agent", "prompt"],
        &["existing", "background"],
    )?;
    let creates_branch = !options.has("existing");
    if !creates_branch && options.get("from").is_some() {
        return Err(UsageError::new(
            "--from is where a new branch starts; --existing makes none",
        ));
    }
    Ok(NewWorktreeOrder {
        branch,
        project,
        creates_branch,
        start_point: options.get("from").map(str::to_owned),
        agent_id: options.get("agent").map(str::to_owned),
        task: options.get("prompt").map(str::to_owned),
        selects_worktree: !options.has("background"),
    })
}

fn removal_order(
    id: WorktreeControlId,
    option_words: &[String],
) -> Result<WorktreeRemovalOrder, UsageError> {
    let options = CommandOptions::parse(
        option_words,
        &[],
        &["delete-branch", "force-delete-branch", "force"],
    )?;
    let forces_branch_deletion = options.has("force-delete-branch");
    Ok(WorktreeRemovalOrder {
        worktree: id,
        deletes_branch: forces_branch_deletion || options.has("delete-branch"),
        forces_branch_deletion,
        force: options.has("force"),
    })
}

fn update_order(
    id: WorktreeControlId,
    option_words: &[String],
) -> Result<WorktreeUpdateOrder, UsageError> {
    let options = CommandOptions::parse(
        option_words,
        &[],
        &["merge", "rebase", "force", "rewrite-pushed"],
    )?;
    let method = match (options.has("merge"), options.has("rebase")) {
        (true, false) => UpdateMethod::Merge,
        (false, true) => UpdateMethod::Rebase,
        _ => {
            return Err(UsageError::new(
                "worktrees update takes one of --merge or --rebase",
            ));
        }
    };
    Ok(WorktreeUpdateOrder {
        worktree: id,
        method,
        force: options.has("force"),
        allows_rewriting_pushed_branch: options.has("rewrite-pushed"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::words;

    fn holding() -> ProjectReference {
        ProjectReference::Holding {
            directory: "/code".to_owned(),
        }
    }

    #[test]
    fn a_new_worktree_starts_a_branch_and_selects_it_unless_told_otherwise() {
        let order = worktree_order("feat".to_owned(), holding(), &[]).unwrap();
        assert!(order.creates_branch && order.selects_worktree);
        assert_eq!(order.start_point, None);

        let order = worktree_order(
            "feat".to_owned(),
            holding(),
            &words(&["--from", "v2", "--background"]),
        )
        .unwrap();
        assert_eq!(order.start_point.as_deref(), Some("v2"));
        assert!(!order.selects_worktree);
    }

    #[test]
    fn from_beside_existing_is_a_usage_error() {
        let refused = worktree_order(
            "feat".to_owned(),
            holding(),
            &words(&["--existing", "--from", "main"]),
        );
        assert!(
            refused
                .unwrap_err()
                .message
                .contains("--existing makes none")
        );
    }

    #[test]
    fn forcing_the_branch_deletion_deletes_the_branch() {
        let order = removal_order("w-1".into(), &words(&["--force-delete-branch"])).unwrap();
        assert!(order.deletes_branch && order.forces_branch_deletion && !order.force);
        let plain = removal_order("w-1".into(), &[]).unwrap();
        assert!(!plain.deletes_branch);
    }
}
