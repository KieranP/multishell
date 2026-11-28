import MultishellCore
import Testing

@testable import MultishellAppCore

/// The Notifications tab is a view and untested; everything it says is here.
@Suite
struct NotificationSettingsTextTests {
  @Test func thereIsARowPerStateANotificationCanBeAskedFor() {
    #expect(NotificationSettingsText.rows.map(\.state) == NotificationPreference.notifiableStates)
    #expect(NotificationSettingsText.rows.map(\.title) == ["Waiting on you", "Failed", "Done"])
  }

  @Test func everyCaptionOpensBySayingWhichTabsPostAndWhen() {
    let opening =
      "A tab you are not looking at posts a notification when it reports one of these."
    for authorization in [NotificationAuthorization.notAsked, .allowed, .unavailable, .refused] {
      let caption = NotificationSettingsText.caption(
        for: authorization,
        notificationSettingsLocation: nil,
      )
      #expect(caption.hasPrefix(opening), "\(authorization)")
    }
  }

  /// Help sits behind each row's (i), and the ten-second floor is named
  /// where it applies: a finished command is held to it, a question is not.
  @Test func eachRowCarriesItsHelpAndNamesTheFloorWhereItApplies() {
    for row in NotificationSettingsText.rows {
      #expect(!row.info.isEmpty, "\(row.state)")
    }
    #expect(
      NotificationSettingsText.rows.allSatisfy { row in
        !row.info.contains(
          NotificationSettingsText.caption(for: .allowed, notificationSettingsLocation: nil)
        )
      },
      "what holds for every notification is said once at the foot of the page",
    )
    let floor = Int(NotificationPolicy.minimumNotifiedSeconds)
    #expect(
      NotificationSettingsText.rows.filter { $0.info.contains("\(floor) seconds") }.map(\.state)
        == [.failed, .done],
      "waiting is never short",
    )
  }

  /// The three toggles do nothing until a refusal is lifted, so where to lift it
  /// is all the caption says then.
  @Test func aRefusalReplacesTheCaptionAndSaysWhereToLiftIt() {
    let place = "System Settings > Notifications"
    let refused = NotificationSettingsText.caption(
      for: .refused,
      notificationSettingsLocation: place,
    )
    #expect(refused.contains(place), "the desktop names the place, not this")
    for authorization in [NotificationAuthorization.notAsked, .allowed, .unavailable] {
      #expect(
        NotificationSettingsText.caption(for: authorization, notificationSettingsLocation: place)
          != refused,
        "\(authorization)",
      )
    }
    #expect(
      !NotificationSettingsText.caption(for: .refused, notificationSettingsLocation: nil).contains(
        "Settings"
      ),
      "a desktop with no such place is not sent to one",
    )
  }

  /// A notification daemon that posts without permission answers `unavailable`,
  /// and a page there would promise a dialog nobody will see.
  @Test func onlyAnUnansweredPermissionPromisesToAsk() {
    #expect(
      NotificationSettingsText.caption(for: .notAsked, notificationSettingsLocation: nil).contains(
        "Permission"
      )
    )
    for settled in [NotificationAuthorization.allowed, .unavailable] {
      #expect(
        !NotificationSettingsText.caption(for: settled, notificationSettingsLocation: nil).contains(
          "Permission"
        ),
        "\(settled)",
      )
    }
  }
}
