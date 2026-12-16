//! The notification centre's permission, macOS's alone, read and asked through
//! the crate that posts the banners.

use crate::notifications::{NotificationPermission, PermissionAnswer, PermissionDesk};

pub(crate) struct SystemPermissionDesk;

#[cfg(target_os = "macos")]
impl PermissionDesk for SystemPermissionDesk {
    fn read(&self) -> PermissionAnswer {
        Box::pin(read())
    }

    fn request(&self) -> PermissionAnswer {
        Box::pin(async {
            match mac_usernotifications::request_auth().await {
                Ok(true) => NotificationPermission::Allowed,
                Ok(false) | Err(_) => read().await,
            }
        })
    }
}

#[cfg(target_os = "macos")]
async fn read() -> NotificationPermission {
    use mac_usernotifications::AuthorizationStatus;

    match mac_usernotifications::get_notification_settings().await {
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
