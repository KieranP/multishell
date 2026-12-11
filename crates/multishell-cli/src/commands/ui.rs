//! `ui show` and `ui hide`: what the menu item or a click opens and closes.

use multishell_daemon::control::{ControlRequest, ControlView};

use super::{UI, not_in_this_build};
use crate::Environment;
use crate::arguments::{no_options, positionals};
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

/// The Swift helper's other `ui` subcommands.
const LATER_SUBCOMMANDS: [&str; 3] = ["dismiss", "filter", "switcher"];
/// The Swift helper's other views, which land with the windows they open.
const LATER_VIEWS: [&str; 2] = ["project-settings", "settings"];
/// What only `ui show` opens beside the views, a worktree's services' pages.
const LATER_PAGES: [&str; 2] = ["ci", "pull-request"];

pub(super) fn run_ui(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    let request = match (subcommand.as_str(), words.as_slice()) {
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

    #[test]
    fn ui_with_no_subcommand_lists_every_one_the_swift_helper_did() {
        assert_eq!(
            refusal("wave"),
            "ui needs: show VIEW, hide VIEW, filter [TEXT], dismiss, menu or switcher"
        );
    }
}
