import Foundation
import TestScratch
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit
@testable import MultishellServices

@Suite(.serialized) @MainActor
struct AppModelBranchStartPointsTests {
  @Test func onlyACheckedOutBranchIsAskedWhereItWasMadeFrom() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.connectServices()
    try await harness.addOrigin()
    _ = try await harness.git.run(
      ["push", "-q", "origin", "HEAD:refs/heads/release"],
      in: harness.project.folder,
    )
    _ = try await harness.git.run(["fetch", "-q", "origin"], in: harness.project.folder)
    _ = try await harness.git.run(
      ["branch", "-q", "--track", "side", "origin/release"],
      in: harness.project.folder,
    )
    harness.git.runLog.setRecording(true)

    await harness.model.refreshBranchScan(of: harness.project)

    let asked = harness.git.runLog.drain().finishedRuns.filter { run in
      run.command.hasPrefix("git reflog")
    }
    #expect(asked.isEmpty, "side has no worktree, so no row to show")
  }

  @Test func aBranchMadeOutsideTheWorktreeFolderKeepsTheTeammatesBranchItFollows() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.connectServices()
    try await harness.addOrigin()
    let project = harness.project.folder
    _ = try await harness.git.run(
      ["push", "-q", "origin", "HEAD:refs/heads/alice/fix"],
      in: project,
    )
    _ = try await harness.git.run(["fetch", "-q", "origin"], in: project)
    _ = try await harness.git.run(
      ["switch", "-q", "-c", "review", "origin/alice/fix"],
      in: project,
    )
    await harness.model.refreshWorktrees(of: harness.project)
    let review = try #require(harness.worktree(onBranch: "review"))

    await harness.model.refreshBranchScan(of: harness.project)

    #expect(harness.model.remoteState.upstreams[review.id]?.branch == "alice/fix")
  }

  @Test func aBranchWhoseStartPointGitFailedToReadIsAskedAgain() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.connectServices()
    try await harness.addOrigin()
    let project = harness.project.folder
    _ = try await harness.git.run(
      ["push", "-q", "origin", "HEAD:refs/heads/release"],
      in: project,
    )
    _ = try await harness.git.run(["fetch", "-q", "origin"], in: project)
    _ = try await harness.git.run(
      ["branch", "-q", "--track", "side", "origin/release"],
      in: project,
    )
    let sidePath = harness.model.effectiveWorktreeSettings(for: harness.project)
      .worktreePath(forBranch: "side", in: harness.project)
    _ = try await harness.git.run(["worktree", "add", "-q", sidePath.path, "side"], in: project)
    let failing = harness.root.appendingPathComponent("reflog-fails")
    try Data().write(to: failing)
    try harness.wrapGit(in: "case \"$*\" in *reflog*) [ -e '\(failing.path)' ] && exit 1 ;; esac")
    await harness.model.refreshWorktrees(of: harness.project)
    let side = try #require(harness.worktree(onBranch: "side"))
    await harness.model.refreshBranchScan(of: harness.project)
    #expect(harness.model.remoteState.upstreams[side.id] != nil)

    try FileManager.default.removeItem(at: failing)
    await harness.model.refreshBranchScan(of: harness.project)

    #expect(harness.model.remoteState.upstreams[side.id] == nil)
  }

  @Test func aProjectRemovedWhileAStartPointIsReadKeepsNone() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.connectServices()
    try await harness.addOrigin()
    let project = harness.project.folder
    _ = try await harness.git.run(
      ["push", "-q", "origin", "HEAD:refs/heads/release"],
      in: project,
    )
    _ = try await harness.git.run(["fetch", "-q", "origin"], in: project)
    _ = try await harness.git.run(
      ["branch", "-q", "--track", "side", "origin/release"],
      in: project,
    )
    let sidePath = harness.model.effectiveWorktreeSettings(for: harness.project)
      .worktreePath(forBranch: "side", in: harness.project)
    _ = try await harness.git.run(["worktree", "add", "-q", sidePath.path, "side"], in: project)
    await harness.model.refreshWorktrees(of: harness.project)
    let gate = harness.root.appendingPathComponent("gate")
    let reading = harness.root.appendingPathComponent("reading")
    try harness.wrapGit(
      in: """
        case "$*" in
          *reflog*--format=%gs*) touch '\(reading.path)'; \(harness.holdLine(until: gate)) ;;
        esac
        """
    )
    let id = harness.project.id
    let scan = Task { await harness.model.refreshBranchScan(of: harness.project) }
    try await waitUntil { FileManager.default.fileExists(atPath: reading.path) }

    harness.model.removeProject(harness.project)
    try Data().write(to: gate)
    await scan.value

    #expect(harness.model.remoteState.branchStartPoints[id] == nil)
  }

  @Test func aBranchStartedFromAnotherRemoteBranchTakesNoneOfItsServices() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.connectServices()
    try await harness.addOrigin()
    _ = try await harness.git.run(
      ["push", "-q", "origin", "HEAD:refs/heads/release"],
      in: harness.project.folder,
    )
    _ = try await harness.git.run(["fetch", "-q", "origin"], in: harness.project.folder)
    let directory = harness.model.effectiveWorktreeSettings(for: harness.project)
      .worktreePath(forBranch: "feature", in: harness.project)
    try await TestRepository.addWorktree(
      onNewBranch: "feature",
      at: directory,
      in: harness.project.folder,
      using: harness.git,
      from: "origin/release",
    )
    await harness.model.refreshWorktrees(of: harness.project)
    let feature = try #require(harness.worktree(onBranch: "feature"))

    await harness.model.refreshBranchScan(of: harness.project)

    #expect(
      harness.model.remoteState.upstreams[feature.id] == nil,
      "release's pull request is not feature's",
    )
  }
}
