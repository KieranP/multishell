import MultishellCore

/// Everything Settings > Notifications says, a row per state: they are wanted
/// separately, a finished build by someone who wants no word of a question.
public enum NotificationSettingsText {
  /// One state's toggle, and what its (i) says about the reports behind it.
  public struct Row: Identifiable, Equatable, Sendable {
    public let state: SessionState
    public let title: String
    public let info: String

    public var id: SessionState { state }
  }

  public static let rows: [Row] =
    NotificationPreference.notifiableStates.map { state in
      Row(state: state, title: state.displayName, info: info(for: state))
    }

  /// True however the permission went. The tail is what "frontmost" means to
  /// the reader, and is not droppable.
  private static var shownTabNote: String { t("notifications.shown-tab") }

  /// The caption at the foot of the card, said once rather than behind each
  /// row's (i): which tabs post, then what the permission leaves standing.
  static func caption(
    for authorization: NotificationAuthorization,
    notificationSettingsLocation: String?,
  ) -> String {
    let standing = standingNote(
      for: authorization,
      notificationSettingsLocation: notificationSettingsLocation,
    )
    return [t("notifications.which-tabs"), standing].joined(separator: " ")
  }

  /// A refusal replaces the shown tab's note; no desktop is named here.
  private static func standingNote(
    for authorization: NotificationAuthorization,
    notificationSettingsLocation: String?,
  ) -> String {
    switch authorization {
    case .refused:
      if let notificationSettingsLocation {
        t("notifications.refused-at", notificationSettingsLocation)
      } else {
        t("notifications.refused")
      }

    case .notAsked:
      t("notifications.not-asked", shownTabNote)

    case .allowed, .unavailable:
      shownTabNote
    }
  }

  private static func info(for state: SessionState) -> String {
    switch state {
    case .attention:
      t("notifications.attention-info")

    case .failed:
      t("notifications.error-info", Int(NotificationPolicy.minimumNotifiedSeconds))

    case .done:
      t("notifications.done-info", Int(NotificationPolicy.minimumNotifiedSeconds))

    case .running, .idle:
      t("notifications.running-info")
    }
  }
}
