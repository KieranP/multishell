//! Whether the desktop lets the app post banners: asked as a state's toggle
//! turns on, read again as the Notifications page opens or comes forward.

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{App, Global};
use multishell_core::model::settings::NotificationPreference;

use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    all(not(target_os = "macos"), not(test)),
    expect(dead_code, reason = "Linux asks for no permission, so none is refused")
)]
pub(crate) enum NotificationPermission {
    NotAsked,
    Allowed,
    Refused,
    /// Nothing to ask: Linux has no such permission, and a binary outside an
    /// app bundle has no notification centre.
    Unavailable,
}

pub(crate) type PermissionAnswer = Pin<Box<dyn Future<Output = NotificationPermission>>>;

/// The desktop's side. A test brings its own, as none may ask the real one.
pub(crate) trait PermissionDesk {
    /// What was last answered, without asking the user.
    fn read(&self) -> PermissionAnswer;
    /// Shows the system's dialog the first time, and answers what was settled
    /// then every time after.
    fn request(&self) -> PermissionAnswer;
}

struct PermissionState {
    /// `None` until this run has heard an answer.
    known: Option<NotificationPermission>,
    desk: Rc<dyn PermissionDesk>,
}

impl Global for PermissionState {}

/// Set once at launch. With none, nothing is ever asked.
pub(crate) fn install_permission_desk(desk: Rc<dyn PermissionDesk>, cx: &mut App) {
    cx.set_global(PermissionState { known: None, desk });
}

pub(crate) fn known_permission(cx: &App) -> Option<NotificationPermission> {
    cx.try_global::<PermissionState>()?.known
}

/// Picks up a refusal or a grant made in the system's settings since.
pub(crate) fn read_permission_again(cx: &mut App) {
    if let Some(state) = cx.try_global::<PermissionState>() {
        let answer = state.desk.read();
        record_when_answered(answer, cx);
    }
}

/// Asks there and then when the change turns a state on, so the dialog
/// arrives while the user looks at what it is about.
pub(crate) fn ask_permission_if_turned_on(
    before: NotificationPreference,
    after: NotificationPreference,
    cx: &mut App,
) {
    let Some(state) = cx.try_global::<PermissionState>() else {
        return;
    };
    if asks_on_change(before, after, state.known) {
        let answer = state.desk.request();
        record_when_answered(answer, cx);
    }
}

fn record_when_answered(answer: PermissionAnswer, cx: &mut App) {
    cx.spawn(async move |cx| {
        let permission = answer.await;
        cx.update(|cx| {
            if cx.has_global::<PermissionState>() {
                cx.global_mut::<PermissionState>().known = Some(permission);
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

fn asks_on_change(
    before: NotificationPreference,
    after: NotificationPreference,
    known: Option<NotificationPermission>,
) -> bool {
    let turns_one_on = NotificationPreference::NOTIFIABLE_STATES
        .into_iter()
        .any(|state| after.notifies(state) && !before.notifies(state));
    turns_one_on && known != Some(NotificationPermission::Allowed)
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

    use super::*;

    /// Answers `read` with what it was last told and `request` with `on_request`.
    pub(crate) struct FakeDesk {
        pub(crate) settled: Cell<NotificationPermission>,
        pub(crate) on_request: NotificationPermission,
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
    use gpui::TestAppContext;
    use multishell_core::shared::session_state::SessionState;

    use super::fake::FakeDesk;
    use super::*;

    use NotificationPermission as P;

    fn only_attention(is_on: bool) -> NotificationPreference {
        let mut preference = NotificationPreference::default();
        for state in NotificationPreference::NOTIFIABLE_STATES {
            preference.set(state, false);
        }
        preference.set(SessionState::Attention, is_on);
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
