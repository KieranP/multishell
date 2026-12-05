import Foundation
import MultishellCore
import MultishellGitKit
import MultishellServices

extension AppModel {
  private static var concurrentBranchScans: Int { 4 }

  /// What the sidebar draws for one worktree. git's own proof stands; a merged
  /// pull request headed by the branch's tip is proof beside it; see services/branch-matching.md.
  func mergeState(of worktree: Worktree) -> WorktreeMergeState {
    let gitVerdict = mergeStates[worktree.id] ?? .unknown
    if gitVerdict.isCertain { return gitVerdict }
    // Named as git's evidence names it, `origin/main`, not the host's `main`.
    guard let pullRequest = landedPullRequest(of: worktree),
      let trunk = defaultBranchScans[worktree.projectID]?.branch
    else { return gitVerdict }
    return .merged(.pullRequest(number: pullRequest.number), into: trunk.shortName)
  }

  /// The shown pull request where it merged into the trunk: one merged into
  /// another branch, as a stacked one is, has not landed.
  func landedPullRequest(of worktree: Worktree) -> PullRequest? {
    guard let services = remoteState.worktrees[worktree.id],
      let pullRequest = services.pullRequest, pullRequest.state == .merged,
      pullRequest.headCommit == services.localTip,
      let trunk = defaultBranchScans[worktree.projectID]?.branch?.nameWithoutRemote,
      pullRequest.baseBranch == trunk,
      WorktreeMergeState.applies(to: worktree, defaultBranchName: trunk)
    else { return nil }
    return pullRequest
  }

  /// A burst of changes under a project's `.git` becomes one scan, once the
  /// burst settles; a change during that scan queues the next.
  func scheduleBranchScan(of id: Project.ID) {
    guard pendingBranchScans[id] == nil else { return }
    pendingBranchScans[id] = Task { @MainActor [weak self] in
      try? await Task.sleep(for: Self.changeSettleDelay)
      guard !Task.isCancelled, let self else { return }
      pendingBranchScans[id] = nil
      guard let project = workspace.project(id), !missingProjects.contains(id) else { return }
      await refreshBranchScan(of: project)
    }
  }

  /// Each branch's last commit, the default branch and whether each worktree's
  /// branch has landed, for every project at once.
  func refreshBranchScans() async {
    let projects = workspace.projects.filter { !missingProjects.contains($0.id) }
    mergeReadLog.beginRound()
    // A few at once: one git per project per tick, serially, was the tick's
    // longest wait at ten projects. Each writes only its own worktrees' ids.
    await projects.mapConcurrentlyUnordered(width: Self.concurrentBranchScans) { project in
      await self.refreshBranchScan(of: project, sharingRound: true)
    }
  }

  /// `sharingRound` inside the poll's round, whose projects share one budget.
  func refreshBranchScan(of project: Project, sharingRound: Bool = false) async {
    // Resolved here, not taken from the caller: one can hold its project
    // across an await, so its copy can predate a read of the file, or its removal.
    guard let coordinator, let project = workspace.project(project.id) else { return }
    let override = effectiveSettings(for: project).defaultBranch
    let scanNumber = remoteState.branchScansBegun[project.id, default: 0] + 1
    remoteState.branchScansBegun[project.id] = scanNumber
    let scan = await coordinator.scanBranches(of: project, defaultBranchOverride: override)
    // Gone, or renamed, while git ran.
    guard workspace.project(project.id) != nil else { return }
    // A ref read that failed is not a repository with no branches: the
    // badges and the commit dates stand until one answers.
    guard let scan else { return }
    // Before the base is resolved, and whether or not it can be: a
    // repository with no trunk still has branches to order.
    recordLastCommitDates(scan.lastCommitDates, of: project.id)
    // One begun before the override changed resolved the old one; the change's own scan
    // records the new base, and might land first.
    let isCurrentOverride = isDefaultBranchOverride(override, stillSetFor: project.id)
    if isCurrentOverride { recordDefaultBranch(scan.mergeInputs?.defaultBranch, of: project.id) }
    setIfChanged(
      \.detectedDefaultBranchNames[project.id],
      scan.detectedDefaultBranch?.nameWithoutRemote,
    )
    recordScannedBranchTips(scan.branchTips, of: project.id)
    guard isCurrentOverride else { return }
    // No branch to measure against: drop the badges, before any wait, rather
    // than leave them about a base that no longer applies.
    if scan.mergeInputs == nil { forgetMergeStates(ofProject: project.id) }
    await recordUpstreams(
      scan.upstreams,
      fallbacks: scan.fallbackUpstreams,
      branchTips: scan.branchTips,
      of: project,
      fromScan: scanNumber,
    )
    await readChangesPastHead(ofProject: project.id)
    guard let inputs = scan.mergeInputs, isDefaultBranchOverride(override, stillSetFor: project.id)
    else { return }

    let plan = planMergeReads(of: project.id, against: inputs)
    forgetMergeStates(ofWorktrees: plan.unbadgeable)
    // The rest keep their stale basis, so the next round asks them. A branch
    // checked out in two worktrees is asked about once.
    let admitted = mergeReadLog.admit(plan.toAsk.map(\.id), sharingRound: sharingRound)
    let asking = Set(plan.toAsk.filter { admitted.contains($0.id) }.map(\.branch))
    let fresh = await coordinator.readMerges(of: asking.sorted(), in: project, inputs: inputs)
    recordMergeReadings(
      fresh,
      verdictBases: plan.verdictBases,
      of: project.id,
      fromScan: scanNumber,
    )
  }

  /// What each of the project's worktrees would be checked against, which of
  /// those have moved since their answer, and which can carry no badge.
  private func planMergeReads(of id: Project.ID, against inputs: MergeInputs) -> MergeReadPlan {
    var plan = MergeReadPlan()
    for worktree in workspace.worktrees(of: id) {
      // A stage keeps what it earned and is asked nothing; a claimed path
      // forgets, the last checkout there being gone. See worktrees/creating-and-removing.md.
      if worktreeOperations.isRunning(worktree.id) { continue }
      guard !pathClaims.isClaimed(worktree.id), !worktree.isInitializing,
        WorktreeMergeState.applies(
          to: worktree,
          defaultBranchName: inputs.defaultBranch.nameWithoutRemote,
        ),
        let branch = worktree.branch, let tip = inputs.tip(of: branch)
      else {
        plan.unbadgeable.append(worktree.id)
        continue
      }
      let basis = MergeVerdictBasis(
        defaultBranchName: inputs.defaultBranch.shortName,
        defaultBranchTip: inputs.defaultBranch.tip,
        branch: branch,
        branchTip: tip,
        upstreamIsGone: inputs.upstreamIsGone(branch),
      )
      plan.verdictBases[worktree.id] = basis
      // Nothing has moved since the answer we have, so nothing to ask.
      guard mergeVerdictBases[worktree.id] != basis || mergeStates[worktree.id] == nil else {
        continue
      }
      plan.toAsk.append((worktree.id, branch))
    }
    return plan
  }

  /// The worktrees may have changed under the git calls; only what is still
  /// there and still on the branch it was checked on is kept, from the newest scan.
  private func recordMergeReadings(
    _ fresh: [String: MergeReading],
    verdictBases: [Worktree.ID: MergeVerdictBasis],
    of id: Project.ID,
    fromScan scanNumber: Int,
  ) {
    // Its reads name the trunk, not its tip, so one ending after a newer scan's
    // reads a trunk its earlier reads did not, and its verdict mixes the two.
    let isNewestScan = remoteState.branchScansBegun[id] == scanNumber
    for worktree in workspace.worktrees(of: id) {
      guard let basis = verdictBases[worktree.id], basis.branch == worktree.branch,
        let reading = fresh[basis.branch], !isBeingWritten(worktree)
      else { continue }
      // A failed read is logged too, or it stays unread and is let in every round.
      mergeReadLog.remember([worktree.id: reading.duration])
      // Only an answer settles it: stamping the basis for a failed read
      // pins the old verdict to the new tip for good.
      guard let state = reading.state, isNewestScan else { continue }
      setIfChanged(\.mergeStates[worktree.id], state)
      mergeVerdictBases[worktree.id] = basis
    }
  }

  private func recordDefaultBranch(_ defaultBranch: DefaultBranch?, of id: Project.ID) {
    let scan = defaultBranch.map(DefaultBranchScan.found) ?? .absent
    let previous = defaultBranchScans[id]
    guard previous != scan else { return }
    defaultBranchScans[id] = scan
    // From no answer to no base, the tabs count from `HEAD` before and after.
    guard previous?.branch != scan.branch else { return }
    noteDefaultBranchMoved(from: previous?.branch, to: scan.branch, ofProject: id)
    // A tip moving is a ref write, which already reads the rows it may change.
    guard previous?.branch?.shortName != scan.branch?.shortName else { return }
    scheduleStatusRefreshesCountingAhead(
      past: [previous?.branch, scan.branch].compactMap(\.self),
      inProject: id,
    )
  }

  /// A scan's upstreams, unless a newer scan began while its reflog reads ran.
  private func recordUpstreams(
    _ upstreams: [String: BranchUpstream],
    fallbacks: [String: BranchUpstream?],
    branchTips: [String: String],
    of project: Project,
    fromScan scanNumber: Int,
  ) async {
    let published = await upstreamsPublishedByTheirBranches(
      upstreams,
      fallbacks: fallbacks,
      branchTips: branchTips,
      of: project,
    )
    let ownUpstreams = await upstreamsOfTheirOwn(published, of: project)
    guard remoteState.branchScansBegun[project.id] == scanNumber else { return }
    recordBranchUpstreams(ownUpstreams, of: project.id)
  }

  private func isDefaultBranchOverride(_ override: String?, stillSetFor id: Project.ID) -> Bool {
    workspace.project(id).map { effectiveSettings(for: $0).defaultBranch == override } ?? false
  }

  /// What Auto Rename's menu item and the rows' local tip read, the scan seeing a
  /// commit as its ref moves where a worktree's listed `HEAD` waits for the next listing.
  private func recordScannedBranchTips(_ tips: [String: String], of id: Project.ID) {
    var fresh = scannedBranchTips
    for worktree in workspace.worktrees(of: id) {
      fresh[worktree.id] = worktree.branch.flatMap { tips[$0] }
    }
    setIfChanged(\.scannedBranchTips, fresh)
  }

  /// The scan answers by branch, the sidebar asks by worktree.
  private func recordLastCommitDates(_ dates: [String: Date], of id: Project.ID) {
    var fresh = lastCommitDates
    for worktree in workspace.worktrees(of: id) {
      fresh[worktree.id] = worktree.branch.flatMap { dates[$0] }
    }
    setIfChanged(\.lastCommitDates, fresh)
  }

  func forgetMergeStates(ofWorktrees ids: some Sequence<Worktree.ID>) {
    let gone = Set(ids)
    setIfChanged(\.mergeStates, mergeStates.filter { !gone.contains($0.key) })
    mergeVerdictBases = mergeVerdictBases.filter { !gone.contains($0.key) }
    mergeReadLog.forget(gone)
  }

  /// Where a project's default branch has gone: its badges are about a base
  /// that no longer applies. A removed project goes through `forgetWorktrees`.
  func forgetMergeStates(ofProject id: Project.ID) {
    forgetMergeStates(ofWorktrees: workspace.worktrees(of: id).map(\.id))
  }
}
