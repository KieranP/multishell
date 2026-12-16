//! The notification centre's permission, macOS's alone: GPUI asks for it as it
//! posts, and neither asks earlier nor says what was answered.

#[cfg(target_os = "macos")]
use std::cell::OnceCell;

#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::runtime::ProtocolObject;
#[cfg(target_os = "macos")]
use objc2_user_notifications::{UNUserNotificationCenter, UNUserNotificationCenterDelegate};

use crate::notifications::{NotificationPermission, PermissionAnswer, PermissionDesk};

pub(crate) struct SystemPermissionDesk;

#[cfg(target_os = "macos")]
impl PermissionDesk for SystemPermissionDesk {
    fn read(&self) -> PermissionAnswer {
        Box::pin(read())
    }

    /// Reads first, so the dialog never waits with the crate's delegate in place.
    fn request(&self) -> PermissionAnswer {
        Box::pin(async {
            if read().await == NotificationPermission::Unavailable {
                return NotificationPermission::Unavailable;
            }
            match mac_usernotifications::request_auth().await {
                Ok(true) => NotificationPermission::Allowed,
                Ok(false) | Err(_) => read().await,
            }
        })
    }
}

#[cfg(target_os = "macos")]
type ClickDelegate = Retained<ProtocolObject<dyn UNUserNotificationCenterDelegate>>;

#[cfg(target_os = "macos")]
thread_local! {
    /// Taken once, as a second read may start with the crate's in place.
    static GPUI_DELEGATE: OnceCell<Option<ClickDelegate>> = const { OnceCell::new() };
}

#[cfg(target_os = "macos")]
async fn read() -> NotificationPermission {
    use mac_usernotifications::AuthorizationStatus;

    // The notification centre aborts a process that is in no bundle.
    if mac_usernotifications::check_bundle().is_err() {
        return NotificationPermission::Unavailable;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    GPUI_DELEGATE.with(|kept| {
        kept.get_or_init(|| center.delegate());
    });
    let settings = mac_usernotifications::get_notification_settings().await;
    // The crate's first call puts its own delegate in, which drops a click on
    // a banner GPUI posted; Docs/design/settings.md.
    GPUI_DELEGATE.with(|kept| {
        center.setDelegate(kept.get().and_then(Option::as_deref));
    });
    match settings {
        Ok(settings) => match settings.authorization_status {
            AuthorizationStatus::NotDetermined => NotificationPermission::NotAsked,
            AuthorizationStatus::Denied => NotificationPermission::Refused,
            _ => NotificationPermission::Allowed,
        },
        Err(_) => NotificationPermission::Unavailable,
    }
}

#[cfg(not(target_os = "macos"))]
impl PermissionDesk for SystemPermissionDesk {
    fn read(&self) -> PermissionAnswer {
        Box::pin(std::future::ready(NotificationPermission::Unavailable))
    }

    fn request(&self) -> PermissionAnswer {
        self.read()
    }
}

/// Where the system keeps the permission, as its own settings spell the path.
pub(crate) fn notification_settings_location() -> Option<String> {
    cfg!(target_os = "macos").then(|| crate::words::t!("platform-notification-settings"))
}
