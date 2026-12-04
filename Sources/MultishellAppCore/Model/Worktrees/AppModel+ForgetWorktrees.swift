import MultishellCore
import MultishellGitKit
import MultishellServices

extension AppModel {
  /// The one place per-worktree runtime state is dropped, fed with what the
  /// store discarded. Paths are ids, so a worktree re-made there starts clean.
  func forgetWorktrees(_ ids: [Worktree.ID]) {
    guard !ids.isEmpty else { return }
    let gone = Set(ids)
    setIfChanged(\.statuses, statuses.filter { !gone.contains($0.key) })
    forgetMergeStates(ofWorktrees: gone)
    setIfChanged(\.lastCommitDates, lastCommitDates.filter { !gone.contains($0.key) })
    setIfChanged(\.autoRenames, autoRenames.filter { !gone.contains($0.key) })
    setIfChanged(\.baseUpdateSteps, baseUpdateSteps.filter { !gone.contains($0.key) })
    oneShotRunner.stop(gone)
    setIfChanged(\.scannedBranchTips, scannedBranchTips.filter { !gone.contains($0.key) })
    forgetBranchServices(of: gone)
    forgetTextSearches(of: gone)
    setIfChanged(
      \.remoteState.publishingWorktrees,
      remoteState.publishingWorktrees.subtracting(gone),
    )
    setIfChanged(\.remoteState.checks, remoteState.checks.filter { !gone.contains($0.key) })
    setIfChanged(\.remoteState.threads, remoteState.threads.filter { !gone.contains($0.key) })
    setIfChanged(
      \.remoteState.ciHistories,
      remoteState.ciHistories.filter { !gone.contains($0.key) },
    )
    remoteState.panelReadLog.forget { gone.contains($0.worktree) }
    pruneRunDetails()
    pathResolutions.forget(gone)
    removalRequests.forget(gone)
    // Their sessions went with them, so a worktree re-made at the path starts cold.
    warmWorktrees.subtract(gone)
    recentWorktreeIDs.removeAll(where: gone.contains)
    newWorktreeFirstTabs = newWorktreeFirstTabs.filter { !gone.contains($0.key) }
    statusReadLog.forget(gone)
    coordinator?.forgetStatusReads(of: ids)
    for id in ids {
      // A banner about a row no longer there has nothing left to select.
      withdrawNotification(about: .worktree(id))
      // A stage still running has no pane left to Cancel from, so it is ended
      // as that Cancel would end it; its task lets go of these as it returns.
      stageHandles.stopStage(of: id)
      worktreeOperations.clear(id)
      pendingStatusRefreshes[id]?.cancel()
      pendingStatusRefreshes[id] = nil
      ignoreVerdicts[id] = nil
      ignoreRuleChanges[id] = nil
      filesPanelStates[id] = nil
    }
    forgetReviewState(of: gone)
    forgetHandoffState(of: gone)
    forgetFileListings(where: gone.contains)
    panelFolderReads.cancel { gone.contains($0.worktreeID) }
    setIfChanged(\.submoduleReadings, submoduleReadings.filter { !gone.contains($0.key) })
    setIfChanged(\.ignoredFolderEntries, ignoredFolderEntries.filter { !gone.contains($0.key) })
    if let renaming = renamingWorktreeID, gone.contains(renaming) { renamingWorktreeID = nil }
    if let pending = pendingWorktreeRemoval, gone.contains(pending.worktree.id) {
      pendingWorktreeRemoval = nil
    }
    if let pending = pendingBranchPublish, gone.contains(pending.worktree.id) {
      pendingBranchPublish = nil
    }
    if let pending = pendingBaseUpdate, gone.contains(pending.worktree.id) {
      pendingBaseUpdate = nil
    }
    if let pending = pendingUpdateAbort, gone.contains(pending.worktree.id) {
      pendingUpdateAbort = nil
    }
  }
}
