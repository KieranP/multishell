//! The desktop's settings, read through the XDG settings portal, which GNOME,
//! KDE and wlroots desktops each answer.

use zbus::{Connection, OwnedVariant};

use crate::Logger;
use crate::reduce_motion::reduces_motion_from;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS_INTERFACE: &str = "org.freedesktop.portal.Settings";

/// `None` where the session bus or the portal cannot be reached.
pub(super) async fn reduces_motion(log: Logger) -> Option<bool> {
    let connection = session_bus("reaching the session bus for Reduce Motion", log).await?;
    let reduced_motion = read(&connection, "org.freedesktop.appearance", "reduced-motion")
        .await
        .and_then(|value| u32::try_from(value).ok());
    let enables_animations = match reduced_motion {
        Some(_) => None,
        None => read(
            &connection,
            "org.gnome.desktop.interface",
            "enable-animations",
        )
        .await
        .and_then(|value| bool::try_from(value).ok()),
    };
    Some(reduces_motion_from(reduced_motion, enables_animations))
}

/// GNOME's `action-double-click-titlebar`; `None` where the portal does not
/// hold it or cannot be reached.
pub(super) async fn title_bar_double_click(log: Logger) -> Option<String> {
    let connection = session_bus("reaching the session bus for the title bar", log).await?;
    read(
        &connection,
        "org.gnome.desktop.wm.preferences",
        "action-double-click-titlebar",
    )
    .await
    .and_then(|value| String::try_from(value).ok())
}

async fn session_bus(operation: &str, log: Logger) -> Option<Connection> {
    Connection::session()
        .await
        .inspect_err(|error| log(operation, error))
        .ok()
}

/// `None` for a key the portal does not hold, which it answers with an error.
async fn read(connection: &Connection, namespace: &str, key: &str) -> Option<OwnedVariant> {
    let reply = connection
        .call_method(
            Some(PORTAL),
            PORTAL_PATH,
            Some(SETTINGS_INTERFACE),
            "ReadOne",
            &(namespace, key),
        )
        .await
        .ok()?;
    reply.body().deserialize::<OwnedVariant>().ok()
}
