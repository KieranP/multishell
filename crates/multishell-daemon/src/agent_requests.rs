//! The answers to the app's agent requests, run off the connection's read
//! loop: the login shell and the agent take as long as they take.

use crate::agent_detection::host_agents;
use crate::agent_hooks::{
    AgentHookChange, AgentHookFile, AgentHookRefusal, change_hooks, helper_reference, hook_files,
};
use crate::auto_rename::{RUN_BOUND, auto_rename};
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody, RequestFailure};
use crate::tool_requests::looked_up;
use crate::worktree_requests::{Answering, RunningOperations, git};

/// `None` for any other request.
pub(crate) fn answer_later(
    body: &RequestBody,
    operations: &RunningOperations,
) -> Option<Answering> {
    let answering: Answering = match body {
        RequestBody::FindAgents => Box::pin(async {
            let login = LoginEnvironment::of_this_host().await;
            looked_up(move || ReplyBody::Agents(host_agents(&login))).await
        }),
        RequestBody::AutoRename { operation, run } => {
            let (operation, run, operations) = (*operation, run.clone(), operations.clone());
            // Registered before the read loop reads on, so a stop right behind it finds it.
            let stopped = operations.start(operation);
            Box::pin(async move {
                let renamed = match git().await {
                    Ok(git) => {
                        let environment = LoginEnvironment::of_this_host().await;
                        auto_rename(&git, &run, &environment, RUN_BOUND, stopped)
                            .await
                            .map(ReplyBody::Renamed)
                            .ok_or(RequestFailure::Stopped)
                    }
                    Err(failure) => Err(failure),
                };
                operations.finish(operation);
                renamed
            })
        }
        RequestBody::ReadAgentHooks => Box::pin(agent_hooks_after(None)),
        RequestBody::ChangeAgentHooks { agent, change } => {
            Box::pin(agent_hooks_after(Some((agent.clone(), *change))))
        }
        _ => return None,
    };
    Some(answering)
}

/// Every agent's file once `change` is made, in the login shell's
/// environment, where the agents look for their files.
async fn agent_hooks_after(
    change: Option<(String, AgentHookChange)>,
) -> Result<ReplyBody, RequestFailure> {
    let variables = LoginEnvironment::of_this_host().await.variables.clone();
    let reading = tokio::task::spawn_blocking(move || -> Result<Vec<AgentHookFile>, _> {
        let helper = helper_reference(&variables).ok_or(AgentHookRefusal::NoHelperLink)?;
        if let Some((agent, change)) = change {
            change_hooks(&agent, change, &variables, &helper)?;
        }
        Ok(hook_files(&variables, &helper))
    });
    match reading.await {
        Ok(read) => read
            .map(ReplyBody::AgentHooks)
            .map_err(RequestFailure::AgentHooks),
        // Only a runtime shutting down cancels a blocking task; nothing here panics.
        Err(_) => Err(RequestFailure::ShuttingDown),
    }
}
