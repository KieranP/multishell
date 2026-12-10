//! Reads the command line and runs its command: a request to the app, a
//! report, the version or help. Silent from a hook, loud from a terminal.

use multishell_daemon::control::{CONTROL_PROTOCOL_VERSION, REPORT_PROTOCOL_VERSION};

use crate::Environment;
use crate::agent_hooks::{
    AGENT_HOOK, CLAUDE_HOOK, INSTALL_AGENT_HOOKS, REMOVE_AGENT_HOOKS, run_agent_hook,
    run_install_agent_hooks, run_remove_agent_hooks,
};
use crate::commands::{not_in_this_build, run_control};
use crate::daemon::{DAEMON, run_daemon};
use crate::json_output::print_json;
use crate::relay::{RELAY, run_relay};
use crate::reports::{
    COMMAND_FINISHED, COMMAND_STARTED, STATE, run_command_finished, run_command_started, run_state,
};
use crate::usage::{
    CommandHelp, HELP_COMMANDS, TextStyle, VERSION_TOPIC, VERSION_WORD, help_on, overview, usage_of,
};
use crate::usage_error::{Failure, Outcome, UsageError};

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
const USAGE_EXIT: i32 = 2;
/// Swift's help on what a pane's shell is given, which lands with `open`.
const ENVIRONMENT_TOPIC: &str = "environment";

pub(crate) fn run(arguments: &[String], environment: &Environment) -> i32 {
    if let Some(command) = arguments.first()
        && asks_for_help(arguments, SUBCOMMAND_WORDS)
    {
        return print_help(Some(command), environment);
    }
    match run_command(arguments, environment) {
        Ok(status) => status,
        Err(Failure::Usage(error)) => print_usage_error(&error, arguments, environment),
        Err(Failure::Said(message)) => {
            print_error(&message);
            1
        }
    }
}

fn run_command(arguments: &[String], environment: &Environment) -> Outcome {
    if let Some(outcome) = run_control(arguments, environment) {
        return outcome;
    }
    let Some((command, rest)) = arguments.split_first() else {
        let style = TextStyle::writing_to(libc::STDERR_FILENO, environment);
        eprint!("{}", overview(style));
        return Ok(USAGE_EXIT);
    };
    match command.as_str() {
        STATE => run_state(rest, environment),
        COMMAND_STARTED => run_command_started(rest, environment),
        COMMAND_FINISHED => run_command_finished(rest, environment),
        RELAY => run_relay(rest, environment),
        AGENT_HOOK | CLAUDE_HOOK => run_agent_hook(rest, environment),
        INSTALL_AGENT_HOOKS => run_install_agent_hooks(rest, environment),
        REMOVE_AGENT_HOOKS => run_remove_agent_hooks(rest, environment),
        DAEMON => run_daemon(rest),
        VERSION_TOPIC | VERSION_WORD => print_version(rest),
        help if HELP_COMMANDS.contains(&help) => {
            Ok(print_help(rest.first().map(String::as_str), environment))
        }
        unknown => Err(UsageError::without_topic(format!("unknown command {unknown}")).into()),
    }
}

/// Later in the line a help flag may be an option's value, so only a line
/// that fails to parse is taken as asking for help.
fn print_usage_error(error: &UsageError, arguments: &[String], environment: &Environment) -> i32 {
    if let Some(command) = arguments.first()
        && asks_for_help(arguments, usize::MAX)
    {
        return print_help(Some(command), environment);
    }
    let Some((topic, text)) = error
        .topic
        .and_then(|topic| Some((topic, usage_of(topic)?)))
    else {
        print_error(&format!(
            "{}\n\nRun `multishell help` for the commands.",
            error.message
        ));
        return USAGE_EXIT;
    };
    let style = TextStyle::writing_to(libc::STDERR_FILENO, environment);
    let mut synopsis = vec![style.bold("Usage")];
    synopsis.extend(CommandHelp::new(text).synopsis());
    print_error(&format!(
        "{}\n\n{}\n\nRun `multishell help {topic}` for the details.",
        error.message,
        synopsis.join("\n")
    ));
    USAGE_EXIT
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
fn print_help(topic: Option<&str>, environment: &Environment) -> i32 {
    if topic == Some(ENVIRONMENT_TOPIC) {
        return print_usage_error(&not_in_this_build("help environment"), &[], environment);
    }
    let style = TextStyle::writing_to(libc::STDOUT_FILENO, environment);
    let Some(text) = help_on(topic, style) else {
        print_error(&format!(
            "no command {}; `multishell help` lists them",
            topic.unwrap_or_default()
        ));
        return USAGE_EXIT;
    };
    print!("{text}");
    0
}

fn print_version(arguments: &[String]) -> Outcome {
    if !arguments.is_empty() {
        return Err(UsageError::new("--version takes no arguments", VERSION_WORD).into());
    }
    print_json(&serde_json::json!({
        "controlProtocolVersion": CONTROL_PROTOCOL_VERSION,
        "protocolVersion": REPORT_PROTOCOL_VERSION,
    }))?;
    Ok(0)
}

fn print_error(message: &str) {
    eprintln!("multishell: {message}");
}
