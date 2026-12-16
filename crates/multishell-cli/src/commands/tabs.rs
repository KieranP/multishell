//! `tabs list`, `show`, `open` and what opens, moves, names, resizes, searches
//! or closes one.

use multishell_daemon::control::{ControlRequest, FindBarAction, NewTabOrder, TabPlacement};

use super::TABS;
use crate::Environment;
use crate::arguments::{
    command_to_run, direction, find_action, given_name, is_forced, no_options, positionals, shares,
    split_at_double_dash, split_path, tab_or_pane_id, worktree_id,
};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_once_read};
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_tabs(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    // Its `--` starts a command, not more words.
    if subcommand == "open" {
        let request = ControlRequest::NewTab {
            order: tab_order(rest)?,
        };
        return ask(&request, environment);
    }
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("list", [] | [_]) => {
            no_options(&option_words, TABS)?;
            let worktree = words.first().map(|it| worktree_id(it, TABS)).transpose()?;
            ask(&ControlRequest::ListTabs { worktree }, environment)
        }
        ("show", [id]) => {
            no_options(&option_words, TABS)?;
            let id = tab_or_pane_id(id, TABS)?;
            ask(&ControlRequest::DescribeTab { id }, environment)
        }
        ("rename", [id] | [id, _]) => {
            no_options(&option_words, TABS)?;
            let request = ControlRequest::RenameTab {
                id: tab_or_pane_id(id, TABS)?,
                title: given_name(&words),
            };
            ask(&request, environment)
        }
        ("clear-status", [id]) => {
            no_options(&option_words, TABS)?;
            let id = tab_or_pane_id(id, TABS)?;
            ask(&ControlRequest::ClearTabState { id }, environment)
        }
        ("open-all-changes", [worktree]) => {
            no_options(&option_words, TABS)?;
            let worktree = worktree_id(worktree, TABS)?;
            ask(&ControlRequest::OpenAllChangesTab { worktree }, environment)
        }
        ("open-file", [worktree, path]) => {
            no_options(&option_words, TABS)?;
            let request = ControlRequest::OpenFileTab {
                worktree: worktree_id(worktree, TABS)?,
                path: path.clone(),
            };
            ask(&request, environment)
        }
        ("step", [id]) => {
            let options = CommandOptions::parse(&option_words, &[], &["next", "previous"], TABS)?;
            let Some(direction) = direction(&options, "tabs step", TABS)? else {
                return Err(
                    UsageError::new("tabs step needs one of --next or --previous", TABS).into(),
                );
            };
            let tab = tab_or_pane_id(id, TABS)?;
            ask_once_read(
                &ControlRequest::StepToChange { tab, direction },
                Some(tab),
                environment,
            )
        }
        ("find", [id, text @ ..]) if text.len() <= 1 => {
            let action = find_action(text.first(), &option_words, "tabs find", TABS)?;
            let id = tab_or_pane_id(id, TABS)?;
            let is_close = action == FindBarAction::Close {};
            let request = ControlRequest::FindInFileTab { id, action };
            // Closing needs no rows; the rest are refused while they are read.
            if is_close {
                ask(&request, environment)
            } else {
                ask_once_read(&request, Some(id), environment)
            }
        }
        ("select", [id]) => {
            no_options(&option_words, TABS)?;
            let id = tab_or_pane_id(id, TABS)?;
            ask(&ControlRequest::SelectTab { id }, environment)
        }
        ("close", [id]) => {
            let force = is_forced(&option_words, TABS)?;
            let id = tab_or_pane_id(id, TABS)?;
            ask(&ControlRequest::CloseTab { id, force }, environment)
        }
        ("move", [id]) => {
            let request = tab_move(tab_or_pane_id(id, TABS)?, &option_words)?;
            ask(&request, environment)
        }
        ("resize", [_] | [_, _]) => Err(UsageError::new(
            "tabs resize takes a SHARE for each side of the split, two at least, before --at",
            TABS,
        )
        .into()),
        ("resize", [id, given @ ..]) => {
            let options = CommandOptions::parse(&option_words, &["at"], &[], TABS)?;
            let request = ControlRequest::ResizeSplit {
                tab: tab_or_pane_id(id, TABS)?,
                path: options
                    .get("at")
                    .map(|at| split_path(at, TABS))
                    .transpose()?
                    .unwrap_or_default(),
                shares: shares(given, TABS)?,
            };
            ask(&request, environment)
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "tabs needs: list, open, open-all-changes, open-file, show, select, close, move, \
         rename, resize, clear-status, step or find",
        TABS,
    )
}

/// One of `--before TAB_ID`, `--after TAB_ID`, `--worktree WORKTREE_ID` and
/// `--new-group`, as the drag or the menu item it stands for.
fn tab_move(id: uuid::Uuid, option_words: &[String]) -> Result<ControlRequest, UsageError> {
    let wrong = || {
        UsageError::new(
            "tabs move needs one of --before TAB_ID, --after TAB_ID, --worktree WORKTREE_ID \
             or --new-group",
            TABS,
        )
    };
    let options = CommandOptions::parse(
        option_words,
        &["before", "after", "worktree"],
        &["new-group"],
        TABS,
    )?;
    let asked = [
        options.get("before").map(|it| (TabPlacement::Before, it)),
        options.get("after").map(|it| (TabPlacement::After, it)),
    ];
    let beside: Vec<_> = asked.into_iter().flatten().collect();
    let worktree = options.get("worktree");
    let count =
        beside.len() + usize::from(worktree.is_some()) + usize::from(options.has("new-group"));
    if count != 1 {
        return Err(wrong());
    }
    if let Some((placement, anchor)) = beside.first() {
        return Ok(ControlRequest::MoveTab {
            id,
            placement: *placement,
            anchor: tab_or_pane_id(anchor, TABS)?,
        });
    }
    if let Some(worktree) = worktree {
        return Ok(ControlRequest::MoveTabToWorktree {
            id,
            worktree: worktree_id(worktree, TABS)?,
        });
    }
    Ok(ControlRequest::MoveTabToNewGroup { id })
}

fn tab_order(arguments: &[String]) -> Result<NewTabOrder, UsageError> {
    let (head, command) = split_at_double_dash(arguments);
    let (words, option_words) = positionals(head);
    let [worktree] = words.as_slice() else {
        return Err(UsageError::new(
            "tabs open takes one WORKTREE_ID; a command goes after --",
            TABS,
        ));
    };
    let options = CommandOptions::parse(&option_words, &["agent", "prompt"], &[], TABS)?;
    Ok(NewTabOrder {
        worktree_id: worktree_id(worktree, TABS)?,
        agent_id: options.get("agent").map(str::to_owned),
        task: options.get("prompt").map(str::to_owned),
        command: command_to_run(command, &options, TABS)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_tab_order_takes_its_worktree_and_the_command_after_the_double_dash_whole() {
        let order = tab_order(&words(&["w-0123abcd", "--", "npm", "run", "--watch"])).unwrap();
        assert_eq!(order.worktree_id, "w-0123abcd");
        assert_eq!(order.command, Some(words(&["npm", "run", "--watch"])));
        assert_eq!(order.agent_id, None);
    }

    const TAB: &str = "E621E1F8-C36C-495A-93FC-0C247A3E6E5F";

    #[test]
    fn a_move_takes_exactly_one_of_its_four_destinations() {
        let id = uuid::Uuid::new_v4();
        assert!(matches!(
            tab_move(id, &words(&["--new-group"])),
            Ok(ControlRequest::MoveTabToNewGroup { .. })
        ));
        assert!(matches!(
            tab_move(id, &words(&["--before", TAB])),
            Ok(ControlRequest::MoveTab {
                placement: TabPlacement::Before,
                ..
            })
        ));
        assert!(matches!(
            tab_move(id, &words(&["--worktree", "w-0123abcd"])),
            Ok(ControlRequest::MoveTabToWorktree { .. })
        ));
        assert!(tab_move(id, &[]).is_err());
        assert!(tab_move(id, &words(&["--new-group", "--after", TAB])).is_err());
    }

    #[test]
    fn an_empty_command_or_an_agent_beside_one_is_a_usage_error() {
        for line in [
            &["w-0123abcd", "--"][..],
            &["w-0123abcd", "--agent", "claude", "--", "make"],
            &["main"],
            &[],
        ] {
            assert!(tab_order(&words(line)).is_err(), "{line:?}");
        }
    }
}
