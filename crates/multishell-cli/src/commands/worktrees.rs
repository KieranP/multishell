//! `worktrees list`, `add`, `remove`, `update`, `show`, `rename`, `select`,
//! `auto-rename`, `hide`, `unhide`, `clear-status` and `resize-groups`.

use multishell_daemon::control::{
    ControlRequest, NewWorktreeOrder, ProjectReference, WorktreeRemovalOrder, WorktreeUpdateOrder,
    control_id,
};
use multishell_daemon::worktrees::UpdateMethod;

use super::WORKTREES;
use crate::Environment;
use crate::arguments::{
    absolute_path, given_name, no_options, positionals, project_id, shares, worktree_id,
};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_worktrees(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("list", [] | [_]) => {
            no_options(&option_words, WORKTREES)?;
            let project = words
                .first()
                .map(|it| project_id(it, WORKTREES))
                .transpose()?;
            ask(&ControlRequest::ListWorktrees { project }, environment)
        }
        ("add", [only]) if control_id::is_project(only) => Err(UsageError::new(
            "worktrees add needs a BRANCH after the PROJECT_ID",
            WORKTREES,
        )
        .into()),
        ("add", [_] | [_, _]) => {
            let project = match words.as_slice() {
                [project, _] => ProjectReference::Id {
                    id: project_id(project, WORKTREES)?,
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
            let order = removal_order(worktree_id(id, WORKTREES)?, &option_words)?;
            ask_without_timeout(&ControlRequest::RemoveWorktree { order }, environment)
        }
        ("update", [id]) => {
            let order = update_order(worktree_id(id, WORKTREES)?, &option_words)?;
            ask_without_timeout(&ControlRequest::UpdateWorktree { order }, environment)
        }
        ("show", [id]) => {
            no_options(&option_words, WORKTREES)?;
            let id = worktree_id(id, WORKTREES)?;
            ask(&ControlRequest::DescribeWorktree { id }, environment)
        }
        ("rename", [_] | [_, _]) => {
            no_options(&option_words, WORKTREES)?;
            let id = worktree_id(&words[0], WORKTREES)?;
            let name = given_name(&words);
            ask(&ControlRequest::RenameWorktree { id, name }, environment)
        }
        ("auto-rename", [id]) => {
            no_options(&option_words, WORKTREES)?;
            let id = worktree_id(id, WORKTREES)?;
            ask(&ControlRequest::AutoRenameWorktree { id }, environment)
        }
        ("select", [id]) => {
            no_options(&option_words, WORKTREES)?;
            let id = worktree_id(id, WORKTREES)?;
            ask(&ControlRequest::SelectWorktree { id }, environment)
        }
        (word @ ("hide" | "unhide"), [id]) => {
            no_options(&option_words, WORKTREES)?;
            let request = ControlRequest::SetWorktreeHidden {
                id: worktree_id(id, WORKTREES)?,
                hidden: word == "hide",
            };
            ask(&request, environment)
        }
        ("clear-status", [id]) => {
            no_options(&option_words, WORKTREES)?;
            let id = worktree_id(id, WORKTREES)?;
            ask(&ControlRequest::ClearWorktreeState { id }, environment)
        }
        ("resize-groups", [_]) => Err(UsageError::new(
            "worktrees resize-groups takes a SHARE for each group",
            WORKTREES,
        )
        .into()),
        ("resize-groups", [id, given @ ..]) => {
            no_options(&option_words, WORKTREES)?;
            let request = ControlRequest::ResizeGroups {
                worktree: worktree_id(id, WORKTREES)?,
                shares: shares(given, WORKTREES)?,
            };
            ask(&request, environment)
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "worktrees needs: list, add, show, rename, remove, update, select, auto-rename, hide, \
         unhide, clear-status or resize-groups",
        WORKTREES,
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
        WORKTREES,
    )?;
    let creates_branch = !options.has("existing");
    if !creates_branch && options.get("from").is_some() {
        return Err(UsageError::new(
            "--from is where a new branch starts; --existing makes none",
            WORKTREES,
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

fn removal_order(id: String, option_words: &[String]) -> Result<WorktreeRemovalOrder, UsageError> {
    let options = CommandOptions::parse(
        option_words,
        &[],
        &["delete-branch", "force-delete-branch", "force"],
        WORKTREES,
    )?;
    let forces_branch_deletion = options.has("force-delete-branch");
    Ok(WorktreeRemovalOrder {
        worktree_id: id,
        deletes_branch: forces_branch_deletion || options.has("delete-branch"),
        forces_branch_deletion,
        force: options.has("force"),
    })
}

fn update_order(id: String, option_words: &[String]) -> Result<WorktreeUpdateOrder, UsageError> {
    let options = CommandOptions::parse(
        option_words,
        &[],
        &["merge", "rebase", "force", "rewrite-pushed"],
        WORKTREES,
    )?;
    let method = match (options.has("merge"), options.has("rebase")) {
        (true, false) => UpdateMethod::Merge,
        (false, true) => UpdateMethod::Rebase,
        _ => {
            return Err(UsageError::new(
                "worktrees update takes one of --merge or --rebase",
                WORKTREES,
            ));
        }
    };
    Ok(WorktreeUpdateOrder {
        worktree_id: id,
        method,
        force: options.has("force"),
        allows_rewriting_pushed_branch: options.has("rewrite-pushed"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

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
        let order = removal_order("w-1".to_owned(), &words(&["--force-delete-branch"])).unwrap();
        assert!(order.deletes_branch && order.forces_branch_deletion && !order.force);
        let plain = removal_order("w-1".to_owned(), &[]).unwrap();
        assert!(!plain.deletes_branch);
    }
}
