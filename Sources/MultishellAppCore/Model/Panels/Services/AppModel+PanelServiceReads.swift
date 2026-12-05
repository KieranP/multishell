import Foundation
import MultishellCore
import MultishellGitKit
import MultishellServices

extension AppModel {
  /// How many of a branch's runs the CI page lists.
  private static var ciHistoryLength: Int { 10 }

  /// A page whose host or provider is turned off or gone keeps nothing it read,
  /// so its return does not draw the old checks or runs as current.
  func forgetPanelReadsWithoutAService(ofProjects ids: [Project.ID]) {
    let projects = ids.compactMap { workspace.project($0) }
    func worktrees(where lacks: (Project) -> Bool) -> Set<Worktree.ID> {
      Set(projects.filter(lacks).flatMap { workspace.worktrees(of: $0.id).map(\.id) })
    }
    let withoutHost = worktrees { pullRequestHost(for: $0) == nil }
    let withoutProvider = worktrees { ciProvider(for: $0) == nil }
    if !withoutHost.isEmpty {
      setIfChanged(
        \.remoteState.checks,
        remoteState.checks.filter { !withoutHost.contains($0.key) },
      )
      setIfChanged(
        \.remoteState.threads,
        remoteState.threads.filter { !withoutHost.contains($0.key) },
      )
      setIfChanged(
        \.remoteState.pendingMerges,
        remoteState.pendingMerges.filter { !withoutHost.contains($0.key) },
      )
      setIfChanged(
        \.remoteState.autoMergeCancellations,
        remoteState.autoMergeCancellations.filter { !withoutHost.contains($0.key) },
      )
    }
    if !withoutProvider.isEmpty {
      setIfChanged(
        \.remoteState.ciHistories,
        remoteState.ciHistories.filter { !withoutProvider.contains($0.key) },
      )
    }
    pruneRunDetails()
  }

  /// The panel's worktree, read at its interval while the page shows it, and
  /// at once where what it was read for has moved: a push, a new run.
  func pollPanelServices() async {
    guard isFilesPanelOnScreen, let worktree = filesPanelWorktree else { return }
    await readPanelServicesIfDue(of: worktree)
  }

  /// Arrowing through rows reads only the one the selection rests on.
  func schedulePanelServicesRead(of id: Worktree.ID) {
    remoteState.pendingPanelRead?.cancel()
    remoteState.pendingPanelRead = Task { @MainActor [weak self] in
      try? await Task.sleep(for: Self.changeSettleDelay)
      guard !Task.isCancelled, let self else { return }
      remoteState.pendingPanelRead = nil
      pruneRunDetails()
      prunePanelThreads()
      guard let worktree = workspace.worktree(id) else { return }
      await readPanelServicesIfDue(of: worktree)
    }
  }

  /// A turn of the page or a selection reads only what is due, and only while
  /// frontmost, as the poll does: arrowing through rows would ask each.
  func readPanelServicesIfDue(of worktree: Worktree) async {
    guard shownFilesPanelMode.isServicePage, platform.isActive else { return }
    let interval =
      panelHasSomethingUnderWay(worktree)
      ? ServiceReadInterval.underWay : ServiceReadInterval.poll
    let read = PanelRead(worktree: worktree.id, page: shownFilesPanelMode)
    let isDue = remoteState.panelReadLog.isDue(read, at: .now, interval: interval)
    guard isDue || panelReadingIsStale(worktree) else { return }
    await readPanelServices(of: worktree.id)
  }

  /// The page's checks or runs, one read at a time per worktree and page; `false`
  /// where one under way took it, or a tool change dropped it and left the page due.
  @discardableResult
  func readPanelServices(of id: Worktree.ID) async -> Bool {
    let page = shownFilesPanelMode
    let read = PanelRead(worktree: id, page: page)
    guard let worktree = workspace.worktree(id), remoteState.panelReadLog.begin(read, at: .now)
    else { return false }
    defer { remoteState.panelReadLog.finish(read) }
    pruneRunDetails()
    let changesBefore = remoteState.integrationChanges[worktree.projectID]
    switch page {
    case .pullRequest:
      async let checks: Void = readChecks(of: worktree)
      async let threads: Void = readThreads(of: worktree)
      _ = await (checks, threads)

    case .ciRuns: await readCIHistory(of: worktree)
    case .files, .changes, .review, .search: break
    }
    guard remoteState.integrationChanges[worktree.projectID] == changesBefore else {
      remoteState.panelReadLog.markDue(read)
      return false
    }
    if let servicePage = ServicePage(page) {
      pruneHandoffChoices(of: worktree, after: servicePage)
    }
    return true
  }

  private func readChecks(of worktree: Worktree) async {
    guard let project = workspace.project(worktree.projectID),
      let (integration, host) = pullRequestHost(for: project),
      let pullRequest = services(of: worktree).shownPullRequest
    else {
      setIfChanged(\.remoteState.checks[worktree.id], nil)
      reconcileMerges(of: [worktree.id])
      return
    }
    var reading =
      remoteState.checks[worktree.id].flatMap { reading in
        reading.pullRequestNumber == pullRequest.number ? reading : nil
      }
      ?? PullRequestChecks(
        pullRequestNumber: pullRequest.number,
        headCommit: pullRequest.headCommit,
        checks: nil,
      )
    let changesBefore = remoteState.integrationChanges[project.id]
    // A merged or closed one's checks no longer change once read at its head
    // with none still running, as one merged past the checks may leave them.
    if pullRequest.state.isSettled, reading.headCommit == pullRequest.headCommit,
      reading.failure == nil, let checks = reading.checks,
      !checks.contains(where: \.status.isUnderWay)
    {
      return
    }
    // A failed read after a push must not leave the old head's checks standing.
    if reading.headCommit != pullRequest.headCommit { reading.checks = nil }
    reading.headCommit = pullRequest.headCommit
    var headMovedPastTheList = false
    do {
      let checks = try await host.checks(of: pullRequest, in: worktree.folder)
      // `gh pr checks` reads whatever the pull request heads now, which a push since
      // the list read moved: those checks are the new head's, not the listed one's.
      let head = try await host.headCommit(of: pullRequest, in: worktree.folder)
      headMovedPastTheList = head != pullRequest.headCommit
      reading.checks = headMovedPastTheList ? nil : checks
      reading.failure = nil
    } catch {
      reading.failure = ServiceReadFailure(error)
    }
    // Gone, or its host turned off or replaced, while `gh` ran: nothing asks for it now.
    guard workspace.worktree(worktree.id) != nil,
      pullRequestHost(for: project)?.0 == integration,
      remoteState.integrationChanges[project.id] == changesBefore
    else { return }
    setIfChanged(\.remoteState.checks[worktree.id], reading)
    reconcileMerges(of: [worktree.id])
    if headMovedPastTheList { Task { await refreshServices(ofProject: project.id) } }
  }

  /// Thread text is kept for the panel's worktree alone, whatever page it shows.
  private func prunePanelThreads() {
    let panel = filesPanelWorktree?.id
    setIfChanged(\.remoteState.threads, remoteState.threads.filter { $0.key == panel })
  }

  /// An open pull request's unresolved threads; a settled one lists none, and
  /// other worktrees' are dropped, thread text being kept for the panel's alone.
  private func readThreads(of worktree: Worktree) async {
    prunePanelThreads()
    guard let project = workspace.project(worktree.projectID),
      let (integration, host) = pullRequestHost(for: project),
      let pullRequest = services(of: worktree).shownPullRequest,
      !pullRequest.state.isSettled
    else {
      setIfChanged(\.remoteState.threads[worktree.id], nil)
      return
    }
    var reading =
      remoteState.threads[worktree.id].flatMap { reading in
        reading.pullRequestNumber == pullRequest.number ? reading : nil
      } ?? PullRequestThreads(pullRequestNumber: pullRequest.number)
    let changesBefore = remoteState.integrationChanges[project.id]
    do {
      reading.threads = try await host.unresolvedThreads(of: pullRequest, in: worktree.folder)
      reading.failure = nil
    } catch {
      reading.failure = ServiceReadFailure(error)
    }
    // Thread text is kept for the panel's worktree alone, which may have moved on.
    guard workspace.worktree(worktree.id) != nil, filesPanelWorktree?.id == worktree.id,
      pullRequestHost(for: project)?.0 == integration,
      remoteState.integrationChanges[project.id] == changesBefore
    else { return }
    setIfChanged(\.remoteState.threads[worktree.id], reading)
  }

  private func readCIHistory(of worktree: Worktree) async {
    // Taken before any await, the provider chosen below among them.
    let changesBefore = remoteState.integrationChanges[worktree.projectID]
    guard let project = workspace.project(worktree.projectID),
      let (integration, provider) = ciProvider(for: project),
      let upstream = remoteState.upstreams[worktree.id],
      await providerRunsThere(provider, project: project)
    else {
      setIfChanged(\.remoteState.ciHistories[worktree.id], nil)
      return
    }
    var history =
      remoteState.ciHistories[worktree.id].flatMap { $0.branch == upstream.branch ? $0 : nil }
      ?? CIRunHistory(branch: upstream.branch, runs: [])
    history.askedForRun = services(of: worktree).ciRun?.id
    do {
      // None are kept before the project's first read; an empty list lets any repository's in.
      var remotes = remoteState.ciRuns[project.id]?.remotes
      if remotes == nil { remotes = await coordinator?.git.remotes(project) }
      history.runs = try await provider.runs(
        onBranch: upstream.branch,
        limit: Self.ciHistoryLength,
        in: project.folder,
      )
      .filter { run in
        WorktreeServices.ran(
          run,
          inRepositoryOf: upstream,
          remotes: remotes ?? [],
          currentRepositories: remoteState.pullRequests[project.id]?.currentRepositories ?? [:],
        )
      }
      forgetDetailsOfRerunRuns(history.runs)
      history.failure = nil
    } catch {
      history.failure = ServiceReadFailure(error)
    }
    guard workspace.worktree(worktree.id) != nil, ciProvider(for: project)?.0 == integration,
      remoteState.integrationChanges[project.id] == changesBefore
    else { return }
    setIfChanged(\.remoteState.ciHistories[worktree.id], history)
    guard let newest = history.runs.first else { return }
    await readCIRunDetails(of: newest, in: project)
  }

  /// Before the project's first read, the page's own due read asks once.
  private func expectsCIHistory(_ worktree: Worktree) -> Bool {
    guard let reading = remoteState.ciRuns[worktree.projectID] else { return false }
    return remoteState.upstreams[worktree.id] != nil && reading.isConfigured
      && reading.failure != .notHosted
  }

  /// As the project's read found, or the disk before it reads: CI is asked only
  /// where the configuration file is, and not where the provider disowns it.
  private func providerRunsThere(_ provider: any CIProvider, project: Project) async -> Bool {
    guard let reading = remoteState.ciRuns[project.id] else {
      return await isConfigured(provider, in: project)
    }
    return reading.isConfigured && reading.failure != .notHosted
  }

  /// Read before its interval where it is about a head or run no longer shown.
  func panelReadingIsStale(_ worktree: Worktree) -> Bool {
    let services = services(of: worktree)
    switch shownFilesPanelMode {
    case .pullRequest:
      // Another pull request on the same head has checks of its own; another
      // worktree's read dropped this one's threads.
      let checks = remoteState.checks[worktree.id]
      return services.shownPullRequest?.headCommit != checks?.headCommit
        || services.shownPullRequest?.number != checks?.pullRequestNumber
        || lacksThreads(services.shownPullRequest, of: worktree)

    case .ciRuns:
      // A history of the branch it followed before is no history at all, where
      // one is to be had: none for an unpushed branch or a provider not there.
      guard let history = ciHistory(of: worktree) else { return expectsCIHistory(worktree) }
      return services.ciRun.map { run in run.id != history.askedForRun } ?? false

    case .files, .changes, .review, .search:
      return false
    }
  }

  /// An open pull request whose threads were never read, or were dropped.
  private func lacksThreads(_ pullRequest: PullRequest?, of worktree: Worktree) -> Bool {
    guard let pullRequest, !pullRequest.state.isSettled else { return false }
    return remoteState.threads[worktree.id]?.pullRequestNumber != pullRequest.number
  }

  private func panelHasSomethingUnderWay(_ worktree: Worktree) -> Bool {
    switch shownFilesPanelMode {
    case .pullRequest:
      mayHaveChecksUnderWay(in: worktree)

    case .ciRuns:
      ciHistory(of: worktree)?.runs.first?.isUnderWay == true

    case .files, .changes, .review, .search:
      false
    }
  }

  /// Read straight after a push, gh lists no required check until GitHub makes
  /// the runs, while their required rule already holds the merge blocked.
  private func mayHaveChecksUnderWay(in worktree: Worktree) -> Bool {
    guard let checks = remoteState.checks[worktree.id]?.checks else { return false }
    if checks.contains(where: \.status.isUnderWay) { return true }
    guard let pullRequest = services(of: worktree).shownPullRequest else { return false }
    return mergeReadiness(of: pullRequest, in: worktree).blockers == [.blockedByRules]
  }
}
