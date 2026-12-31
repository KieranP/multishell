//! The notification centre's permission, macOS's alone, read and asked through
//! the crate that posts the banners.

use std::pin::Pin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationPermission {
    NotAsked,
    Allowed,
    Refused,
    /// Nothing to ask: Linux has no such permission, and a binary outside an
    /// app bundle has no notification centre.
    Unavailable,
}

pub type PermissionAnswer = Pin<Box<dyn Future<Output = NotificationPermission>>>;

/// The desktop's side. A test brings its own, as none may ask the real one.
pub trait PermissionDesk {
    /// What was last answered, without asking the user.
    fn read(&self) -> PermissionAnswer;
    /// Shows the system's dialog the first time, and answers what was settled
    /// then every time after.
    fn request(&self) -> PermissionAnswer;
}

pub struct SystemPermissionDesk;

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
