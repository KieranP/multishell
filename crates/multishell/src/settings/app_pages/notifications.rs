//! All Projects' Notifications page: the states that post a banner, and whether the desktop lets
//! them.

use gpui::{AnyElement, App};
use multishell_core::model::settings::NotifiableState;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::form::FormRow;

use crate::notifications::SHORTEST_NOTIFIED_SECONDS;
use crate::notifications::permission::{
    known_permission, notification_settings_location, permission_caption, set_state_notifies,
};
use crate::settings::page_rows::{SwitchSetting, switch_row, titled};
use crate::words::t;

pub(super) fn groups(
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    cx: &App,
) -> Vec<AnyElement> {
    let preference = workspace.notification_preference;
    let mut rows = Vec::new();
    for &state in NotifiableState::ALL {
        let (id, label, info) = match state {
            NotifiableState::Attention => (
                "notifications-attention",
                t!("state-attention"),
                t!("notifications-attention-info"),
            ),
            NotifiableState::Failed => (
                "notifications-error",
                t!("state-error"),
                t!(
                    "notifications-error-info",
                    seconds = SHORTEST_NOTIFIED_SECONDS
                ),
            ),
            NotifiableState::Done => (
                "notifications-done",
                t!("state-done"),
                t!(
                    "notifications-done-info",
                    seconds = SHORTEST_NOTIFIED_SECONDS
                ),
            ),
        };
        rows.push(switch_row(
            SwitchSetting {
                id,
                label,
                info,
                is_on: preference.notifies(state),
                is_enabled: true,
                write: move |is_on, cx| {
                    set_state_notifies(state, is_on, cx);
                },
            },
            colors,
        ));
    }
    let location = notification_settings_location();
    let caption = permission_caption(known_permission(cx), location.as_deref());
    rows.push(FormRow::Caption(caption.into()));
    vec![titled(t!("notifications-section-states"), rows, colors)]
}
