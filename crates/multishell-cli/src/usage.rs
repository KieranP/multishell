//! The helper's help: the overview, and each command's forms and details.

mod command_help;
mod environment_help;
mod help_group;
mod text_style;
mod texts;

use multishell_daemon::SERVE_COMMAND;
use multishell_daemon::agent_hooks::AGENT_HOOK;

use crate::agent_hooks::{INSTALL_AGENT_HOOKS, REMOVE_AGENT_HOOKS};
use crate::commands::{
    ACTIONS, BOARD, CI, CONFIG, DEBUG, FILES, INFO, OPEN, PANES, PR, PROJECTS, QUIT, REVIEW,
    SIDEBAR, TABS, UI, WINDOW, WORKTREES,
};
use crate::outcome::{FormsShown, UsageError};
use crate::relay::RELAY;
use crate::reports::{COMMAND_FINISHED, COMMAND_STARTED, STATE};
pub(crate) use command_help::CommandHelp;
use environment_help::{ENVIRONMENT_TOPIC, environment_help};
use help_group::{HelpEntry, HelpGroup};
pub(crate) use text_style::TextStyle;

pub(crate) const HELP_COMMANDS: [&str; 3] = ["help", "--help", "-h"];
pub(crate) const VERSION_TOPIC: &str = "--version";
/// What a usage error about the version sends the user to `help` for.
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
    (&[SERVE_COMMAND], texts::DAEMON),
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
                summary: "Read or change global and project settings",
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
                summary: "Add, remove, order, fetch, refresh",
            },
            HelpEntry {
                name: WORKTREES,
                summary: "Create, show, update from base, hide, remove",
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
                summary: "Split, type, paste, press keys, read, wait",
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
                summary: "Views, settings, dialogs, menus, the switcher",
            },
            HelpEntry {
                name: WINDOW,
                summary: "Window and panel sizes",
            },
            HelpEntry {
                name: DEBUG,
                summary: "Samples, logs, screenshots, service stand-ins",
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
            name: SERVE_COMMAND,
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

const OVERVIEW_EXAMPLES: [&str; 5] = [
    "multishell worktrees add feat/login --agent claude --prompt \"Add login\"",
    "multishell tabs open WORKTREE_ID -- npm run dev",
    "multishell panes split --down --agent codex",
    "multishell panes read PANE_ID --lines 40 --plain",
    "multishell review send",
];

const OVERVIEW_NOTES: &str = "\
Ids come from the list commands: p-3f9a2c1d and w-8b1e04aa for projects
and worktrees, UUIDs for tabs and panes. Options go after the words, and
a value may be joined to its option: --lines 40 or --lines=40. Output is
JSON; panes read and debug log print text with --plain. Given no worktree
or tab, review, pr, ci, ui show pull-request|ci and panes split use the
pane this runs in. A debug build's helper drives the debug app, a release
build's the release app.";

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

/// What a line's words come to where they fit none of `command`'s arms: the words
/// a known `subcommand` takes, or the subcommands there are.
pub(crate) fn misread_words(command: &str, subcommand: &str) -> UsageError {
    let taken = usage_of(command)
        .and_then(|text| CommandHelp::new(text).words_taken_by(command, subcommand));
    match taken {
        Some(words) => UsageError::new(format!("{command} {subcommand} takes {words}"))
            .showing(FormsShown::Subcommand),
        None => needs_a_subcommand(command),
    }
}

pub(crate) fn subcommand_of<'a>(
    command: &str,
    arguments: &'a [String],
) -> Result<(&'a str, &'a [String]), UsageError> {
    match arguments.split_first() {
        Some((subcommand, rest)) => Ok((subcommand.as_str(), rest)),
        None => Err(needs_a_subcommand(command)),
    }
}

pub(crate) fn needs_a_subcommand(command: &str) -> UsageError {
    let help = CommandHelp::new(usage_of(command).unwrap_or_default());
    let subcommands = match help.subcommands(command).as_slice() {
        [first @ .., last] if !first.is_empty() => format!("{} or {last}", first.join(", ")),
        few => few.concat(),
    };
    UsageError::new(format!("{command} needs: {subcommands}"))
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
    use multishell_core::shared::command_word::CommandWord;
    use multishell_daemon::control::{ControlKey, ControlSettingsPage, ReportedState};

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
    fn the_ui_help_names_every_settings_page() {
        let help: Vec<&str> = texts::UI
            .split(|it: char| !it.is_ascii_lowercase() && it != '-')
            .collect();
        for page in ControlSettingsPage::ALL {
            assert!(help.contains(&page.word()), "{page:?}");
        }
    }

    #[test]
    fn the_panes_help_names_every_named_key_in_order() {
        let (function_keys, named): (Vec<&str>, Vec<&str>) =
            ControlKey::NAMES.into_iter().partition(|name| {
                name.strip_prefix('f')
                    .is_some_and(|number| number.parse::<u8>().is_ok())
            });
        let (first, last) = (function_keys[0], function_keys[function_keys.len() - 1]);
        let sentence = format!("or {} or {first} to {last},", named.join(", "));

        assert!(unwrapped(texts::PANES).contains(&sentence), "{sentence}");
    }

    #[test]
    fn the_wait_and_the_state_help_name_every_state() {
        let mut states: Vec<&str> = ReportedState::ALL.iter().map(|it| it.word()).collect();
        let last = states.pop().unwrap();
        let waited_for = format!("(none, {} or {last})", states.join(", "));
        assert!(
            unwrapped(texts::PANES).contains(&waited_for),
            "{waited_for}"
        );

        let (_, reported) = texts::STATE.split_once("state <").unwrap();
        let (reported, _) = reported.split_once('>').unwrap();
        let mut reported: Vec<&str> = reported.split('|').collect();
        states.push(last);
        reported.sort_unstable();
        states.sort_unstable();
        assert_eq!(reported, states);
    }

    #[test]
    fn the_help_spells_out_the_forms_with_options_and_words() {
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
            "ui switcher [TEXT] [--scope SCOPE]",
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
    fn the_overview_gives_each_command_its_summary_on_its_own_line() {
        let overview = overview(TextStyle::plain());
        for (name, summary) in [
            (CONFIG, "Read or change global and project settings"),
            (PROJECTS, "Add, remove, order, fetch, refresh"),
            (WORKTREES, "Create, show, update from base, hide, remove"),
            (PANES, "Split, type, paste, press keys, read, wait"),
            (UI, "Views, settings, dialogs, menus, the switcher"),
            (WINDOW, "Window and panel sizes"),
            (DEBUG, "Samples, logs, screenshots, service stand-ins"),
        ] {
            let is_summed_up = overview.lines().any(|line| {
                line.trim_start()
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.trim_start() == summary)
            });
            assert!(is_summed_up, "{name}: {summary}\n{overview}");
        }
    }

    #[test]
    fn the_overview_shows_how_to_hand_an_agent_a_task_and_read_a_pane_as_text() {
        let overview = overview(TextStyle::plain());
        for line in [
            "  multishell worktrees add feat/login --agent claude --prompt \"Add login\"",
            "  multishell panes split --down --agent codex",
            "  multishell panes read PANE_ID --lines 40 --plain",
        ] {
            assert!(overview.lines().any(|it| it == line), "{line}");
        }
        assert!(
            unwrapped(&overview)
                .contains("Output is JSON; panes read and debug log print text with --plain.")
        );
    }

    fn unwrapped(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_commands_help_says_when_the_app_refuses_and_what_it_does_out_of_view() {
        for (topic, fact) in [
            (
                WORKTREES,
                "Refused while an agent in it is working, or while it is detached with \
                 commits no branch holds, unless --force.",
            ),
            (
                WORKTREES,
                "Neither deletes the default branch or the one the project's own checkout \
                 is on.",
            ),
            (
                WORKTREES,
                "the worktree is not selected and its first tab starts out of view, so \
                 several adds can run at once.",
            ),
            (WORKTREES, "into its project's Hidden section or back"),
            (
                COMMAND_STARTED,
                "which marks the pane where that program is an agent nobody has installed \
                 hooks for.",
            ),
            (
                FILES,
                "Refused while the panel is shut or shows Search, Review, a pull request \
                 or a CI page",
            ),
            (
                FILES,
                "and while the main window is closed, covered or minimized, as the panel \
                 reads nothing then.",
            ),
            (
                REVIEW,
                "in the main window, not covered or minimized; its lines are read again",
            ),
            (
                TABS,
                "The tab must be on screen, its main window neither covered nor minimized;",
            ),
            (WINDOW, "Refused while it is minimized or in full screen."),
            (
                WINDOW,
                "`info` says which it is once it lands. Refused while it is minimized.",
            ),
        ] {
            let help = unwrapped(usage_of(topic).unwrap());
            assert!(help.contains(fact), "{topic}: {fact}");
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
                help.form_groups.iter().all(|group| !group.prose.is_empty()),
                "{topic} has a form unexplained"
            );
        }
    }

    #[test]
    fn every_form_continues_under_its_first_argument() {
        for topic in every_topic() {
            let help = CommandHelp::new(usage_of(topic).unwrap());
            for form in help.form_groups.iter().flat_map(|group| &group.forms) {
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
