//! The system's banners. An app bundle on macOS posts its own, as GPUI's play no sound; elsewhere,
//! and in tests, GPUI posts them. See docs/design/agents/board-and-pane-rows.md.

use gpui::{App, SharedString, SystemNotification};

use crate::Logger;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    /// A later banner of the same tag replaces this one.
    pub tag: SharedString,
    pub title: SharedString,
    pub body: SharedString,
}

/// Call before any banner is posted. `on_click` is given the banner's tag.
pub fn init_banners(on_click: impl Fn(&str, &mut App) + 'static, log: Logger, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if notification_center::is_available() {
        return notification_center::init(on_click, log, cx);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = log;
    cx.on_system_notification_response(move |response, cx| on_click(&response.tag, cx));
}

pub fn show_banner(banner: Banner, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if let Some(center) = cx.try_global::<notification_center::NotificationCenter>() {
        return center.send(BannerCommand::Show(banner));
    }
    cx.show_system_notification(SystemNotification {
        tag: banner.tag,
        title: banner.title,
        body: banner.body,
        actions: Vec::new(),
    });
}

pub fn dismiss_banner(tag: &str, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if let Some(center) = cx.try_global::<notification_center::NotificationCenter>() {
        return center.send(BannerCommand::Dismiss(tag.to_owned().into()));
    }
    cx.dismiss_system_notification(tag).detach();
}

/// Every banner the app has up, whichever run posted it. Only a Mac's bundle can list them:
/// elsewhere those of `known_tags` go.
pub fn dismiss_every_banner(known_tags: impl IntoIterator<Item = String>, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if let Some(center) = cx.try_global::<notification_center::NotificationCenter>() {
        return center.send(BannerCommand::DismissEvery);
    }
    for tag in known_tags {
        dismiss_banner(&tag, cx);
    }
}

#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Debug, PartialEq, Eq)]
enum BannerCommand {
    Show(Banner),
    Dismiss(SharedString),
    DismissEvery,
}

#[cfg(any(target_os = "macos", test))]
impl BannerCommand {
    fn tag(&self) -> Option<&SharedString> {
        match self {
            BannerCommand::Show(banner) => Some(&banner.tag),
            BannerCommand::Dismiss(tag) => Some(tag),
            BannerCommand::DismissEvery => None,
        }
    }

    fn overrides(&self, earlier: &BannerCommand) -> bool {
        *self == BannerCommand::DismissEvery || self.tag() == earlier.tag()
    }
}

/// What is left to do for commands that waited together: a banner taken back or
/// replaced meanwhile is never shown.
#[cfg(any(target_os = "macos", test))]
fn last_of_each_tag(commands: Vec<BannerCommand>) -> Vec<BannerCommand> {
    let mut last: Vec<BannerCommand> = Vec::new();
    for command in commands {
        last.retain(|it| !command.overrides(it));
        last.push(command);
    }
    last
}

#[cfg(target_os = "macos")]
mod notification_center {
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{App, AsyncApp, Global, SharedString, Task};
    use mac_usernotifications::{
        Notification, NotificationHandle, cancel_pending, check_bundle, close_delivered,
        get_delivered_notification_ids, get_pending_notification_ids, request_auth,
    };
    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

    use super::{Banner, BannerCommand, last_of_each_tag};
    use crate::Logger;

    /// Without a timeout the crate asks the system twice a second whether each
    /// banner still stands; with one it waits on a single timer.
    const LONGEST_A_BANNER_STANDS: Duration = Duration::from_secs(365 * 24 * 60 * 60);

    type ClickHandler = Rc<dyn Fn(&str, &mut App)>;

    pub(super) struct NotificationCenter {
        commands: UnboundedSender<BannerCommand>,
        log: Logger,
    }

    impl Global for NotificationCenter {}

    impl NotificationCenter {
        pub(super) fn send(&self, command: BannerCommand) {
            if let Err(error) = self.commands.send(command) {
                (self.log)("queueing a banner", &error);
            }
        }
    }

    /// Never in a test, which must not ask for the permission.
    pub(super) fn is_available() -> bool {
        !cfg!(feature = "test-support") && check_bundle().is_ok()
    }

    pub(super) fn init(on_click: impl Fn(&str, &mut App) + 'static, log: Logger, cx: &mut App) {
        let (sender, commands) = unbounded_channel();
        cx.set_global(NotificationCenter {
            commands: sender,
            log,
        });
        let on_click: ClickHandler = Rc::new(on_click);
        cx.spawn(async move |cx| carry_out(commands, on_click, log, cx).await)
            .detach();
    }

    /// One command at a time, so a banner taken back at once is not posted after.
    async fn carry_out(
        mut commands: UnboundedReceiver<BannerCommand>,
        on_click: ClickHandler,
        log: Logger,
        cx: &mut AsyncApp,
    ) {
        let mut is_allowed = false;
        let mut clicks: HashMap<SharedString, Task<()>> = HashMap::new();
        while let Some(command) = commands.recv().await {
            let mut waiting = vec![command];
            drain(&mut commands, &mut waiting);
            let shows_one = waiting
                .iter()
                .any(|it| matches!(it, BannerCommand::Show(_)));
            if shows_one && !is_allowed {
                is_allowed = request_auth().await.unwrap_or(false);
                drain(&mut commands, &mut waiting);
            }
            for command in last_of_each_tag(waiting) {
                if let Some(tag) = command.tag() {
                    clicks.remove(tag);
                }
                match command {
                    BannerCommand::Show(banner) if is_allowed => {
                        let tag = banner.tag.clone();
                        match notification(banner).send().await {
                            Ok(posted) => {
                                let click = hear_click(posted, tag.clone(), on_click.clone(), cx);
                                clicks.insert(tag, click);
                            }
                            Err(error) => log("posting a banner", &error),
                        }
                    }
                    BannerCommand::Show(_) => {}
                    BannerCommand::Dismiss(tag) => take_back(&tag).await,
                    BannerCommand::DismissEvery => {
                        clicks.clear();
                        let mut tags = get_pending_notification_ids().await;
                        tags.extend(get_delivered_notification_ids().await);
                        for tag in tags {
                            take_back(&tag).await;
                        }
                    }
                }
            }
        }
    }

    async fn take_back(tag: &str) {
        cancel_pending(tag).await;
        close_delivered(tag).await;
    }

    fn drain(commands: &mut UnboundedReceiver<BannerCommand>, into: &mut Vec<BannerCommand>) {
        while let Ok(command) = commands.try_recv() {
            into.push(command);
        }
    }

    fn notification(banner: Banner) -> Notification {
        Notification::new()
            .id(&banner.tag)
            .title(banner.title)
            .message(banner.body)
            .default_sound()
            .timeout(LONGEST_A_BANNER_STANDS)
    }

    fn hear_click(
        posted: NotificationHandle,
        tag: SharedString,
        on_click: ClickHandler,
        cx: &AsyncApp,
    ) -> Task<()> {
        cx.spawn(async move |cx| {
            if let Ok(response) = posted.response().await
                && response.is_default_action()
            {
                cx.update(|cx| on_click(&tag, cx));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{SystemNotificationResponse, TestAppContext};

    use super::*;

    fn banner(tag: &'static str, title: &'static str) -> Banner {
        Banner {
            tag: tag.into(),
            title: title.into(),
            body: "Done".into(),
        }
    }

    #[test]
    fn commands_that_waited_together_leave_only_each_tags_last() {
        let left = last_of_each_tag(vec![
            BannerCommand::Show(banner("a", "taken back")),
            BannerCommand::Show(banner("b", "replaced")),
            BannerCommand::Dismiss("a".into()),
            BannerCommand::Dismiss("c".into()),
            BannerCommand::Show(banner("b", "stands")),
            BannerCommand::Show(banner("c", "shown again")),
        ]);

        assert_eq!(
            left,
            [
                BannerCommand::Dismiss("a".into()),
                BannerCommand::Show(banner("b", "stands")),
                BannerCommand::Show(banner("c", "shown again")),
            ]
        );
    }

    #[test]
    fn taking_back_every_banner_leaves_only_those_shown_after_it() {
        let left = last_of_each_tag(vec![
            BannerCommand::Show(banner("a", "taken back")),
            BannerCommand::Dismiss("b".into()),
            BannerCommand::DismissEvery,
            BannerCommand::Show(banner("a", "stands")),
        ]);

        assert_eq!(
            left,
            [
                BannerCommand::DismissEvery,
                BannerCommand::Show(banner("a", "stands")),
            ]
        );
    }

    #[test]
    fn with_no_notification_centre_the_known_tags_banners_are_taken_back() {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            cx.set_app_identity("multishell.test", "Multishell");
            show_banner(banner("a", "first"), cx);
            show_banner(banner("b", "second"), cx);
            dismiss_every_banner(["a".to_owned(), "b".to_owned()], cx);
        });
        cx.run_until_parked();

        assert!(cx.delivered_system_notifications().is_empty());
    }

    #[test]
    fn a_banner_is_shown_replaced_clicked_and_taken_back_by_its_tag() {
        let cx = TestAppContext::single();
        let clicked = Rc::new(RefCell::new(Vec::new()));
        cx.update(|cx| {
            cx.set_app_identity("multishell.test", "Multishell");
            let heard = clicked.clone();
            init_banners(
                move |tag, _| heard.borrow_mut().push(tag.to_owned()),
                |doing, error| panic!("{doing}: {error}"),
                cx,
            );
            show_banner(banner("a", "first"), cx);
            show_banner(banner("a", "second"), cx);
            show_banner(banner("b", "other"), cx);
            dismiss_banner("b", cx);
        });
        cx.run_until_parked();

        let standing = cx.delivered_system_notifications();
        assert_eq!(standing.len(), 1);
        assert_eq!(standing[0].title, "second");
        assert_eq!(cx.dismissed_system_notifications(), ["b"]);
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: "a".into(),
            action_id: None,
        });
        cx.run_until_parked();
        assert_eq!(*clicked.borrow(), ["a"]);
    }
}
