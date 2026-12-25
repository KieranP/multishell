use std::net::{IpAddr, ToSocketAddrs};
use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

/// A stalled lookup holds one of the blocking threads that file reads share.
const LOOKUPS_AT_ONCE: usize = 4;

type LookUp = dyn Fn(&str) -> Vec<IpAddr> + Send + Sync;

pub(super) struct HostResolver {
    look_up: Arc<LookUp>,
    lookup_slots: Arc<Semaphore>,
}

impl Default for HostResolver {
    fn default() -> Self {
        Self::new(system_addresses)
    }
}

impl HostResolver {
    /// `look_up` may block; tests stand in for the system's resolver with it.
    pub(super) fn new(look_up: impl Fn(&str) -> Vec<IpAddr> + Send + Sync + 'static) -> Self {
        Self {
            look_up: Arc::new(look_up),
            lookup_slots: Arc::new(Semaphore::new(LOOKUPS_AT_ONCE)),
        }
    }

    /// In the resolver's own order, none where the host is unknown.
    pub(super) async fn addresses(&self, host: String) -> Vec<IpAddr> {
        let Ok(slot) = Arc::clone(&self.lookup_slots).acquire_owned().await else {
            return Vec::new();
        };
        let look_up = Arc::clone(&self.look_up);
        // Held by the thread and not the fetch: a fetch given up does not end its lookup.
        spawn_blocking(move || {
            let _slot = slot;
            look_up(&host)
        })
        .await
        .unwrap_or_default()
    }
}

fn system_addresses(host: &str) -> Vec<IpAddr> {
    (host, 0)
        .to_socket_addrs()
        .map(|addresses| addresses.map(|address| address.ip()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::mpsc::channel;
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;

    use multishell_test_support::wait::poll_until_async;

    use super::*;

    const ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34));

    #[tokio::test]
    async fn a_page_of_images_looks_up_at_most_four_hosts_at_a_time() {
        let counts = Arc::new(Mutex::new((0, 0)));
        let counted = Arc::clone(&counts);
        let resolver = Arc::new(HostResolver::new(move |_| {
            {
                let (now, most) = &mut *counted.lock().unwrap();
                *now += 1;
                *most = (*most).max(*now);
            }
            std::thread::sleep(Duration::from_millis(20));
            counted.lock().unwrap().0 -= 1;
            vec![ADDRESS]
        }));

        let lookups: Vec<_> = (0..20)
            .map(|index| {
                let resolver = Arc::clone(&resolver);
                tokio::spawn(async move { resolver.addresses(format!("host{index}")).await })
            })
            .collect();
        for lookup in lookups {
            assert_eq!(lookup.await.unwrap(), [ADDRESS]);
        }

        assert_eq!(counts.lock().unwrap().1, LOOKUPS_AT_ONCE);
    }

    #[tokio::test]
    async fn a_page_left_behind_keeps_only_its_lookups_under_way_and_the_next_waits_for_those() {
        let looked_up = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&looked_up);
        let (gate, held) = channel::<()>();
        let held = Mutex::new(held);
        let resolver = Arc::new(HostResolver::new(move |host| {
            log.lock().unwrap().push(host.to_owned());
            if host.starts_with("old") {
                let _ = held.lock().unwrap_or_else(PoisonError::into_inner).recv();
            }
            vec![ADDRESS]
        }));
        let start = |host: String| {
            let resolver = Arc::clone(&resolver);
            tokio::spawn(async move { resolver.addresses(host).await })
        };

        let left_behind: Vec<_> = (0..12).map(|index| start(format!("old{index}"))).collect();
        let is_full = || looked_up.lock().unwrap().len() >= LOOKUPS_AT_ONCE;
        assert!(poll_until_async(Duration::from_secs(20), is_full).await);
        for lookup in left_behind {
            lookup.abort();
        }
        let next = start("new".to_owned());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(looked_up.lock().unwrap().len(), LOOKUPS_AT_ONCE);
        drop(gate);

        assert_eq!(next.await.unwrap(), [ADDRESS]);
        assert_eq!(looked_up.lock().unwrap().len(), LOOKUPS_AT_ONCE + 1);
    }
}
