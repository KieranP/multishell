//! `ui show` and `ui hide`: what the menu item or a click opens and closes;
//! `ui show pull-request` and `ci`, as a row's glyph does; `ui filter`,
//! `ui switcher` and `ui dismiss`.

use multishell_core::shared::files_panel::ServicePage;
use multishell_daemon::control::{
    ControlRequest, ControlSettingsPage, ControlView, QuickSwitcherOrder,
};

use super::UI;
use crate::Environment;
use crate::arguments::{direction, no_options, positionals, project_id, worktree_id};
use crate::command_options::CommandOptions;
use crate::control::ask;
use crate::usage_error::{Failure, Outcome, UsageError};
use crate::worktree_option::calling_worktree;

pub(super) fn run_ui(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    if subcommand == "switcher" {
        return ask(&switcher_request(&words, &option_words)?, environment);
    }
    if subcommand == "show" {
        return ask(
            &show_request(&words, &option_words, environment)?,
            environment,
        );
    }
    no_options(&option_words, UI)?;
    let request = match (subcommand.as_str(), words.as_slice()) {
        ("hide", [view]) => ControlRequest::HideView {
            view: control_view(view, &[])?,
        },
        ("filter", [] | [_]) => ControlRequest::FilterSidebar {
            text: words.first().cloned().unwrap_or_default(),
        },
        ("dismiss", []) => ControlRequest::DismissPresentation {},
        ("menu", []) => ControlRequest::ListMenuItems {},
        ("menu", titles) => ControlRequest::PerformMenuItem {
            path: menu_path(titles),
        },
        _ => return Err(needs_a_subcommand().into()),
    };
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
    let step = direction(&options, "ui switcher", UI)?;
    Ok(ControlRequest::QuickSwitcher {
        order: QuickSwitcherOrder {
            scope: options.get("scope").map(str::to_owned),
            text: words.first().cloned(),
            step,
            chooses_selected: options.has("choose"),
        },
    })
}

/// `VIEW [ID] [--page PAGE]`, or a service page and its worktree.
fn show_request(
    words: &[String],
    option_words: &[String],
    environment: &Environment,
) -> Result<ControlRequest, Failure> {
    let (view, id) = match words {
        [] => return Err(UsageError::new("ui show needs a VIEW", UI).into()),
        [view] => (view, None),
        [view, id] => (view, Some(id)),
        _ => {
            return Err(UsageError::new("ui show takes a VIEW and at most one ID", UI).into());
        }
    };
    let Some(page) = ServicePage::from_command_name(view) else {
        return Ok(show_view_request(view, id, option_words)?);
    };
    no_options(option_words, UI)?;
    Ok(ControlRequest::ShowServicePage {
        page,
        worktree: match id {
            Some(id) => Some(worktree_id(id, UI)?),
            None => calling_worktree(environment)?,
        },
    })
}

/// A view, or the Settings window on one of its pages, asked for with its
/// scope in one request, so a refused page moves nothing.
fn show_view_request(
    word: &str,
    project: Option<&String>,
    option_words: &[String],
) -> Result<ControlRequest, UsageError> {
    let view = control_view(word, &ServicePage::ALL.map(ServicePage::command_name))?;
    if project.is_some() && view != ControlView::ProjectSettings {
        return Err(UsageError::new(
            "only project-settings takes a PROJECT_ID, and pull-request and ci a WORKTREE_ID",
            UI,
        ));
    }
    let options = CommandOptions::parse(option_words, &["page"], &[], UI)?;
    let page = options
        .get("page")
        .map(|word| settings_page(word, view))
        .transpose()?;
    let project = project.map(|id| project_id(id, UI)).transpose()?;
    Ok(match page {
        None => ControlRequest::ShowView { view, project },
        Some(page) => ControlRequest::ShowSettingsPage {
            page,
            is_in_project: view == ControlView::ProjectSettings,
            project,
        },
    })
}

fn settings_page(word: &str, view: ControlView) -> Result<ControlSettingsPage, UsageError> {
    if !matches!(view, ControlView::Settings | ControlView::ProjectSettings) {
        return Err(UsageError::new(
            "only settings and project-settings take --page",
            UI,
        ));
    }
    ControlSettingsPage::from_word(word).ok_or_else(|| {
        let pages: Vec<&str> = ControlSettingsPage::ALL
            .map(ControlSettingsPage::word)
            .into();
        UsageError::new(
            format!(
                "no settings page {word}; the pages are {}",
                pages.join(", ")
            ),
            UI,
        )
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
    use multishell_core::shared::cycle_direction::CycleDirection;

    use super::*;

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
    fn ui_hide_without_its_one_view_lists_the_subcommands_as_the_swift_helper_did() {
        for words in ["hide", "hide board settings"] {
            assert_eq!(
                refusal(words),
                "ui needs: show VIEW, hide VIEW, filter [TEXT], dismiss, menu or switcher"
            );
        }
        assert_eq!(refusal("show"), "ui show needs a VIEW");
    }

    #[test]
    fn an_option_ui_does_not_take_is_named_before_anything_else_is() {
        for words in ["hide --foo", "filter a b --foo", "wave --foo"] {
            assert_eq!(refusal(words), "unexpected argument --foo", "{words}");
        }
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

    fn show(words: &str) -> Result<ControlRequest, String> {
        let arguments: Vec<String> = words.split(' ').map(str::to_owned).collect();
        let (words, option_words) = positionals(&arguments);
        show_view_request(&words[0], words.get(1), &option_words).map_err(|error| error.message)
    }

    #[test]
    fn a_settings_page_is_asked_for_with_its_scope_and_project_in_one_request() {
        assert_eq!(
            show("project-settings p-0000abcd --page hooks-create"),
            Ok(ControlRequest::ShowSettingsPage {
                page: ControlSettingsPage::HooksCreate,
                is_in_project: true,
                project: Some("p-0000abcd".to_owned()),
            })
        );
        assert_eq!(
            show("settings"),
            Ok(ControlRequest::ShowView {
                view: ControlView::Settings,
                project: None,
            })
        );
    }

    #[test]
    fn a_page_or_project_given_where_none_is_taken_is_refused_as_the_swift_helper_did() {
        assert_eq!(
            show("board --page general"),
            Err("only settings and project-settings take --page".to_owned())
        );
        assert_eq!(
            show("settings p-0000abcd"),
            Err(
                "only project-settings takes a PROJECT_ID, and pull-request and ci a WORKTREE_ID"
                    .to_owned()
            )
        );
        assert!(
            show("settings --page fonts")
                .unwrap_err()
                .starts_with("no settings page fonts; the pages are actions, agent-hooks, ")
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
