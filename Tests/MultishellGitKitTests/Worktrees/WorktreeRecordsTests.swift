import Foundation
import MultishellCore
import Testing

@testable import MultishellGitKit

/// A watcher tick compares the records to decide whether to run `git worktree list`,
/// and `git status` writes the index into the same directory.
@Suite(.serialized)
struct WorktreeRecordsTests {
  @Test func indexWritesInALinkedWorktreeDoNotChangeTheRecords() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "work",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )
    let common = try await fixture.git.commonGitDirectory(fixture.project)
    let before = WorktreeRecords.read(in: common)
    #expect(before.files.keys.contains("worktrees/work/HEAD"))

    try "new\n".write(
      to: checkout.appendingPathComponent("n.txt"),
      atomically: true,
      encoding: .utf8,
    )
    _ = try await fixture.runner.run(["add", "n.txt"], in: checkout)
    _ = try await fixture.runner.run(["status", "--porcelain"], in: checkout)

    #expect(WorktreeRecords.read(in: common) == before)
  }

  @Test func branchSwitchesLocksAndNewWorktreesChangeTheRecords() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    let common = try await fixture.git.commonGitDirectory(fixture.project)
    let empty = WorktreeRecords.read(in: common)

    let checkout = try await fixture.coordinator.createThenRunPostCreateHook(
      branch: "work",
      in: fixture.project,
      settings: fixture.worktreeSettings,
    )
    let added = WorktreeRecords.read(in: common)
    #expect(added != empty)

    _ = try await fixture.runner.run(["checkout", "-q", "-b", "elsewhere"], in: checkout)
    let switched = WorktreeRecords.read(in: common)
    #expect(switched != added)

    _ = try await fixture.runner.run(
      ["worktree", "lock", checkout.path],
      in: fixture.project.folder,
    )
    let locked = WorktreeRecords.read(in: common)
    #expect(locked != switched)

    _ = try await fixture.runner.run(
      ["checkout", "-q", "-b", "main-moved"],
      in: fixture.project.folder,
    )
    #expect(WorktreeRecords.read(in: common) != locked, "the main HEAD counts too")
  }

  @Test func branchSwitchesChangeTheRecordsWhereGitKeepsRefsInReftable() async throws {
    let fixture = try await RepositoryFixture.make()
    defer { fixture.tearDown() }
    _ = try await fixture.runner.run(
      ["refs", "migrate", "--ref-format=reftable"],
      in: fixture.project.folder,
    )
    let checkout = try await fixture.addWorktree(onNewBranch: "work")
    let common = try await fixture.git.commonGitDirectory(fixture.project)
    let added = WorktreeRecords.read(in: common)

    _ = try await fixture.runner.run(["checkout", "-q", "-b", "elsewhere"], in: checkout)
    let switched = WorktreeRecords.read(in: common)
    #expect(switched != added)

    _ = try await fixture.runner.run(
      ["checkout", "-q", "-b", "main-moved"],
      in: fixture.project.folder,
    )
    #expect(WorktreeRecords.read(in: common) != switched, "the main HEAD counts too")
  }
}
