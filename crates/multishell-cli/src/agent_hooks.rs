//! The agents' hooks as the helper runs them: `agent-hook` reporting what a
//! payload stands for, and the commands writing the hooks into an agent's file.

use std::io::{self, Read};

use multishell_daemon::agent_hooks::{
    self, AgentHookIntegration, HookContext, RETIRED_SUBCOMMAND, SUBCOMMAND, helper_reference,
};
use serde_json::json;

use crate::Environment;
use crate::command_options::CommandOptions;
use crate::json_output::print_json;
use crate::outcome::{Failure, Outcome, UsageError};
use crate::reports::{calling_pane, reporting_pid, send_report, worktree_path};
use crate::standard_output::print_text;

pub(crate) const AGENT_HOOK: &str = SUBCOMMAND;
/// What the first builds' Claude hooks ran: it names no agent, so it reports nothing.
pub(crate) const CLAUDE_HOOK: &str = RETIRED_SUBCOMMAND;
pub(crate) const INSTALL_AGENT_HOOKS: &str = "install-agent-hooks";
pub(crate) const REMOVE_AGENT_HOOKS: &str = "remove-agent-hooks";

/// Nothing this prints or returns may disturb the agent: exit 0, no
/// stdout, and an event that stands for nothing costs one silent process.
pub(crate) fn run_agent_hook(arguments: &[String], environment: &Environment) -> Outcome {
    let mut payload = Vec::new();
    let _unread = io::stdin().read_to_end(&mut payload);
    report_agent_hook(arguments, &payload, environment);
    Ok(())
}

fn report_agent_hook(arguments: &[String], payload: &[u8], environment: &Environment) {
    let Some(integration) = value_of("--agent", arguments).and_then(agent_hooks::integration)
    else {
        return;
    };
    let Some(payload) = integration.payload(payload, value_of("--event", arguments)) else {
        return;
    };
    if !integration.asks_for(&payload) {
        return;
    }
    let pid = reporting_pid(environment);
    let find_background_shells = |marker: &str| agent_hooks::background_shells(pid, marker);
    let context = HookContext {
        session: calling_pane(environment),
        working_directory: worktree_path(environment),
        pid: Some(pid),
        environment: environment.clone(),
        find_background_shells: Some(&find_background_shells),
    };
    if let Some(report) = integration.report(&payload, &context) {
        let _unreported = send_report(&report, environment);
    }
}

/// Read by hand, as a hook must never fail: every line written names its
/// agent, and a line naming none reports nothing.
fn value_of<'a>(option: &str, arguments: &'a [String]) -> Option<&'a str> {
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        if argument == option {
            return rest.next().map(String::as_str);
        }
        let joined = argument
            .strip_prefix(option)
            .and_then(|rest| rest.strip_prefix('='));
        if joined.is_some() {
            return joined;
        }
    }
    None
}

pub(crate) fn run_install_agent_hooks(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["agent"], &["print"])?;
    let integration = required_integration(&options)?;
    let helper = required_helper_reference(environment)?;
    if options.has("print") {
        // Raw, not wrapped in JSON, so it redirects into the agent's own file.
        return print_text(&integration.snippet(&helper));
    }
    let file = integration.file(environment);
    integration
        .install(&file, &helper)
        .map_err(|error| Failure::Said(error.to_string()))?;
    print_json(&json!({"agent": integration.id, "file": file.display().to_string()}))
}

pub(crate) fn run_remove_agent_hooks(arguments: &[String], environment: &Environment) -> Outcome {
    let options = CommandOptions::parse(arguments, &["agent"], &[])?;
    let integration = required_integration(&options)?;
    let file = integration.file(environment);
    integration
        .remove(&file)
        .map_err(|error| Failure::Said(error.to_string()))?;
    print_json(&json!({"agent": integration.id, "file": file.display().to_string()}))
}

/// A person typed this line, so a missing agent is refused, not guessed.
fn required_integration(
    options: &CommandOptions,
) -> Result<&'static AgentHookIntegration, UsageError> {
    let id = options
        .get("agent")
        .ok_or_else(|| UsageError::new("--agent is required"))?;
    agent_hooks::integration(id).ok_or_else(|| {
        let known: Vec<&str> = agent_hooks::integrations().map(|it| it.id).collect();
        UsageError::new(format!(
            "no hooks for {id}; known agents: {}",
            known.join(", ")
        ))
    })
}

fn required_helper_reference(environment: &Environment) -> Result<String, Failure> {
    helper_reference(environment)
        .ok_or_else(|| Failure::Said("no home folder to find the helper's link in".to_owned()))
}
