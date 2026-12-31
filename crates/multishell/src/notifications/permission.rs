//! Whether the desktop lets the app post banners: asked as a state's toggle
//! turns on, read again as the Notifications page opens or comes forward.

use std::rc::Rc;

use gpui::{App, Global, Task};
use multishell_core::model::settings::{NotifiableState, NotificationPreference};
use multishell_platform::{NotificationPermission, PermissionDesk};

use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

struct PermissionState {
    /// `None` until this run has heard an answer.
    known: Option<NotificationPermission>,
    desk: Rc<dyn PermissionDesk>,
    /// The last read; dropping it drops the answer.
    reading: Option<Task<()>>,
}

impl Global for PermissionState {}

/// Set once at launch. With none, nothing is ever asked.
pub(super) fn install_permission_desk(desk: Rc<dyn PermissionDesk>, cx: &mut App) {
    cx.set_global(PermissionState {
        known: None,
        desk,
        reading: None,
    });
}

pub(crate) fn known_permission(cx: &App) -> Option<NotificationPermission> {
    cx.try_global::<PermissionState>()?.known
}

/// Picks up a refusal or a grant made in the system's settings since.
pub(crate) fn read_permission_again(cx: &mut App) {
    let Some(state) = cx.try_global::<PermissionState>() else {
        return;
    };
    let answer = state.desk.read();
    let reading = cx.spawn(async move |cx| {
        let permission = answer.await;
        cx.update(|cx| record(permission, cx));
    });
    cx.global_mut::<PermissionState>().reading = Some(reading);
}

pub(crate) fn set_state_notifies(state: NotifiableState, is_on: bool, cx: &mut App) {
    let Some(before) = saved_workspace(cx).map(|it| it.notification_preference) else {
        return;
    };
    let mut changed = before;
    changed.set(state, is_on);
    change(cx, |store| store.set_notification_preference(changed));
    ask_permission_if_turned_on(before, changed, cx);
}

/// Asks there and then when the change turns a state on, so the dialog
/// arrives while the user looks at what it is about.
fn ask_permission_if_turned_on(
    before: NotificationPreference,
    after: NotificationPreference,
    cx: &mut App,
) {
    let Some(state) = cx.try_global::<PermissionState>() else {
        return;
    };
    if asks_on_change(before, after, state.known) {
        let answer = state.desk.request();
        cx.spawn(async move |cx| {
            let permission = answer.await;
            cx.update(|cx| {
                // Begun before the user answered, so it may say they have not.
                cx.global_mut::<PermissionState>().reading = None;
                record(permission, cx);
            });
        })
        .detach();
    }
}

fn record(permission: NotificationPermission, cx: &mut App) {
    cx.global_mut::<PermissionState>().known = Some(permission);
    cx.refresh_windows();
}

fn asks_on_change(
    before: NotificationPreference,
    after: NotificationPreference,
    known: Option<NotificationPermission>,
) -> bool {
    let turns_one_on = NotifiableState::ALL
        .iter()
        .copied()
        .any(|state| after.notifies(state) && !before.notifies(state));
    turns_one_on && known != Some(NotificationPermission::Allowed)
}

/// Where the system keeps the permission, as its own settings spell the path.
pub(crate) fn notification_settings_location() -> Option<String> {
    cfg!(target_os = "macos").then(|| t!("platform-notification-settings"))
}

/// The caption at the card's foot: which tabs post, then what the permission
/// leaves standing, a refusal naming where to lift it.
pub(crate) fn permission_caption(
    known: Option<NotificationPermission>,
    settings_location: Option<&str>,
) -> String {
    use NotificationPermission as P;
    let standing = match (known, settings_location) {
        (Some(P::Refused), Some(location)) => {
            t!("notifications-refused-at", location = location)
        }
        (Some(P::Refused), None) => t!("notifications-refused"),
        (Some(P::NotAsked), _) => t!(
            "notifications-not-asked",
            shown_tab = t!("notifications-shown-tab")
        ),
        (None | Some(P::Allowed | P::Unavailable), _) => t!("notifications-shown-tab"),
    };
    [t!("notifications-which-tabs"), standing].join(" ")
}

#[cfg(test)]
pub(crate) mod fake {
    use std::cell::{Cell, RefCell};
    use std::future::ready;

    use multishell_platform::PermissionAnswer;

    use super::*;

    /// Answers `read` with what it was last told and `request` with `on_request`.
    pub(crate) struct FakeDesk {
        pub(super) settled: Cell<NotificationPermission>,
        on_request: NotificationPermission,
        pub(crate) calls: RefCell<Vec<&'static str>>,
    }

    impl FakeDesk {
        pub(crate) fn install(
            settled: NotificationPermission,
            on_request: NotificationPermission,
            cx: &mut App,
        ) -> Rc<FakeDesk> {
            let desk = Rc::new(FakeDesk {
                settled: Cell::new(settled),
                on_request,
                calls: RefCell::default(),
            });
            install_permission_desk(Rc::new(SharedFake(desk.clone())), cx);
            desk
        }
    }

    struct SharedFake(Rc<FakeDesk>);

    impl PermissionDesk for SharedFake {
        fn read(&self) -> PermissionAnswer {
            self.0.calls.borrow_mut().push("read");
            Box::pin(ready(self.0.settled.get()))
        }

        fn request(&self) -> PermissionAnswer {
            self.0.calls.borrow_mut().push("request");
            self.0.settled.set(self.0.on_request);
            Box::pin(ready(self.0.on_request))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::TestAppContext;
    use multishell_platform::PermissionAnswer;
    use tokio::sync::oneshot;

    use super::fake::FakeDesk;
    use super::*;

    use NotificationPermission as P;

    fn only_attention(is_on: bool) -> NotificationPreference {
        let mut preference = NotificationPreference::default();
        for &state in NotifiableState::ALL {
            preference.set(state, false);
        }
        preference.set(NotifiableState::Attention, is_on);
        preference
    }

    #[test]
    fn turning_a_state_on_asks_and_keeps_the_answer() {
        let cx = TestAppContext::single();
        let desk = cx.update(|cx| FakeDesk::install(P::NotAsked, P::Refused, cx));

        cx.update(|cx| {
            ask_permission_if_turned_on(only_attention(false), only_attention(true), cx)
        });
        cx.run_until_parked();

        assert_eq!(*desk.calls.borrow(), ["request"]);
        assert_eq!(cx.update(|cx| known_permission(cx)), Some(P::Refused));
    }

    #[test]
    fn turning_a_state_off_or_leaving_it_on_asks_nothing() {
        let cx = TestAppContext::single();
        let desk = cx.update(|cx| FakeDesk::install(P::NotAsked, P::Allowed, cx));

        cx.update(|cx| {
            ask_permission_if_turned_on(only_attention(true), only_attention(false), cx);
            ask_permission_if_turned_on(only_attention(true), only_attention(true), cx);
        });
        cx.run_until_parked();

        assert!(desk.calls.borrow().is_empty());
    }

    #[test]
    fn a_known_grant_is_not_asked_for_again_and_a_refusal_is() {
        let asks = |known| asks_on_change(only_attention(false), only_attention(true), known);
        assert!(!asks(Some(P::Allowed)));
        assert!(asks(Some(P::Refused)));
        assert!(asks(None));
    }

    #[test]
    fn reading_again_takes_a_change_made_in_the_systems_settings_and_asks_nothing() {
        let cx = TestAppContext::single();
        let desk = cx.update(|cx| FakeDesk::install(P::Refused, P::Refused, cx));
        cx.update(read_permission_again);
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| known_permission(cx)), Some(P::Refused));

        desk.settled.set(P::Allowed);
        cx.update(read_permission_again);
        cx.run_until_parked();

        assert_eq!(cx.update(|cx| known_permission(cx)), Some(P::Allowed));
        assert_eq!(*desk.calls.borrow(), ["read", "read"]);
    }

    /// Answers each asking as the test says, in whatever order.
    #[derive(Default)]
    struct HeldDesk(Rc<RefCell<Vec<oneshot::Sender<P>>>>);

    impl HeldDesk {
        fn hold(&self) -> PermissionAnswer {
            let (answers, answer) = oneshot::channel();
            self.0.borrow_mut().push(answers);
            Box::pin(async { answer.await.unwrap_or(P::Unavailable) })
        }
    }

    impl PermissionDesk for HeldDesk {
        fn read(&self) -> PermissionAnswer {
            self.hold()
        }

        fn request(&self) -> PermissionAnswer {
            self.hold()
        }
    }

    #[test]
    fn a_read_begun_before_the_user_answered_does_not_undo_the_answer() {
        let cx = TestAppContext::single();
        let desk = HeldDesk::default();
        let held = desk.0.clone();
        cx.update(|cx| {
            install_permission_desk(Rc::new(desk), cx);
            read_permission_again(cx);
            ask_permission_if_turned_on(only_attention(false), only_attention(true), cx);
        });
        cx.run_until_parked();
        let request = held.borrow_mut().pop().unwrap();
        let read = held.borrow_mut().pop().unwrap();

        request.send(P::Allowed).unwrap();
        cx.run_until_parked();
        let _dropped = read.send(P::NotAsked);
        cx.run_until_parked();

        assert_eq!(cx.update(|cx| known_permission(cx)), Some(P::Allowed));
    }

    #[test]
    fn a_read_made_while_the_user_is_asked_leaves_their_answer_to_be_heard() {
        let cx = TestAppContext::single();
        let desk = HeldDesk::default();
        let held = desk.0.clone();
        cx.update(|cx| {
            install_permission_desk(Rc::new(desk), cx);
            ask_permission_if_turned_on(only_attention(false), only_attention(true), cx);
            read_permission_again(cx);
        });
        cx.run_until_parked();
        let read = held.borrow_mut().pop().unwrap();
        let request = held.borrow_mut().pop().unwrap();

        read.send(P::NotAsked).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| known_permission(cx)), Some(P::NotAsked));
        request.send(P::Allowed).unwrap();
        cx.run_until_parked();

        assert_eq!(cx.update(|cx| known_permission(cx)), Some(P::Allowed));
    }

    #[test]
    fn the_caption_says_permission_is_still_to_be_asked_or_where_a_refusal_is_lifted() {
        let shown_tab = t!("notifications-shown-tab");
        let not_asked = permission_caption(Some(P::NotAsked), Some("Settings"));
        assert!(not_asked.contains(&shown_tab));
        assert!(not_asked.ends_with("the first time you turn one of these on."));

        let refused = permission_caption(Some(P::Refused), Some("Settings"));
        assert!(refused.contains("turned off in Settings"));
        assert!(!refused.contains(&shown_tab));
        assert!(permission_caption(Some(P::Refused), None).ends_with(&t!("notifications-refused")));

        for unrefused in [None, Some(P::Allowed), Some(P::Unavailable)] {
            assert!(permission_caption(unrefused, None).ends_with(&shown_tab));
        }
    }
}
