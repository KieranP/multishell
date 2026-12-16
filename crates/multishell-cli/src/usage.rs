//! The helper's help: the overview, and each command's forms and details.

mod command_help;
mod environment_help;
mod help_group;
mod text_style;
mod texts;

use crate::agent_hooks::{AGENT_HOOK, INSTALL_AGENT_HOOKS, REMOVE_AGENT_HOOKS};
use crate::commands::{
    ACTIONS, BOARD, CI, CONFIG, DEBUG, FILES, INFO, OPEN, PANES, PR, PROJECTS, QUIT, REVIEW,
    SIDEBAR, TABS, UI, WINDOW, WORKTREES,
};
use crate::daemon::DAEMON;
use crate::relay::RELAY;
use crate::reports::{COMMAND_FINISHED, COMMAND_STARTED, STATE};
pub(crate) use command_help::CommandHelp;
use environment_help::{ENVIRONMENT_TOPIC, environment_help};
use help_group::{HelpEntry, HelpGroup};
pub(crate) use text_style::TextStyle;

pub(crate) const HELP_COMMANDS: [&str; 3] = ["help", "--help", "-h"];
pub(crate) const VERSION_TOPIC: &str = "--version";
/// What a usage error about the version names its topic, as Swift's did.
pub(crate) const VERSION_WORD: &str = "version";

/// The commands each usage text covers, its help titled by them all.
const TOPIC_TEXTS: [(&[&str], &str); 21] = [
    (&[VERSION_TOPIC], texts::VERSION),
    (&[STATE], texts::STATE),
    (
        &[COMMAND_STARTED, COMMAND_FINISHED, RELAY],
        texts::SHELL_REPORTS,
    ),
    (
        &[AGENT_HOOK, INSTALL_AGENT_HOOKS, REMOVE_AGENT_HOOKS],
        texts::AGENT_HOOKS,
    ),
    (&[ACTIONS], texts::ACTIONS),
    (&[INFO, OPEN, QUIT], texts::APP),
    (&[CONFIG], texts::CONFIG),
    (&[BOARD], texts::BOARD),
    (&[SIDEBAR], texts::SIDEBAR),
    (&[UI], texts::UI),
    (&[FILES], texts::FILES),
    (&[REVIEW], texts::REVIEW),
    (&[PR], texts::PR),
    (&[CI], texts::CI),
    (&[DEBUG], texts::DEBUG),
    (&[PROJECTS], texts::PROJECTS),
    (&[TABS], texts::TABS),
    (&[PANES], texts::PANES),
    (&[WINDOW], texts::WINDOW),
    (&[WORKTREES], texts::WORKTREES),
    (&[DAEMON], texts::DAEMON),
];

const OVERVIEW_GROUPS: [HelpGroup; 7] = [
    HelpGroup {
        title: "App",
        entries: &[
            HelpEntry {
                name: OPEN,
                summary: "Start the app, or bring it forward",
            },
            HelpEntry {
                name: QUIT,
                summary: "Quit without the confirmation",
            },
            HelpEntry {
                name: INFO,
                summary: "Pid, files, windows, anything up on screen",
            },
            HelpEntry {
                name: CONFIG,
                summary: "Read or change global settings",
            },
            HelpEntry {
                name: VERSION_TOPIC,
                summary: "The protocol versions this helper speaks",
            },
        ],
    },
    HelpGroup {
        title: "Projects and worktrees",
        entries: &[
            HelpEntry {
                name: PROJECTS,
                summary: "List, add, move, refresh, remove",
            },
            HelpEntry {
                name: WORKTREES,
                summary: "Create, show, select, hide, remove",
            },
            HelpEntry {
                name: ACTIONS,
                summary: "List and run a worktree's project actions",
            },
        ],
    },
    HelpGroup {
        title: "Tabs and panes",
        entries: &[
            HelpEntry {
                name: TABS,
                summary: "Open, show, move, rename, resize, close",
            },
            HelpEntry {
                name: PANES,
                summary: "Split, select, close",
            },
        ],
    },
    HelpGroup {
        title: "Review and services",
        entries: &[
            HelpEntry {
                name: REVIEW,
                summary: "List, add, send and clear review comments",
            },
            HelpEntry {
                name: PR,
                summary: "Send a pull request's checks and threads to an agent",
            },
            HelpEntry {
                name: CI,
                summary: "Send a CI run's failures to an agent",
            },
            HelpEntry {
                name: FILES,
                summary: "The Files panel's list",
            },
        ],
    },
    HelpGroup {
        title: "Interface",
        entries: &[
            HelpEntry {
                name: BOARD,
                summary: "The Agents Dashboard as drawn",
            },
            HelpEntry {
                name: SIDEBAR,
                summary: "The sidebar's rows as drawn",
            },
            HelpEntry {
                name: UI,
                summary: "Show and hide the Agents Dashboard, choose a menu item",
            },
            HelpEntry {
                name: WINDOW,
                summary: "The window's size",
            },
            HelpEntry {
                name: DEBUG,
                summary: "Screenshots, banners, a pane's state, service stand-ins",
            },
        ],
    },
    HelpGroup {
        title: "Hooks and shell integration",
        entries: &[
            HelpEntry {
                name: STATE,
                summary: "Report a pane's state, as a hook does",
            },
            HelpEntry {
                name: AGENT_HOOK,
                summary: "Report the state an agent's hook payload stands for",
            },
            HelpEntry {
                name: COMMAND_STARTED,
                summary: "Report a shell command starting",
            },
            HelpEntry {
                name: COMMAND_FINISHED,
                summary: "Report it finishing",
            },
            HelpEntry {
                name: RELAY,
                summary: "Report bash's commands from one process",
            },
            HelpEntry {
                name: INSTALL_AGENT_HOOKS,
                summary: "Write the hooks into an agent's file",
            },
            HelpEntry {
                name: REMOVE_AGENT_HOOKS,
                summary: "Take them back out",
            },
        ],
    },
    HelpGroup {
        title: "Remote hosts",
        entries: &[HelpEntry {
            name: DAEMON,
            summary: "Serve this host's shells to an app over ssh",
        }],
    },
];

const OVERVIEW_USAGE: HelpGroup = HelpGroup {
    title: "Usage",
    entries: &[
        HelpEntry {
            name: "multishell <command> <subcommand> [arguments]",
            summary: "",
        },
        HelpEntry {
            name: "multishell help <command>",
            summary: "A command's arguments",
        },
        HelpEntry {
            name: "multishell help environment",
            summary: "What a pane's shell is given",
        },
    ],
};

const OVERVIEW_EXAMPLES: [&str; 4] = [
    "multishell tabs open WORKTREE_ID -- npm run dev",
    "multishell window size 1280 800",
    "multishell debug screenshot window.png",
    "multishell review send",
];

const OVERVIEW_NOTES: &str = "\
Project ids look like p-3f9a2c1d, which projects list prints, and worktree
ids like w-8b1e04aa; tabs and panes have UUIDs, which tabs open prints.
Output is JSON. Given no worktree or tab, review, pr, ci, ui show
pull-request|ci and panes split use the pane this runs in. A debug
build's helper drives the debug app, a release build's the release app.";

/// One command's usage text, or `None` for a word that is not a command.
pub(crate) fn usage_of(topic: &str) -> Option<&'static str> {
    let topic = if topic == VERSION_WORD {
        VERSION_TOPIC
    } else {
        topic
    };
    TOPIC_TEXTS
        .into_iter()
        .find(|(words, _)| words.contains(&topic))
        .map(|(_, text)| text)
}

/// The overview where no topic or `help` is asked for; `None` for a word
/// that is neither a command nor the environment.
pub(crate) fn help_on(topic: Option<&str>, style: TextStyle) -> Option<String> {
    let Some(topic) = topic.filter(|topic| !HELP_COMMANDS.contains(topic)) else {
        return Some(overview(style));
    };
    if topic == ENVIRONMENT_TOPIC {
        return Some(environment_help(style));
    }
    let text = usage_of(topic)?;
    let mut covered: Vec<&str> = TOPIC_TEXTS
        .into_iter()
        .filter(|(_, it)| *it == text)
        .flat_map(|(words, _)| words.iter().copied())
        .collect();
    covered.sort_by_key(|command| first_form(command, text));
    // A text covering several commands has no one summary.
    let summary = match covered.as_slice() {
        [only] => OVERVIEW_GROUPS
            .iter()
            .flat_map(|group| group.entries)
            .find(|entry| entry.name == *only)
            .map(|entry| entry.summary),
        _ => None,
    };
    let title = format!("multishell {}", covered.join(", "));
    Some(CommandHelp::new(text).rendered(&title, summary, style))
}

/// Where `command`'s first form starts, so a shared text's title follows its order.
fn first_form(command: &str, text: &str) -> usize {
    text.find(&format!("usage: multishell {command}"))
        .unwrap_or(text.len())
}

pub(crate) fn overview(style: TextStyle) -> String {
    let mut sections = vec![
        style.bold("multishell") + ": drive the Multishell app from a shell or an agent",
        OVERVIEW_USAGE.rendered(style),
    ];
    sections.extend(OVERVIEW_GROUPS.iter().map(|group| group.rendered(style)));
    let mut examples = vec![style.bold("Examples")];
    examples.extend(
        OVERVIEW_EXAMPLES
            .iter()
            .map(|example| format!("  {example}")),
    );
    sections.push(examples.join("\n"));
    sections.push(OVERVIEW_NOTES.to_owned());
    sections.join("\n\n") + "\n"
}

/// Every word `multishell help` takes after it.
#[cfg(test)]
fn every_topic() -> Vec<&'static str> {
    TOPIC_TEXTS
        .into_iter()
        .flat_map(|(words, _)| words.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_hooks_help_names_every_agent_with_hooks_in_order() {
        let known: Vec<&str> = multishell_daemon::agent_hooks::integrations()
            .map(|it| it.id)
            .collect();
        let sentence = format!("Known agents:\n    {}.", known.join(", "));
        assert!(texts::AGENT_HOOKS.contains(&sentence), "{sentence}");
    }

    #[test]
    fn every_form_this_build_answers_is_in_its_commands_help() {
        let forms = [
            "panes split [--down]",
            "panes select PANE_ID",
            "panes close PANE_ID [--force]",
            "panes clear-status PANE_ID",
            "tabs list [WORKTREE_ID]",
            "tabs show TAB_ID",
            "tabs rename TAB_ID [--] [TITLE]",
            "tabs clear-status TAB_ID",
            "tabs close TAB_ID [--force]",
            "tabs move TAB_ID --before TAB_ID",
            "tabs move TAB_ID --worktree WORKTREE_ID",
            "tabs move TAB_ID --new-group",
            "tabs resize TAB_ID SHARE...",
            "window full-screen on|off",
            "window sidebar-width WIDTH",
            "window panel-width WIDTH",
            "worktrees clear-status WORKTREE_ID",
            "worktrees resize-groups WORKTREE_ID SHARE...",
        ];
        for form in forms {
            let topic = form.split(' ').next().unwrap();
            let text = usage_of(topic).unwrap_or_else(|| panic!("{topic} has no help"));
            assert!(
                text.contains(&format!("usage: multishell {form}")),
                "{form}"
            );
        }
        assert!(
            usage_of(WORKTREES)
                .unwrap()
                .contains("[--agent ID] [--prompt TEXT]")
        );
    }

    #[test]
    fn the_overview_lists_every_command_and_each_has_help() {
        let listed: Vec<&str> = OVERVIEW_GROUPS
            .iter()
            .flat_map(|group| group.entries)
            .map(|entry| entry.name)
            .collect();
        for topic in every_topic() {
            assert!(listed.contains(&topic), "{topic} is not in the overview");
        }
        for name in listed {
            assert!(
                help_on(Some(name), TextStyle::plain()).is_some(),
                "{name} has no help"
            );
        }
    }

    #[test]
    fn a_commands_synopsis_holds_every_form_and_each_form_group_is_explained() {
        for topic in every_topic() {
            let text = usage_of(topic).unwrap();
            let help = CommandHelp::new(text);
            let forms = text
                .lines()
                .filter(|line| line.starts_with("usage: "))
                .count();
            let unmarked: Vec<&str> = text
                .lines()
                .filter(|line| {
                    !line.starts_with("usage: ") && line.trim_start().starts_with("multishell ")
                })
                .collect();
            let listed = help
                .synopsis()
                .iter()
                .filter(|line| line.starts_with("  multishell "))
                .count();

            assert_eq!(listed, forms, "{topic}");
            assert!(
                unmarked.is_empty(),
                "{topic} has a form without its usage: {unmarked:?}"
            );
            assert!(
                help.blocks.iter().all(|block| !block.prose.is_empty()),
                "{topic} has a form unexplained"
            );
        }
    }

    #[test]
    fn every_form_continues_under_its_first_argument() {
        for topic in every_topic() {
            let help = CommandHelp::new(usage_of(topic).unwrap());
            for form in help.blocks.iter().flat_map(|block| &block.forms) {
                let Some(continuation) = form.get(1) else {
                    continue;
                };
                let first_argument: usize = form[0]
                    .split(' ')
                    .take_while(|word| {
                        word.chars()
                            .all(|it| it.is_lowercase() || it == '-' || it == '|')
                    })
                    .map(|word| word.chars().count() + 1)
                    .sum();
                let indent = continuation.len() - continuation.trim_start().len();
                assert_eq!(indent, first_argument, "{}", form[0]);
            }
        }
    }

    #[test]
    fn no_line_of_any_help_runs_past_eighty_columns() {
        let topics = [None, Some(ENVIRONMENT_TOPIC)]
            .into_iter()
            .chain(every_topic().into_iter().map(Some));
        for topic in topics {
            let help = help_on(topic, TextStyle::plain()).unwrap();
            for line in help.lines() {
                assert!(line.chars().count() <= 80, "{topic:?}: {line}");
            }
        }
    }
}
