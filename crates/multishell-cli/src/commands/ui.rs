//! `ui show` and `ui hide`: what the menu item or a click opens and closes;
//! `ui switcher` and `ui dismiss`.

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::control::{ControlRequest, ControlView, QuickSwitcherOrder};

use super::{UI, not_in_this_build};
use crate::Environment;
use crate::arguments::{no_options, positionals};
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

/// The Swift helper's other `ui` subcommands.
const LATER_SUBCOMMANDS: [&str; 1] = ["filter"];
/// The Swift helper's other views, which land with the windows they open.
const LATER_VIEWS: [&str; 2] = ["project-settings", "settings"];
/// What only `ui show` opens beside the views, a worktree's services' pages.
const LATER_PAGES: [&str; 2] = ["ci", "pull-request"];

pub(super) fn run_ui(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    if subcommand == "switcher" {
        return ask(&switcher_request(&words, &option_words)?, environment);
    }
    let request = match (subcommand.as_str(), words.as_slice()) {
        ("dismiss", []) => ControlRequest::DismissPresentation {},
        ("show" | "hide", [view]) if LATER_VIEWS.contains(&view.as_str()) => {
            return Err(not_in_this_build(&format!("{UI} {subcommand} {view}")).into());
        }
        ("show", [page]) if LATER_PAGES.contains(&page.as_str()) => {
            return Err(not_in_this_build(&format!("{UI} {subcommand} {page}")).into());
        }
        ("show", [view]) => ControlRequest::ShowView {
            view: control_view(view, &LATER_PAGES)?,
        },
        ("hide", [view]) => ControlRequest::HideView {
            view: control_view(view, &[])?,
        },
        ("show" | "hide", []) => {
            return Err(UsageError::new(format!("ui {subcommand} needs a VIEW"), UI).into());
        }
        ("show" | "hide", _) => {
            return Err(UsageError::new(format!("ui {subcommand} takes one VIEW"), UI).into());
        }
        ("menu", []) => return Err(not_in_this_build(&format!("{UI} menu")).into()),
        ("menu", titles) => ControlRequest::PerformMenuItem {
            path: menu_path(titles),
        },
        (later, _) if LATER_SUBCOMMANDS.contains(&later) => {
            return Err(not_in_this_build(&format!("{UI} {later}")).into());
        }
        _ => return Err(needs_a_subcommand().into()),
    };
    no_options(&option_words, UI)?;
    ask(&request, environment)
}

/// `[TEXT] [--scope SCOPE] [--next | --previous] [--choose]`; the app
/// checks the scope, so its words stay the app's.
fn switcher_request(
    words: &[String],
    option_words: &[String],
) -> Result<ControlRequest, UsageError> {
    if words.len() > 1 {
        return Err(UsageError::new(
            "ui switcher takes one TEXT; quote one with spaces",
            UI,
        ));
    }
    let options = CommandOptions::parse(
        option_words,
        &["scope"],
        &["next", "previous", "choose"],
        UI,
    )?;
    let step = match (options.has("next"), options.has("previous")) {
        (true, true) => {
            return Err(UsageError::new(
                "ui switcher takes --next or --previous, not both",
                UI,
            ));
        }
        (true, false) => Some(CycleDirection::Next),
        (false, true) => Some(CycleDirection::Previous),
        (false, false) => None,
    };
    Ok(ControlRequest::QuickSwitcher {
        order: QuickSwitcherOrder {
            scope: options.get("scope").map(str::to_owned),
            text: words.first().cloned(),
            step,
            chooses_selected: options.has("choose"),
        },
    })
}

/// One word as `View > Files Pane`, or each title a word of its own.
fn menu_path(titles: &[String]) -> Vec<String> {
    match titles {
        [path] => path.split(" > ").map(str::to_owned).collect(),
        titles => titles.to_vec(),
    }
}

/// `also` are the words the command takes beside a view, listed after them.
fn control_view(word: &str, also: &[&str]) -> Result<ControlView, UsageError> {
    ControlView::from_word(word).ok_or_else(|| {
        let views: Vec<&str> = ControlView::ALL
            .map(ControlView::word)
            .into_iter()
            .chain(LATER_VIEWS)
            .chain(also.iter().copied())
            .collect();
        let views = views.join(", ");
        UsageError::new(format!("no view {word}; the views are {views}"), UI)
    })
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "ui needs: show VIEW, hide VIEW, filter [TEXT], dismiss, menu or switcher",
        UI,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_error::Failure;

    #[test]
    fn a_view_is_read_by_the_word_the_swift_helper_spelled_it_with() {
        assert_eq!(control_view("board", &[]).unwrap(), ControlView::AgentBoard);
        assert_eq!(
            control_view("all-terminals", &[]).unwrap(),
            ControlView::AllTerminals
        );
    }

    fn refusal(words: &str) -> String {
        let arguments: Vec<String> = words.split(' ').map(str::to_owned).collect();
        match run_ui(&arguments, &crate::Environment::new()) {
            Err(Failure::Usage(error)) => error.message,
            _ => panic!("no usage error for {words}"),
        }
    }

    #[test]
    fn an_unknown_view_lists_the_views_the_swift_helper_did() {
        assert_eq!(
            refusal("show boards"),
            "no view boards; the views are board, all-terminals, project-settings, settings, \
             ci, pull-request"
        );
        assert_eq!(
            refusal("hide ci"),
            "no view ci; the views are board, all-terminals, project-settings, settings"
        );
    }

    #[test]
    fn a_menu_path_is_one_word_split_at_its_arrows_or_a_word_a_title() {
        let path = |words: &[&str]| {
            menu_path(&words.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>())
        };

        assert_eq!(path(&["View > Files Pane"]), ["View", "Files Pane"]);
        assert_eq!(path(&["View", "Files Pane"]), ["View", "Files Pane"]);
    }

    fn switcher(words: &[&str]) -> Result<ControlRequest, UsageError> {
        let arguments: Vec<String> = words.iter().map(|it| (*it).to_owned()).collect();
        let (words, option_words) = positionals(&arguments);
        switcher_request(&words, &option_words)
    }

    #[test]
    fn ui_switcher_reads_its_text_scope_step_and_choice() {
        assert_eq!(
            switcher(&["split", "--scope", "commands", "--next", "--choose"]).unwrap(),
            ControlRequest::QuickSwitcher {
                order: QuickSwitcherOrder {
                    scope: Some("commands".to_owned()),
                    text: Some("split".to_owned()),
                    step: Some(CycleDirection::Next),
                    chooses_selected: true,
                },
            }
        );
        assert_eq!(
            switcher(&[]).unwrap(),
            ControlRequest::QuickSwitcher {
                order: QuickSwitcherOrder::default(),
            }
        );
    }

    #[test]
    fn ui_switcher_refuses_both_steps_and_a_second_text() {
        assert_eq!(
            switcher(&["--next", "--previous"]).unwrap_err().message,
            "ui switcher takes --next or --previous, not both"
        );
        assert_eq!(
            switcher(&["a", "b"]).unwrap_err().message,
            "ui switcher takes one TEXT; quote one with spaces"
        );
    }

    #[test]
    fn ui_with_no_subcommand_lists_every_one_the_swift_helper_did() {
        assert_eq!(
            refusal("wave"),
            "ui needs: show VIEW, hide VIEW, filter [TEXT], dismiss, menu or switcher"
        );
    }
}
