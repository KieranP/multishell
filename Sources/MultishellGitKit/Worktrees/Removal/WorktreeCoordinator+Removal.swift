import Foundation
import MultishellCore
import MultishellProcess

extension WorktreeCoordinator {
  /// Pre-delete hook, the directory to `trash`, the record forgotten, post-delete
  /// hook, the branch last, with `-D` while it is still at `forcedTip`.
  public func remove(
    _ worktree: Worktree,
    in project: Project,
    trash: @Sendable (URL) async throws -> Void,
    port: Int?,
    deletesBranch: Bool = false,
    forcesBranchDeletion: Bool = false,
    forcesBranchDeletionAtTip forcedTip: String? = nil,
    shellPath: String? = nil,
    timeout: Duration? = nil,
    stopper: ProcessStopper? = nil,
    onStep: (@Sendable (WorktreeRemovalStep) -> Void)? = nil,
  ) async throws {
    // The main worktree is the repository, `.git` and all, and the trash
    // step would bin it. Nothing below this guard checks.
    guard worktree.isRemovable else {
      throw WorktreeNotRemovable(checkout: worktree.folder)
    }
    let checkout = worktree.folder
    let directoryExists = await runOnDispatch {
      FileManager.default.fileExists(atPath: checkout.path)
    }
    // Whatever took a stale record's path since is not ours: not trashed,
    // and no hook runs, each being handed that path; see worktrees/creating-and-removing.md.
    if directoryExists, try await !git.isCheckout(of: worktree, in: project) {
      onStep?(.removingWorktree)
      try await git.removeStaleRecord(worktree, in: project)
    } else {
      try await removeCheckout(
        worktree,
        directoryExists: directoryExists,
        in: project,
        trash: trash,
        port: port,
        shellPath: shellPath,
        timeout: timeout,
        stopper: stopper,
        onStep: onStep,
      )
    }
    if deletesBranch, let branch = worktree.branch, await mayDeleteBranch(branch, in: project) {
      onStep?(.deletingBranch)
      if forcesBranchDeletion {
        try await deleteBranch(branch, in: project, force: true)
      } else {
        // The tip is read once the checkout is gone, so no commit can land after it.
        try await deleteBranch(branch, in: project, forcingAtTip: forcedTip)
      }
    }
  }

  /// A bare clone's HEAD names a branch no checkout holds, and `branch -d` measures
  /// merged against HEAD, so it would take that branch; a failed read keeps it too.
  private func mayDeleteBranch(_ branch: String, in project: Project) async -> Bool {
    do {
      return try await git.headRef(project) != RefName.local(branch)
    } catch {
      return false
    }
  }

  private func removeCheckout(
    _ worktree: Worktree,
    directoryExists: Bool,
    in project: Project,
    trash: @Sendable (URL) async throws -> Void,
    port: Int?,
    shellPath: String?,
    timeout: Duration?,
    stopper: ProcessStopper?,
    onStep: (@Sendable (WorktreeRemovalStep) -> Void)?,
  ) async throws {
    let checkout = worktree.folder
    if directoryExists { try await refuseIfHoldingOtherWork(worktree, in: project) }
    let branchOrHead = worktree.branch ?? worktree.head
    try await WorktreeHooks.run(
      .preDelete,
      for: project,
      worktreePath: checkout,
      branch: branchOrHead,
      port: port,
      shellPath: hookShellPath(shellPath),
      timeout: timeout,
      stopper: stopper,
      onWillRun: { onStep?(.preDeleteHook) },
    )
    onStep?(.removingWorktree)
    // A Cancel while the hook's pipes outlived its shell finds no child to stop;
    // the Trash cannot be undone, so it stops here, not at the post-delete hook.
    if stopper?.isStopRequested == true, WorktreeHooks.hasScript(.preDelete, in: project.settings) {
      throw HookFailure(
        stage: .preDelete,
        underlying: ProcessFailure(
          executable: hookShellPath(shellPath),
          arguments: [],
          status: 0,
          message: "stopped as the hook ended",
          stopReason: .byUser,
        ),
      )
    }
    // Read again: a volume remounted during the hook brings the checkout back.
    if await runOnDispatch({ FileManager.default.fileExists(atPath: checkout.path) }) {
      // Back during the hook, so judged as one present at the start: neither check ran.
      if !directoryExists {
        guard try await git.isCheckout(of: worktree, in: project) else {
          try await git.removeStaleRecord(worktree, in: project)
          return
        }
        try await refuseIfHoldingOtherWork(worktree, in: project)
      }
      do {
        try await trash(checkout)
      } catch {
        throw TrashFailure(checkout: checkout, underlying: error)
      }
      // `removeRecord` would unlink a directory still here; only the Trash may take it.
      guard await !runOnDispatch({ FileManager.default.fileExists(atPath: checkout.path) }) else {
        throw TrashFailure(checkout: checkout, underlying: TrashTookNothing())
      }
    }
    try await git.removeRecord(of: worktree, in: project)
    try await WorktreeHooks.run(
      .postDelete,
      for: project,
      worktreePath: checkout,
      branch: branchOrHead,
      port: port,
      shellPath: hookShellPath(shellPath),
      timeout: timeout,
      stopper: stopper,
      onWillRun: { onStep?(.postDeleteHook) },
    )
  }

  private func refuseIfHoldingOtherWork(_ worktree: Worktree, in project: Project) async throws {
    if let work = try await git.workHeld(by: worktree, in: project) {
      throw WorktreeHoldsOtherWork(checkout: worktree.folder, work: work)
    }
  }
}
