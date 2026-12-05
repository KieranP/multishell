import Foundation
import TestScratch
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

extension AppModelBranchScansTests {
  @Test func aScanOvertakenByOneForANewOverrideLeavesTheNewBase() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    _ = try await harness.git.run(["branch", "develop"], in: harness.project.folder)
    let gate = harness.root.appendingPathComponent("gate")
    let held = harness.root.appendingPathComponent("held")
    try harness.wrapGit(
      in: """
        case "$*" in
          *for-each-ref*refs/heads*)
            if mkdir '\(harness.root.path)/first-scan' 2>/dev/null; then
              touch '\(held.path)'
              \(harness.holdLine(until: gate))
            fi ;;
        esac
        """
    )
    let overtaken = Task { await harness.model.refreshBranchScan(of: harness.project) }
    try await waitUntil { FileManager.default.fileExists(atPath: held.path) }

    harness.model.setSettings(ProjectSettings(defaultBranch: "develop"), for: harness.project)
    await harness.model.refreshBranchScan(of: harness.project)
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    await overtaken.value

    #expect(harness.model.defaultBranchName(of: harness.project) == "develop")
  }
}
