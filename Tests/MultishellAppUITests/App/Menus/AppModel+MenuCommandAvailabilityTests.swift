import Testing

@testable import MultishellAppCore
@testable import MultishellAppUI

@Suite @MainActor
struct AppModelMenuCommandAvailabilityTests {
  @Test func withNoWorktreeInViewItsCommandsCannotActButTheOthersCan() {
    let harness = ModelHarness()
    let worktreeCommands = [
      t("menu.new-tab"), t("menu.split-right"), t("menu.close-pane"), t("menu.next-tab"),
      t("menu.files-pane"), t("menu.changes-pane"), t("menu.review-pane"),
    ]

    for title in worktreeCommands {
      #expect(!harness.model.isMenuCommandAvailable(titled: title), "\(title)")
    }
    #expect(harness.model.isMenuCommandAvailable(titled: t("menu.new-worktree")))
    #expect(harness.model.isMenuCommandAvailable(titled: t("label.agents")))
  }
}
