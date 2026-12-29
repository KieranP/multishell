//! Reads the command line and runs its command: a request to the app, a
//! report, the version or help. Silent from a hook, loud from a terminal.

use std::process::ExitCode;

use multishell_daemon::SERVE_COMMAND;
use multishell_daemon::agent_hooks::{AGENT_HOOK, CLAUDE_HOOK};
use multishell_daemon::control::{CONTROL_PROTOCOL_VERSION, REPORT_PROTOCOL_VERSION};

use crate::Environment;
use crate::agent_hooks::{
    INSTALL_AGENT_HOOKS, REMOVE_AGENT_HOOKS, run_agent_hook, run_install_agent_hooks,
    run_remove_agent_hooks,
};
use crate::arguments::no_arguments;
use crate::commands::run_control;
use crate::daemon::run_daemon;
use crate::json_output::print_json;
use crate::outcome::{Failure, FormsShown, Outcome, UsageError};
use crate::relay::{RELAY, run_relay};
use crate::reports::{
    COMMAND_FINISHED, COMMAND_STARTED, STATE, run_command_finished, run_command_started, run_state,
};
use crate::standard_output::{print_text, print_to_standard_error};
use crate::usage::{
    CommandHelp, HELP_COMMANDS, TextStyle, VERSION_TOPIC, VERSION_WORD, help_on, overview, usage_of,
};

const HELP_FLAGS: [&str; 2] = ["--help", "-h"];
/// Where a help flag is a subcommand's and never an option's value: `tabs -h`, `tabs open -h`.
const SUBCOMMAND_WORDS: usize = 2;
/// What hooks run, whose words are data: `--command -h` names a command.
const REPORT_COMMANDS: [&str; 6] = [
    STATE,
    COMMAND_STARTED,
    COMMAND_FINISHED,
    RELAY,
    AGENT_HOOK,
    CLAUDE_HOOK,
];
const USAGE_EXIT: u8 = 2;

pub(crate) fn run(arguments: &[String], environment: &Environment) -> ExitCode {
    let Some((command, rest)) = arguments.split_first() else {
        let style = TextStyle::writing_to(std::io::stderr(), environment);
        print_to_standard_error(&overview(style));
        return ExitCode::from(USAGE_EXIT);
    };
    let outcome = if asks_for_help(arguments, SUBCOMMAND_WORDS) {
        print_help(Some(command), environment)
    } else {
        run_command(command, rest, environment)
    };
    let outcome = match outcome {
        // Later in the line a help flag may be an option's value, so only a line
        // that fails to parse is taken as asking for help.
        Err(Failure::Usage(_)) if asks_for_help(arguments, usize::MAX) => {
            print_help(Some(command), environment)
        }
        outcome => outcome,
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(error)) => {
            print_error(&with_forms(&error, command, rest, environment));
            ExitCode::from(USAGE_EXIT)
        }
        Err(Failure::Said(message)) => {
            print_error(&message);
            ExitCode::FAILURE
        }
    }
}

fn run_command(command: &str, rest: &[String], environment: &Environment) -> Outcome {
    if let Some(outcome) = run_control(command, rest, environment) {
        return outcome;
    }
    match command {
        STATE => run_state(rest, environment),
        COMMAND_STARTED => run_command_started(rest, environment),
        COMMAND_FINISHED => run_command_finished(rest, environment),
        RELAY => run_relay(rest, environment),
        AGENT_HOOK | CLAUDE_HOOK => run_agent_hook(rest, environment),
        INSTALL_AGENT_HOOKS => run_install_agent_hooks(rest, environment),
        REMOVE_AGENT_HOOKS => run_remove_agent_hooks(rest, environment),
        SERVE_COMMAND => run_daemon(rest),
        VERSION_TOPIC | VERSION_WORD => print_version(rest),
        help if HELP_COMMANDS.contains(&help) => {
            print_help(rest.first().map(String::as_str), environment)
        }
        unknown => Err(UsageError::new(format!("unknown command {unknown}")).into()),
    }
}

fn with_forms(
    error: &UsageError,
    command: &str,
    rest: &[String],
    environment: &Environment,
) -> String {
    let message = &error.message;
    if error.forms_shown == FormsShown::None {
        return message.clone();
    }
    let Some(text) = usage_of(command) else {
        return format!("{message}\n\nRun `multishell help` for the commands.");
    };
    let help = CommandHelp::new(text);
    let forms = match rest.first() {
        Some(subcommand) if error.forms_shown == FormsShown::Subcommand => {
            help.synopsis_of(command, subcommand)
        }
        _ => help.synopsis(),
    };
    let topic = if command == VERSION_TOPIC {
        VERSION_WORD
    } else {
        command
    };
    let style = TextStyle::writing_to(std::io::stderr(), environment);
    format!(
        "{message}\n\n{}\n{}\n\nRun `multishell help {topic}` for the details.",
        style.bold("Usage"),
        forms.join("\n")
    )
}

/// A help flag in the first `words` after the command, or anywhere before
/// `--`, after which the words are text.
fn asks_for_help(arguments: &[String], words: usize) -> bool {
    let Some((command, rest)) = arguments.split_first() else {
        return false;
    };
    if HELP_COMMANDS.contains(&command.as_str()) || REPORT_COMMANDS.contains(&command.as_str()) {
        return false;
    }
    rest.iter()
        .take(words)
        .take_while(|word| *word != "--")
        .any(|word| HELP_FLAGS.contains(&word.as_str()))
}

/// Asked for, so to standard output: it pipes into a pager.
fn print_help(topic: Option<&str>, environment: &Environment) -> Outcome {
    let style = TextStyle::writing_to(std::io::stdout(), environment);
    let Some(text) = help_on(topic, style) else {
        let unknown = format!(
            "no command {}; `multishell help` lists them",
            topic.unwrap_or_default()
        );
        return Err(UsageError::new(unknown).showing(FormsShown::None).into());
    };
    print_text(&text)
}

fn print_version(arguments: &[String]) -> Outcome {
    no_arguments(VERSION_TOPIC, arguments)?;
    print_json(&serde_json::json!({
        "controlProtocolVersion": CONTROL_PROTOCOL_VERSION,
        "protocolVersion": REPORT_PROTOCOL_VERSION,
    }))
}

fn print_error(message: &str) {
    print_to_standard_error(&format!("multishell: {message}\n"));
}
