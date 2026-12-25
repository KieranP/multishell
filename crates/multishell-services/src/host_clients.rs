//! The checkouts of every machine the app is connected to, asked of its daemon.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use multishell_core::model::project::HostName;
use multishell_daemon::{Client, RepositoryQuestion};
use multishell_git::ChangesPastHead;

use super::checkouts::{Answering, Checkouts, RepositoryAnswer};

/// By host, `None` for this machine.
#[derive(Clone, Default)]
pub(super) struct HostClients(Arc<Mutex<HashMap<Option<HostName>, Client>>>);

impl HostClients {
    /// In place of the host's last, which has ended.
    pub(super) fn connected(&self, host: Option<HostName>, client: Client) {
        let mut connected = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        connected.retain(|_, client| !client.is_closed());
        connected.insert(host, client);
    }

    /// `None` while it is away.
    fn client(&self, host: Option<&str>) -> Option<Client> {
        let connected = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let client = connected.get(&host.map(str::to_owned))?;
        (!client.is_closed()).then(|| client.clone())
    }
}

impl Checkouts for HostClients {
    fn is_away(&self, host: Option<&str>) -> bool {
        self.client(host).is_none()
    }

    fn repository(
        &self,
        host: Option<&str>,
        question: RepositoryQuestion,
    ) -> Answering<RepositoryAnswer> {
        let client = self.client(host);
        Box::pin(async move {
            let Some(client) = client else {
                return RepositoryAnswer::NoAnswer;
            };
            match client.read_repository(question).await {
                Ok(Some(facts)) => RepositoryAnswer::Facts(facts),
                Ok(None) => RepositoryAnswer::FolderMissing,
                Err(_) => RepositoryAnswer::NoAnswer,
            }
        })
    }

    fn has_changes_past_head(
        &self,
        host: Option<&str>,
        project: PathBuf,
        asked: ChangesPastHead,
    ) -> Answering<Option<bool>> {
        let client = self.client(host);
        Box::pin(async move {
            let asking = client?.has_changes_past_head(project, asked);
            asking.await.ok().flatten()
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use multishell_daemon::WantsGitHub;
    use multishell_daemon::test_support::LinkedDaemon;
    use multishell_git::test_repository::repository;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);
    const HOST: &str = "build-box";

    struct Connected {
        clients: HostClients,
        daemon: LinkedDaemon,
    }

    impl Connected {
        async fn to_a_host() -> Connected {
            let clients = HostClients::default();
            let daemon = LinkedDaemon::connect().await;
            clients.connected(Some(HOST.to_owned()), daemon.client.clone());
            Connected { clients, daemon }
        }

        async fn drop_link(&self) {
            let dropped = tokio::time::timeout(PATIENCE, self.daemon.cut_link());
            dropped.await.expect("the client never heard of it");
        }

        fn asked_of(&self, folder: PathBuf) -> Answering<RepositoryAnswer> {
            let question = RepositoryQuestion {
                folder,
                worktrees: Vec::new(),
                github: WantsGitHub::No,
            };
            self.clients.repository(Some(HOST), question)
        }
    }

    #[tokio::test]
    async fn a_host_is_away_until_it_connects_and_again_once_its_connection_drops() {
        let connected = Connected::to_a_host().await;
        let is_away = |host| connected.clients.is_away(host);
        let while_connected = [Some(HOST), Some("another"), None].map(is_away);
        connected.drop_link().await;

        assert_eq!(while_connected, [false, true, true]);
        assert!(is_away(Some(HOST)));
    }

    #[tokio::test]
    async fn a_host_that_drops_gives_no_answer_where_one_with_no_such_folder_says_so() {
        let (_scratch, top) = repository();
        let connected = Connected::to_a_host().await;
        let there = connected.asked_of(top.clone()).await;
        let gone = connected.asked_of(top.join("gone")).await;

        let asked_as_it_drops = connected.asked_of(top.clone());
        connected.drop_link().await;

        assert!(matches!(there, RepositoryAnswer::Facts(_)));
        assert!(matches!(gone, RepositoryAnswer::FolderMissing));
        for asking in [asked_as_it_drops, connected.asked_of(top)] {
            assert!(matches!(asking.await, RepositoryAnswer::NoAnswer));
        }
    }
}
