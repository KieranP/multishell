//! The stand-in every host of one app answers its services from, one that
//! connects later included. See Docs/design/services/debug-stand-in.md.

use std::sync::{Arc, Mutex, PoisonError};

use crate::client::{Client, ClientError};
use crate::services::ServiceStandIn;

/// `None` where `gh` and `circleci` answer. Shared by its clones.
#[derive(Clone, Debug, Default)]
pub struct HostsStandIn(Arc<Mutex<Option<ServiceStandIn>>>);

impl HostsStandIn {
    pub fn is_set(&self) -> bool {
        self.held().is_some()
    }

    /// `connected` is asked for under the lock a host connects under, so each
    /// host is in it or is sent the stand-in as it connects.
    pub fn replace(
        &self,
        stand_in: Option<ServiceStandIn>,
        connected: &dyn Fn() -> Vec<Client>,
    ) -> Vec<impl Future<Output = Result<(), ClientError>> + use<>> {
        let mut held = self.held();
        held.clone_from(&stand_in);
        let clients = connected();
        let sent = clients
            .iter()
            .map(|client| client.stand_in_services(stand_in.clone()));
        sent.collect()
    }

    /// Queues the stand-in for `client`, then `publish`es it, so no request of
    /// another's is ahead of it.
    pub(super) fn send_first(&self, client: &Client, publish: impl FnOnce()) {
        let held = self.held();
        if let Some(stand_in) = &*held {
            drop(client.stand_in_services(Some(stand_in.clone())));
        }
        publish();
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Option<ServiceStandIn>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::connection::start_in_process;
    use crate::daemon::DaemonSetup;
    use crate::services::ServiceReadFailure;

    async fn host() -> Client {
        start_in_process(DaemonSetup::default())
            .await
            .unwrap()
            .client
    }

    /// Asked of a host with no tool, which a stand-in alone has words for.
    async fn is_standing_in(client: &Client) -> bool {
        let page = "https://github.com/octocat/app/pull/7".to_owned();
        let options = client.read_merge_options(PathBuf::from("/"), page, 7);
        match options.await.unwrap() {
            Err(ServiceReadFailure::NotRun) => false,
            Err(ServiceReadFailure::Said(_)) => true,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_host_that_connects_later_stands_in_from_its_first_request_until_cleared() {
        let hosts = HostsStandIn::default();
        let (here, later) = (host().await, host().await);
        let stand_in = ServiceStandIn::parse("{}").unwrap();

        for sent in hosts.replace(Some(stand_in), &|| vec![here.clone()]) {
            sent.await.unwrap();
        }
        let mut first_asked = None;
        hosts.send_first(&later, || first_asked = Some(is_standing_in(&later)));

        assert!(hosts.is_set());
        assert!(is_standing_in(&here).await);
        assert!(first_asked.unwrap().await);

        for sent in hosts.replace(None, &|| vec![here.clone(), later.clone()]) {
            sent.await.unwrap();
        }
        assert!(!hosts.is_set());
        assert!(!is_standing_in(&here).await && !is_standing_in(&later).await);
    }

    #[tokio::test]
    async fn a_host_that_connects_with_none_set_keeps_its_own_tools() {
        let client = host().await;
        let hosts = HostsStandIn::default();

        hosts.send_first(&client, || {});

        assert!(!is_standing_in(&client).await);
    }

    #[tokio::test]
    async fn no_page_is_found_and_both_tools_are_ready_while_it_stands_in() {
        let client = host().await;
        let stand_in = ServiceStandIn::parse("{}").unwrap();
        client.stand_in_services(Some(stand_in)).await.unwrap();

        let page = crate::services::ServiceWebPage::CiJob { id: "j".to_owned() };
        let found = client.find_web_page(PathBuf::from("/"), page).await;
        let tools = client.read_service_tools().await.unwrap();

        assert_eq!(found.unwrap(), Err(ServiceReadFailure::NotRun));
        assert_eq!(tools, crate::service_tools::stood_in_for());
    }
}
