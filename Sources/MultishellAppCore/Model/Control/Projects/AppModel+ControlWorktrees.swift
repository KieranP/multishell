import Foundation
import MultishellCore
import MultishellGitKit

extension AppModel {
  func replyToListWorktrees(of id: String?) -> ControlReply {
    var worktrees = workspace.worktrees
    if let id {
      guard let project = project(withControlID: id) else { return .refused(.noProject(id: id)) }
      worktrees = workspace.worktrees(of: project.id)
    }
    let sessions = sessionIDsByWorktree
    return .json(worktrees.map { worktreeEntry($0, sessions: sessions) })
  }

  /// The menu's Rename or Use Branch Name, without the field.
  func replyToRenameWorktree(_ id: String, to name: String?) -> ControlReply {
    guard let worktree = worktree(withControlID: id) else { return .refused(.noWorktree(id: id)) }
    renameWorktree(worktree.id, to: name)
    return .done
  }

  func worktreeEntry(
    _ worktree: Worktree,
    sessions: SessionIDsByWorktree,
  ) -> WorktreeEntry {
    WorktreeEntry(
      id: ControlID.worktree(worktree.id),
      project: ControlID.project(worktree.projectID),
      name: displayName(of: worktree),
      path: worktree.id,
      branch: worktree.branch,
      isPrimary: worktree.isPrimary,
      isInView: isInView(worktree),
      isBusy: isBusy(worktree.id),
      state: state(ofWorktree: worktree.id, sessions: sessions),
      tabCount: workspace.workspaceTabCount(in: worktree.id),
    )
  }

  /// As the sheet makes one. An agent or a task names the first tab;
  /// neither leaves it to the create settings.
  func replyToNewWorktree(_ order: NewWorktreeOrder) async -> ControlReply {
    let project: Project
    switch self.project(referencedBy: order.project) {
    case .failure(let refusal): return .refused(refusal)
    case .success(let named): project = named
    }
    let branch = order.branch.trimmingCharacters(in: .whitespaces)
    // Judged with the prefix added, as the sheet judges it and git will see it.
    let qualified = WorktreeCoordinator.qualifiedBranchName(
      branch,
      createsBranch: order.createsBranch,
      settings: effectiveWorktreeSettings(for: project),
    )
    guard !order.createsBranch || GitBranchName.isValid(qualified) else {
      return .refused(.invalidBranchName(qualified))
    }
    let fallback = workspace.effectiveAgentID(for: effectiveProject(project))
    let firstTab: NewWorktreeFirstTab?
    switch agentToStart(order.agentID, task: order.task, otherwise: fallback) {
    case .failure(let refusal): return .refused(refusal)
    case .success(let agentID): firstTab = agentID.map { .agent($0, task: order.task ?? "") }
    }
    var startPoint: String?
    if order.createsBranch {
      startPoint = order.startPoint
      if startPoint == nil { startPoint = await suggestedBase(of: project) }
    }
    guard
      let created = await createWorktree(
        branch: branch,
        basedOn: startPoint,
        createsBranch: order.createsBranch,
        in: project,
        firstTab: firstTab,
        showsInSheet: false,
        selectsWorktree: order.selectsWorktree,
      )
    else { return .refused(.worktreeNotCreated) }
    return .json(["id": ControlID.worktree(created.id), "branch": created.name])
  }

  /// The row's Remove, without its dialog: the removal settings decide the
  /// Trash, and the branch goes only when asked.
  func replyToRemoveWorktree(_ order: WorktreeRemovalOrder) async -> ControlReply {
    let id = order.worktreeID
    if let refusal = refusalToRemove(order) { return refusal }
    // The row's dialog asks about these even with confirmation off.
    if let counted = worktree(withControlID: id), counted.isDetached, !order.force {
      let count = await coordinator?.git.commitsOnNoBranch(in: counted)
      // Gone, at work or updating while git counted, as the row's Remove re-reads.
      if let refusal = refusalToRemove(order) { return refusal }
      if count != 0 { return .refused(.commitsOnNoBranch(id: id, count: count)) }
    }
    guard let worktree = worktree(withControlID: id) else { return .refused(.noWorktree(id: id)) }
    let hasDeletableBranch = PendingWorktreeRemoval.hasDeletableBranch(
      worktree,
      defaultBranch: workspace.project(worktree.projectID).map(defaultBranchName(of:)),
    )
    let failure = await removeWorktree(
      worktree,
      deletesBranch: order.deletesBranch && hasDeletableBranch,
      forcesBranchDeletion: order.forcesBranchDeletion,
    )
    switch failure {
    case .alert(let title, let message, _, _):
      return .refused(.alert(title: title, message: message))

    case .vetoed(let message, _): return .refused(.removalVetoed(id: id, message: message))
    case .stopped, nil: break
    }
    guard workspace.worktree(worktree.id) == nil else {
      return .refused(.worktreeNotRemoved(id: id))
    }
    return .done
  }

  private func refusalToRemove(_ order: WorktreeRemovalOrder) -> ControlReply? {
    let id = order.worktreeID
    guard let worktree = worktree(withControlID: id) else { return .refused(.noWorktree(id: id)) }
    guard worktree.isRemovable else { return .refused(.worktreeNotRemovable(id: id)) }
    guard baseUpdateSteps[worktree.id] == nil else { return .refused(.updateUnderWay(id: id)) }
    guard canRemove(worktree) else { return .refused(.worktreeNotReady(id: id)) }
    let sessions = workspace.sessions(in: worktree.id).map(\.id)
    return refusesOverWorkingAgent(in: sessions, force: order.force) ? .refused(.agentWorking) : nil
  }

  /// The menu's Auto Rename, answered once it starts; `sidebar list` says
  /// while it runs and why it left the name, as the row does.
  func replyToAutoRenameWorktree(_ id: String) -> ControlReply {
    guard let worktree = worktree(withControlID: id) else { return .refused(.noWorktree(id: id)) }
    guard canAutoRename(worktree) else { return .refused(.autoRenameUnavailable(id: id)) }
    autoRename(worktree)
    return .done
  }

  /// Hide Worktree or Show Worktree; the main checkout's menu has neither.
  func replyToSetWorktreeHidden(_ id: String, hidden: Bool) -> ControlReply {
    guard let worktree = worktree(withControlID: id) else { return .refused(.noWorktree(id: id)) }
    guard worktree.isHideable else { return .refused(.worktreeNotHideable(id: id)) }
    setHidden(hidden, worktree: worktree)
    return .done
  }

  /// A click on the row.
  func replyToSelectWorktree(_ id: String) -> ControlReply {
    guard let worktree = worktree(withControlID: id) else { return .refused(.noWorktree(id: id)) }
    guard select(worktree) else { return .refused(.worktreeNotReady(id: id)) }
    return .done
  }
}
