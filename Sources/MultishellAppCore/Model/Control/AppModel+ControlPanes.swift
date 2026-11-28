import Foundation
import MultishellCore

extension AppModel {
  /// The split where its pane or tab is, without switching to it. The new pane
  /// takes the focus only in the tab in view, so a user coming back keeps theirs.
  func replyToSplitPane(_ order: SplitPaneOrder) -> ControlReply {
    let tab: TerminalTab
    switch tabToSplit(order) {
    case .success(let found): tab = found
    case .failure(let refusal): return .refused(refusal)
    }
    // A missing directory raises the alert this answers with.
    guard let worktree = workspace.worktree(tab.worktreeID), requireShellReady(worktree) else {
      return .refused(.worktreeNotReady(id: ControlID.worktree(tab.worktreeID)))
    }
    let launch: PaneLaunch
    switch paneLaunch(
      command: order.command,
      agentID: order.agentID,
      task: order.task,
      in: worktree,
    ) {
    case .success(let found): launch = found
    case .failure(let refusal): return .refused(refusal)
    }
    let isInView = tab.id == tabInView?.id
    let split = store.splitPane(
      order.paneID ?? tab.focusedSessionID,
      axis: order.axis,
      title: launch.title,
      command: launch.command,
      agentID: launch.agentID,
      takingFocus: isInView,
    )
    guard let split else { return .refused(.noTab(id: tab.id)) }
    if let task = launch.task { pendingAgentTasks[split.id] = task }
    warmWorktrees.insert(worktree.id)
    reconcileSessions(takingFocus: isInView)
    return .json(["pane": split.id])
  }

  /// The pane's tab, the one named, else the one in view.
  private func tabToSplit(_ order: SplitPaneOrder) -> Result<TerminalTab, ControlRefusal> {
    if let pane = order.paneID {
      return workspace.tab(owning: pane).map { .success($0) } ?? .failure(.noPane(id: pane))
    }
    guard let id = order.tabID else {
      if let shown = workspaceTabInView, let refusal = refusalToSplit(shown.id) {
        return .failure(refusal)
      }
      return tabInView.map { .success($0) } ?? .failure(.nothingInView)
    }
    if let refusal = refusalToSplit(id) { return .failure(refusal) }
    return workspace.tab(id).map { .success($0) } ?? .failure(.noTab(id: id))
  }

  func replyToSelectPane(_ id: TerminalSession.ID) -> ControlReply {
    guard let tab = workspace.tab(owning: id) else { return .refused(.noPane(id: id)) }
    let refusal = bringIntoView(tab.worktreeID) { store.focusSession(id) }
    if let refusal { return .refused(refusal) }
    return .done
  }

  func replyToClosePane(_ id: TerminalSession.ID, force: Bool) -> ControlReply {
    guard let tab = workspace.tab(owning: id) else { return .refused(.noPane(id: id)) }
    if refusesOverWorkingAgent(in: [id], force: force) { return .refused(.agentWorking) }
    closeWithoutAsking(.pane(id), takingFocus: isWorktreeInView(of: tab))
    return .done
  }

  /// Keystrokes, not a paste, so a shell runs the line where Return follows;
  /// the pane keeps whatever had the keyboard.
  func replyToTypeIntoPane(
    _ text: String,
    pressingReturn: Bool,
    into id: TerminalSession.ID,
  ) -> ControlReply {
    if let refusal = refusalToReachPane(id) { return .refused(refusal) }
    guard host.type(text, pressingReturn: pressingReturn, into: id) else {
      return .refused(.paneNotLive(id: id))
    }
    return .done
  }

  /// As a drop or Cmd+V puts it: bracketed for a program that asked, so a
  /// newline in it waits at a prompt rather than running the line.
  func replyToPasteIntoPane(_ text: String, into id: TerminalSession.ID) -> ControlReply {
    if let refusal = refusalToReachPane(id) { return .refused(refusal) }
    guard host.paste(text, into: id) else { return .refused(.paneNotLive(id: id)) }
    return .done
  }

  /// Pressed in the pane whether or not it has the keyboard, as `type` is.
  func replyToPressKeys(_ keys: [ControlKey], in id: TerminalSession.ID) -> ControlReply {
    if let refusal = refusalToReachPane(id) { return .refused(refusal) }
    if let unknown = keys.first(where: { !$0.isKnown }) {
      return .refused(.noKey(name: unknown.key))
    }
    guard host.press(keys, in: id) else { return .refused(.paneNotLive(id: id)) }
    return .done
  }

  /// The screen as the engine holds it, not as drawn: a pane out of view
  /// reads as well as one on screen.
  func replyToReadPane(_ id: TerminalSession.ID, includingScrollback: Bool) -> ControlReply {
    if let refusal = refusalToReachPane(id) { return .refused(refusal) }
    guard let text = host.text(of: id, includingScrollback: includingScrollback) else {
      return .refused(.paneNotLive(id: id))
    }
    return .output(text)
  }

  /// Through `receive`, as a hook's report goes, and answered with what the
  /// pane then shows, so a test sees the report land.
  func replyToReportPaneState(_ report: SessionStateReport) -> ControlReply {
    guard let id = report.sessionID else {
      return .refused(.invalidValue(key: "session", value: ""))
    }
    if let refusal = refusalToReachLivePane(id) { return .refused(refusal) }
    receive(report)
    return replyToDescribePane(id)
  }
}
