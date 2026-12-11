//! The answers to the app's agent requests, run off the connection's read
//! loop: the login shell and the agent take as long as they take.

use crate::agent_detection::host_agents;
use crate::auto_rename::{RUN_BOUND, auto_rename};
use crate::login_environment::LoginEnvironment;
use crate::protocol::{ReplyBody, RequestBody, RequestFailure};
use crate::worktree_requests::{Answering, RunningOperations, git};

/// `None` for any other request.
pub(crate) fn answer_later(
    body: &RequestBody,
    operations: &RunningOperations,
) -> Option<Answering> {
    let answering: Answering = match body {
        RequestBody::FindAgents => Box::pin(async {
            Ok(ReplyBody::Agents(host_agents(
                LoginEnvironment::of_this_host().await,
            )))
        }),
        RequestBody::AutoRename { operation, run } => {
            let (operation, run, operations) = (*operation, run.clone(), operations.clone());
            // Registered before the read loop reads on, so a stop right behind it finds it.
            let stopped = operations.start(operation);
            Box::pin(async move {
                let renamed = match git().await {
                    Ok(git) => {
                        let environment = LoginEnvironment::of_this_host().await;
                        auto_rename(&git, &run, environment, RUN_BOUND, stopped)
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
        _ => return None,
    };
    Some(answering)
}
