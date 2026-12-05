import Foundation
import MultishellCore
import Testing

@testable import MultishellAppCore

@Suite @MainActor
struct AppModelNoTabsTitleTests {
  @Test func theTitleKeepsABranchWholeWhereItWraps() {
    let harness = Harness()
    let fix = Worktree(
      folder: harness.root.appendingPathComponent("fix"),
      projectID: harness.project.id,
      head: "c",
      branch: "fix/login-v2",
    )

    #expect(
      harness.model.noTabsTitle(of: fix) == t("empty.no-terminals", "fix/\u{2060}login-\u{2060}v2")
    )
  }
}
