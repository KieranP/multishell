import Foundation
import TestScratch
import TestSupport
import Testing

@testable import MultishellAppCore
@testable import MultishellCore
@testable import MultishellGitKit

extension AppModelControlWorktreesTests {
  @Test func aWorktreeIsRemovedWithNoDialogAndTheMainCheckoutIsRefused() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = await harness.model.answer(.newWorktree(order("feat/gone", in: harness)))
    let created = try #require(harness.worktree(onBranch: "feat/gone"))

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: ControlID.worktree(created.id),
          deletesBranch: true,
          forcesBranchDeletion: false,
          force: false,
        )
      )
    )

    #expect(reply == .done)
    #expect(harness.model.pendingWorktreeRemoval == nil)
    #expect(harness.worktree(onBranch: "feat/gone") == nil)
    #expect(!FileManager.default.fileExists(atPath: created.folder.path))
    let main = ControlID.worktree(harness.project.id)
    #expect(
      await harness.model.answer(
        .removeWorktree(
          WorktreeRemovalOrder(
            worktreeID: main,
            deletesBranch: false,
            forcesBranchDeletion: false,
            force: true,
          )
        )
      )
        == .refused(.worktreeNotRemovable(id: main))
    )
  }

  @Test func aRemovalWhileAnUpdateRunsThereIsRefusedAsAnUpdateUnderWay() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    let feature = try await harness.featureBehindOrigin()
    let gate = harness.root.appendingPathComponent("gate")
    let fetching = harness.root.appendingPathComponent("fetching")
    try harness.holdFetches(until: gate, touching: fetching)
    let update = Task { await harness.model.requestBaseUpdate(of: feature, by: .merge) }
    try await harness.awaitFetch(fetching)
    let id = ControlID.worktree(feature.id)

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: id,
          deletesBranch: false,
          forcesBranchDeletion: false,
          force: true,
        )
      )
    )
    try Data().write(to: gate)
    await update.value

    #expect(reply == .refused(.updateUnderWay(id: id)))
  }

  @Test func aDetachedWorktreeHoldingCommitsOnNoBranchIsRefusedUnlessForced() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    let worktree = try await harness.createWorktree(onBranch: "pinned")
    _ = try await harness.git.run(["checkout", "--detach"], in: worktree.folder)
    try await TestRepository.commit(
      "adrift",
      files: ["adrift.txt": "work"],
      in: worktree.folder,
      using: harness.git,
    )
    await harness.model.refreshWorktrees(of: harness.project)
    let id = ControlID.worktree(worktree.id)
    let removal = { (force: Bool) in
      WorktreeRemovalOrder(
        worktreeID: id,
        deletesBranch: false,
        forcesBranchDeletion: false,
        force: force,
      )
    }

    let refused = await harness.model.answer(.removeWorktree(removal(false)))
    let stillListed = harness.model.workspace.worktree(worktree.id) != nil
    let forced = await harness.model.answer(.removeWorktree(removal(true)))

    #expect(refused == .refused(.commitsOnNoBranch(id: id, count: 1)))
    #expect(stillListed)
    #expect(forced == .done)
  }

  @Test func aDetachedWorktreeRemovedElsewhereWhileItsCommitsAreCountedIsNotRemovedAgain()
    async throws
  {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    let worktree = try await harness.createWorktree(onBranch: "pinned")
    _ = try await harness.git.run(["checkout", "--detach"], in: worktree.folder)
    await harness.model.refreshWorktrees(of: harness.project)
    let gate = harness.root.appendingPathComponent("gate")
    let counting = harness.root.appendingPathComponent("counting")
    try harness.wrapGit(
      in: """
        case "$*" in
          *rev-list*--count*HEAD*--not*)
            touch '\(counting.path)'
            \(harness.holdLine(until: gate)) ;;
        esac
        """
    )
    let id = ControlID.worktree(worktree.id)
    let removal = Task {
      await harness.model.answer(
        .removeWorktree(
          WorktreeRemovalOrder(
            worktreeID: id,
            deletesBranch: false,
            forcesBranchDeletion: false,
            force: false,
          )
        )
      )
    }
    try await waitUntil { FileManager.default.fileExists(atPath: counting.path) }

    _ = try await harness.git.run(
      ["worktree", "remove", "--force", worktree.folder.path],
      in: harness.project.folder,
    )
    await harness.model.refreshWorktrees(of: harness.project)
    try Data().write(to: gate)

    let reply = await removal.value

    #expect(reply == .refused(.noWorktree(id: id)))
  }

  @Test func aBranchGitKeepsOnARemovalIsRefusedInTheAlertsWordsWithNoAlertLeftUp() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = await harness.model.answer(.newWorktree(order("feat/kept", in: harness)))
    let created = try #require(harness.worktree(onBranch: "feat/kept"))
    try await TestRepository.commit(
      "only here",
      files: ["kept.txt": "x"],
      in: created.folder,
      using: harness.git,
    )

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: ControlID.worktree(created.id),
          deletesBranch: true,
          forcesBranchDeletion: false,
          force: false,
        )
      )
    )

    guard case .alert? = reply.refusal else {
      Issue.record("not an alert: \(reply)")
      return
    }
    #expect(harness.model.presentedError == nil)
    #expect(try await harness.branches().contains("feat/kept"))
  }

  @Test func aForcedBranchDeletionDeletesABranchGitWouldKeepAndRaisesNoAlert() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = await harness.model.answer(.newWorktree(order("feat/kept", in: harness)))
    let created = try #require(harness.worktree(onBranch: "feat/kept"))
    try await TestRepository.commit(
      "only here",
      files: ["kept.txt": "x"],
      in: created.folder,
      using: harness.git,
    )
    let users = PresentedError(title: "Users", message: "Up before the removal")
    harness.model.presentedError = users

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: ControlID.worktree(created.id),
          deletesBranch: true,
          forcesBranchDeletion: true,
          force: false,
        )
      )
    )

    #expect(reply == .done)
    #expect(harness.worktree(onBranch: "feat/kept") == nil)
    #expect(try await !harness.branches().contains("feat/kept"))
    #expect(harness.model.presentedError?.id == users.id)
  }

  @Test func removingAWorktreeOnTheDefaultBranchKeepsItAsTheRowsRemoveDoes() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = try await harness.git.run(["switch", "-q", "-c", "develop"], in: harness.project.folder)
    await harness.model.createWorktree(
      branch: "main",
      basedOn: nil,
      createsBranch: false,
      in: harness.project,
    )
    let onMain = try #require(
      harness.model.workspace.worktrees(of: harness.project.id).first(where: { worktree in
        worktree.branch == "main" && worktree.folder != harness.project.folder
      })
    )

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: ControlID.worktree(onMain.id),
          deletesBranch: true,
          forcesBranchDeletion: true,
          force: false,
        )
      )
    )

    #expect(reply == .done)
    #expect(try await harness.branches().contains("main"))
  }

  @Test func aForcePastAWorkingAgentStillLeavesABranchGitWouldKeep() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = await harness.model.answer(.newWorktree(order("feat/kept", in: harness)))
    let created = try #require(harness.worktree(onBranch: "feat/kept"))
    try await TestRepository.commit(
      "only here",
      files: ["kept.txt": "x"],
      in: created.folder,
      using: harness.git,
    )
    await harness.model.stageHandles.setupTask(of: created.id)?.value
    harness.model.select(created)
    let tab = try #require(harness.model.workspace.activeTab(in: created.id))
    harness.model.receive(SessionStateReport(state: .running, sessionID: tab.focusedSessionID))
    #expect(harness.model.isAgentWorking(in: tab.focusedSessionID))

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: ControlID.worktree(created.id),
          deletesBranch: true,
          forcesBranchDeletion: false,
          force: true,
        )
      )
    )

    guard case .alert? = reply.refusal else {
      Issue.record("not an alert: \(reply)")
      return
    }
    #expect(try await harness.branches().contains("feat/kept"))
  }

  @Test func aHooksVetoReachesTheCommandLineInItsOwnWords() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = await harness.model.answer(.newWorktree(order("feat/kept", in: harness)))
    let created = try #require(harness.worktree(onBranch: "feat/kept"))
    await harness.model.stageHandles.setupTask(of: created.id)?.value
    harness.model.setSettings(
      ProjectSettings(preDeleteHook: "echo still in use >&2; exit 1"),
      for: harness.project,
    )
    let id = ControlID.worktree(created.id)

    let reply = await harness.model.answer(
      .removeWorktree(
        WorktreeRemovalOrder(
          worktreeID: id,
          deletesBranch: false,
          forcesBranchDeletion: false,
          force: false,
        )
      )
    )

    guard case .removalVetoed(let vetoed, let message)? = reply.refusal else {
      Issue.record("not a veto: \(reply)")
      return
    }
    #expect(vetoed == id)
    #expect(message.contains("still in use"), "\(message)")
    #expect(harness.worktree(onBranch: "feat/kept") != nil)
  }

  @Test func anAlertAnotherRaisesDuringARefusedRemovalStaysUpAndIsNotItsReason() async throws {
    let harness = try await GitHarness()
    defer { harness.tearDown() }
    harness.model.setTrashesRemovedWorktrees(false)
    _ = await harness.model.answer(.newWorktree(order("feat/kept", in: harness)))
    let created = try #require(harness.worktree(onBranch: "feat/kept"))
    await harness.model.stageHandles.setupTask(of: created.id)?.value
    let gate = harness.root.appendingPathComponent("gate")
    harness.model.setSettings(
      ProjectSettings(
        preDeleteHook: """
          \(harness.holdLine(until: gate))
          exit 1
          """
      ),
      for: harness.project,
    )
    let id = ControlID.worktree(created.id)

    let removal = Task {
      await harness.model.answer(
        .removeWorktree(
          WorktreeRemovalOrder(
            worktreeID: id,
            deletesBranch: false,
            forcesBranchDeletion: false,
            force: false,
          )
        )
      )
    }
    try await waitUntil(
      { harness.model.worktreeOperations[created.id]?.stage == .preDeleteHook },
      seconds: 15,
    )
    let other = PresentedError(title: "Elsewhere", message: "Not the removal's")
    harness.model.presentedError = other
    FileManager.default.createFile(atPath: gate.path, contents: nil)
    let reply = await removal.value

    guard case .removalVetoed? = reply.refusal else {
      Issue.record("not the veto: \(reply)")
      return
    }
    #expect(harness.model.presentedError?.id == other.id)
  }
}
