use super::*;

const SHELL: i32 = 777;

fn shell_gone(pid: i32) -> bool {
    pid == SHELL
}

fn own_pid() -> Option<i32> {
    i32::try_from(std::process::id()).ok()
}

fn stop_resuming(shells: Option<Vec<i32>>) -> SessionStateReport {
    SessionStateReport {
        background_shells: shells,
        resumes_after_workers: Some(true),
        ..from_claude(Done)
    }
}

fn stop_listing(out: &[&str]) -> SessionStateReport {
    SessionStateReport {
        workers_out: Some(out.iter().map(|id| working(id)).collect()),
        ..stop_resuming(None)
    }
}

#[test]
fn a_stop_held_for_a_background_shell_is_paid_and_announced_when_the_shell_exits() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(SessionStateReport {
        pid: own_pid(),
        ..from_claude(Running)
    });
    news.extend(keeper.take(SessionStateReport {
        pid: own_pid(),
        background_shells: Some(vec![SHELL]),
        ..from_claude(Done)
    }));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert_eq!(keeper.worker_ids().len(), 1);
    assert!(banners(&news).is_empty(), "{news:?}");

    news.extend(keeper.sweep_gone_pids(at(2.0), shell_gone));

    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert!(keeper.worker_ids().is_empty());
    assert_eq!(banners(&news), [SessionState::Done]);
}

#[test]
fn a_shell_exiting_before_the_woken_turn_announces_only_that_turns_stop() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(SessionStateReport {
        pid: own_pid(),
        ..stop_resuming(Some(vec![SHELL]))
    });
    news.extend(keeper.sweep_gone_pids(at(2.0), shell_gone));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert!(banners(&news).is_empty(), "{news:?}");

    news.extend(keeper.take(from_claude(Running)));
    news.extend(keeper.take(stop_resuming(None)));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert_eq!(banners(&news), [SessionState::Done]);
}

#[test]
fn a_woken_turn_stopping_before_the_poll_sees_its_shell_go_is_still_done() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take_report(
        &SessionStateReport {
            pid: own_pid(),
            ..stop_resuming(Some(vec![SHELL]))
        },
        at(0.0),
        shell_gone,
    );
    news.extend(keeper.take_report(
        &SessionStateReport {
            pid: own_pid(),
            ..stop_resuming(Some(Vec::new()))
        },
        at(1.0),
        shell_gone,
    ));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert!(keeper.worker_ids().is_empty());
    assert_eq!(banners(&news), [SessionState::Done]);
}

#[test]
fn a_subagent_start_landing_after_the_stop_takes_back_that_done_and_leaves_one_standing() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(stop_resuming(None));
    news.extend(keeper.take(with_worker(Running, started("w1"))));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    news.extend(keeper.take(with_worker(Running, ended("w1"))));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert_eq!(banners(&news), [SessionState::Done]);

    news.extend(keeper.take(stop_resuming(None)));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert_eq!(banners(&news), [SessionState::Done, SessionState::Done]);
}

#[test]
fn a_stop_listing_a_background_subagent_announces_nothing_until_the_stop_listing_none() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(stop_listing(&["w1"]));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert_eq!(keeper.worker_ids(), ["w1"]);
    news.extend(keeper.take(with_worker(Running, ended("w1"))));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert!(banners(&news).is_empty(), "{news:?}");

    news.extend(keeper.take(stop_listing(&[])));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert_eq!(banners(&news), [SessionState::Done]);
}

#[test]
fn a_subagent_ending_before_the_woken_turn_announces_only_that_turns_stop() {
    let mut keeper = StateKeeper::new(None);
    let mut news = keeper.take(with_worker(Running, started("w1")));
    news.extend(keeper.take(stop_resuming(None)));
    news.extend(keeper.take(with_worker(Running, ended("w1"))));
    assert_eq!(keeper.state(), Some(SessionState::Running));
    assert!(banners(&news).is_empty(), "{news:?}");

    news.extend(keeper.take(stop_resuming(None)));
    assert_eq!(keeper.state(), Some(SessionState::Done));
    assert_eq!(banners(&news), [SessionState::Done]);
}
