import Foundation
import MultishellCore
import MultishellProcess

extension WorktreeCoordinator {
  /// The prefix names branches this app creates. An existing branch has its
  /// name already, and prefixing it would ask git for one that is not there.
  public static func qualifiedBranchName(
    _ raw: String,
    createsBranch: Bool,
    settings: WorktreeSettings,
  ) -> String {
    createsBranch
      ? settings.qualifiedBranch(raw) : raw.trimmingCharacters(in: .whitespaces)
  }

  /// Where `create` would put a worktree for this branch, so the sheet can
  /// show it first. `settings` is the project's effective value.
  public func plannedPath(
    forBranch rawBranch: String,
    in project: Project,
    settings: WorktreeSettings,
    createsBranch: Bool = true,
  ) -> URL {
    settings.worktreePath(
      forBranch: Self.qualifiedBranchName(
        rawBranch,
        createsBranch: createsBranch,
        settings: settings,
      ),
      in: project,
    )
  }

  /// The pre-create hook and `git worktree add`, `runPostCreateHook` being
  /// separate so a slow hook does not hold the sheet. See hooks.md.
  @discardableResult
  public func create(
    branch rawBranch: String,
    in project: Project,
    settings: WorktreeSettings,
    basedOn startPoint: String? = nil,
    createsBranch: Bool = true,
    tracksStartPoint: Bool = true,
    shellPath: String? = nil,
    timeout: Duration? = nil,
    stopper: ProcessStopper? = nil,
    onStep: (@Sendable (WorktreeCreationStep) -> Void)? = nil,
  ) async throws -> URL {
    let branch = Self.qualifiedBranchName(
      rawBranch,
      createsBranch: createsBranch,
      settings: settings,
    )
    try await refuseNameGitWouldReject(branch, createsBranch: createsBranch, in: project)
    // The one place the path is derived, so what the sheet showed and what
    // the model holds back from `git status` cannot part from what is made.
    let path = plannedPath(
      forBranch: rawBranch,
      in: project,
      settings: settings,
      createsBranch: createsBranch,
    )

    // No block yet, one being given when the refresh after the add lists it.
    try await WorktreeHooks.run(
      .preCreate,
      for: project,
      worktreePath: path,
      branch: branch,
      port: nil,
      shellPath: hookShellPath(shellPath),
      timeout: timeout,
      stopper: stopper,
      onWillRun: { onStep?(.preCreateHook) },
    )
    onStep?(.addingWorktree)
    let undo = await stoppedAddUndo(
      at: path,
      branch: branch,
      createsBranch: createsBranch,
      in: project,
    )
    do {
      try await git.add(
        branch: branch,
        at: path,
        basedOn: startPoint,
        createsBranch: createsBranch,
        tracksStartPoint: tracksStartPoint,
        in: project,
        stopper: stopper,
      )
      await git.settleIndex(of: path, stopper: stopper)
      // A Cancel during that wait comes after git finished; see worktrees/creating-and-removing.md.
      if stopper?.isStopRequested == true {
        throw ProcessFailure.unreportedByGit(
          ["worktree", "add"],
          message: "stopped while the new index settled",
          stopReason: .byUser,
        )
      }
    } catch {
      let isMade = await isMadeDespiteFailedAdd(
        undo,
        at: path,
        branch: branch,
        in: project,
        stopper: stopper,
      )
      if !isMade { throw error }
    }
    return path
  }

  /// Takes back what a stopped or refused add left; true where the add made
  /// this worktree before it failed.
  private func isMadeDespiteFailedAdd(
    _ undo: StoppedAddUndo,
    at path: URL,
    branch: String,
    in project: Project,
    stopper: ProcessStopper?,
  ) async -> Bool {
    if stopper?.isStopRequested == true {
      await undoStoppedAdd(undo, in: project)
    } else if undo.worktreeIsNew,
      await git.listsWorktree(at: path, in: project, onBranch: branch) == true
    {
      // git exits with a failing `post-checkout` hook's status once the worktree is made;
      // on another branch it is a concurrent create's, which beat this one to the path.
      await git.settleIndex(of: path, stopper: stopper)
      return true
    } else if let newBranch = undo.newBranch {
      // git makes the branch before it checks the path, and keeps it on refusing.
      await git.deleteBranchIfUnlisted(newBranch, in: project)
    }
    return false
  }

  /// Before the hook, for an existing branch too: git rejects the name at the
  /// end of it, and the hook's work is done by then.
  private func refuseNameGitWouldReject(
    _ branch: String,
    createsBranch: Bool,
    in project: Project,
  ) async throws {
    guard GitBranchName.isValid(branch) else { throw InvalidBranchName(branch) }
    if createsBranch, let existing = await git.branchBlocking(branch, in: project) {
      throw BranchNameTaken(branch: branch, existing: existing)
    }
  }

  /// The other half of a create. Returns at once when the hook is blank.
  public func runPostCreateHook(
    for project: Project,
    worktreePath: URL,
    branch: String,
    port: Int?,
    shellPath: String? = nil,
    timeout: Duration? = nil,
    stopper: ProcessStopper? = nil,
  ) async throws {
    try await WorktreeHooks.run(
      .postCreate,
      for: project,
      worktreePath: worktreePath,
      branch: branch,
      port: port,
      shellPath: hookShellPath(shellPath),
      timeout: timeout,
      stopper: stopper,
    )
  }
}
