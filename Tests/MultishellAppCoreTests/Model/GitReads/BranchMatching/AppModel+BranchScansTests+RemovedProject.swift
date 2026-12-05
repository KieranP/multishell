import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

extension AppModelBranchScansTests {
  @Test func aRoundHoldingAProjectRemovedSinceScansNothingOfIt() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let removed = harness.project
    harness.model.removeProject(removed)
    harness.git.runLog.setRecording(true)

    await harness.model.refreshBranchScan(of: removed)

    #expect(harness.model.remoteState.branchScansBegun[removed.id] == nil)
    #expect(harness.git.runLog.drain().finishedRuns.isEmpty)
  }
}
