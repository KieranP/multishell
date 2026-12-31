//! Letting go of a host no project names, once its work ends and its panes have closed. See
//! docs/design/remote-hosts.md.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{App, Task};
use multishell_core::model::project::HostName;

use super::closed_panes::hosts_owed_closes;
use super::{HostState, Hosts, named_hosts};

/// A host no project names is let go of after this, time enough for a helper on
/// it to hear that its project was removed.
pub(crate) const LET_GO_AFTER: Duration = Duration::from_secs(2);

impl Hosts {
    /// Connects `host`, at once where it waits to try again, and keeps it: while a project is
    /// added, before any names it, or a worktree removed, whose project may go meanwhile.
    pub(crate) fn begin_work_on(host: &str, cx: &mut App) {
        if let Some(hosts) = cx.try_global::<Hosts>() {
            if let Some(link) = hosts.remotes.get(host) {
                link.try_now();
            }
            let count = hosts.work_under_way.get(host).copied().unwrap_or(0) + 1;
            let hosts = cx.global_mut::<Hosts>();
            hosts.work_under_way.insert(host.to_owned(), count);
            hosts.letting_go.remove(host);
            Hosts::connect(host, cx);
        }
    }

    /// A host no project names is let go of once the last of its work ends.
    pub(crate) fn end_work_on(host: &str, cx: &mut App) {
        if !cx.has_global::<Hosts>() {
            return;
        }
        let under_way = &mut cx.global_mut::<Hosts>().work_under_way;
        match under_way.get(host).copied() {
            Some(count) if count > 1 => {
                under_way.insert(host.to_owned(), count - 1);
            }
            _ => {
                under_way.remove(host);
            }
        }
        let_go_of_unnamed_hosts_soon(cx);
    }
}

/// Hosts no project names and nothing else keeps.
fn unnamed_hosts(
    connected: impl IntoIterator<Item = HostName>,
    named: &BTreeSet<HostName>,
    kept: &BTreeSet<HostName>,
) -> Vec<HostName> {
    connected
        .into_iter()
        .filter(|host| !named.contains(host) && !kept.contains(host))
        .collect()
}

fn hosts_to_let_go_of(cx: &App) -> Vec<HostName> {
    let Some(hosts) = cx.try_global::<Hosts>() else {
        return Vec::new();
    };
    let named = named_hosts(cx);
    // One that cannot be reached is not tried for ever for its closes: they wait in the state file.
    let is_out_of_reach =
        |host: &HostName| matches!(Hosts::state_of(host, cx), Some(HostState::Unreachable(_)));
    let mut kept = hosts_owed_closes(cx);
    kept.retain(|host| !is_out_of_reach(host));
    kept.extend(hosts.work_under_way.keys().cloned());
    unnamed_hosts(hosts.remotes.keys().cloned(), &named, &kept)
}

/// Dropping a host's link hangs up its ssh, so its daemon can reach its idle exit. It waits
/// for an answer still on its way to a helper there, and for a project that names the host.
pub(super) fn let_go_of_unnamed_hosts_soon(cx: &mut App) {
    let unnamed = hosts_to_let_go_of(cx);
    let Some(hosts) = cx.try_global::<Hosts>() else {
        return;
    };
    let is_being_let_go = |host: &HostName| hosts.letting_go.contains_key(host);
    if unnamed.len() == hosts.letting_go.len() && unnamed.iter().all(is_being_let_go) {
        return;
    }
    let mut letting_go = std::mem::take(&mut cx.global_mut::<Hosts>().letting_go);
    letting_go.retain(|host, _| unnamed.contains(host));
    for host in unnamed {
        letting_go
            .entry(host.clone())
            .or_insert_with(|| let_go_after_a_wait(host, cx));
    }
    cx.global_mut::<Hosts>().letting_go = letting_go;
}

fn let_go_after_a_wait(host: HostName, cx: &App) -> Task<()> {
    let waiting = cx.background_executor().timer(LET_GO_AFTER);
    cx.spawn(async move |cx| {
        waiting.await;
        cx.update(|cx| {
            let is_unnamed = hosts_to_let_go_of(cx).contains(&host);
            let hosts = cx.global_mut::<Hosts>();
            hosts.letting_go.remove(&host);
            if is_unnamed {
                hosts.remotes.remove(&host);
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use multishell_daemon::HostStatus;
    use tokio::sync::watch;

    use super::*;

    #[gpui::test]
    fn a_host_whose_work_ended_or_beside_one_out_of_reach_is_kept_long_enough_to_answer(
        cx: &mut TestAppContext,
    ) {
        let (_working, working) = watch::channel(HostStatus::Connecting);
        let (other, other_status) = watch::channel(HostStatus::Connecting);
        cx.update(|cx| {
            Hosts::start_for_test(cx);
            Hosts::follow_for_test("working", working, cx);
            Hosts::follow_for_test("other", other_status, cx);
            Hosts::begin_work_on("working", cx);
            Hosts::begin_work_on("other", cx);
            Hosts::end_work_on("working", cx);
        });
        other.send_replace(HostStatus::Unreachable("refused".to_owned()));
        cx.run_until_parked();
        let is_kept = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.read(|cx| Hosts::state_of("working", cx).is_some())
        };

        assert!(is_kept(cx));
        cx.executor().advance_clock(LET_GO_AFTER / 2);
        assert!(is_kept(cx));
        cx.update(|cx| {
            Hosts::begin_work_on("working", cx);
            Hosts::end_work_on("working", cx);
        });
        let past_the_first_wait = LET_GO_AFTER / 2 + Duration::from_millis(1);
        cx.executor().advance_clock(past_the_first_wait);
        assert!(is_kept(cx));
        cx.executor().advance_clock(LET_GO_AFTER);
        assert!(!is_kept(cx));
    }

    #[test]
    fn a_host_is_let_go_of_only_once_nothing_names_or_keeps_it() {
        let hosts = || ["named", "kept", "stray"].map(str::to_owned);
        let named = BTreeSet::from(["named".to_owned()]);
        let kept = BTreeSet::from(["kept".to_owned()]);

        assert_eq!(unnamed_hosts(hosts(), &named, &kept), ["stray"]);
    }
}
