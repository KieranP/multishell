import MultishellAppCore
import SwiftUI

/// Settings > Notifications, one toggle per reported state. The rows and the
/// caption are `NotificationSettingsText`, which also words a refusal.
struct AppNotificationsPage: View {
  let model: AppModel

  var body: some View {
    SettingsForm {
      SettingsGroup(t("notifications.section-states")) {
        ForEach(NotificationSettingsText.rows) { row in
          InfoToggle(row.title, info: row.info, isOn: model.notificationBinding(for: row.state))
        }
        SettingsCaption(model.notificationSettingsCaption)
      }
    }
    .onAppear { model.refreshNotificationAuthorization() }
  }
}
