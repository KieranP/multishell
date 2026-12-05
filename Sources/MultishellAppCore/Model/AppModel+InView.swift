import MultishellCore

extension AppModel {
  /// The worktree whose terminals are in view: the selected one unless a cover
  /// hides them. Keys and menus ask the Drawn ones below, which an operation hides.
  var worktreeInView: Worktree? {
    detailCover == nil ? workspace.selectedWorktree : nil
  }

  /// `worktreeInView`'s id, for asking without a lookup.
  var worktreeIDInView: Worktree.ID? {
    detailCover == nil ? workspace.selectedWorktreeID : nil
  }

  /// The focused group's terminal tab in `worktreeInView`, which find and seen
  /// act on; `nil` where that group shows a file or All changes tab.
  var tabInView: TerminalTab? {
    worktreeInView.flatMap { workspace.activeTab(in: $0.id) }
  }

  /// The focused group's tab of any kind, which closing and cycling act on.
  var workspaceTabInView: WorkspaceTab? {
    worktreeInView.flatMap { workspace.activeWorkspaceTab(in: $0.id) }
  }

  /// `worktreeIDInView` where its tabs are drawn: a create's or removal's pane
  /// takes their place, failed ones until dismissed.
  var worktreeIDWithTabsDrawn: Worktree.ID? {
    guard let worktree = worktreeIDInView, worktreeOperations[worktree] == nil else { return nil }
    return worktree
  }

  /// `workspaceTabInView` where its tabs are drawn: closing under a create's or
  /// removal's pane ended a shell nobody could see.
  var workspaceTabDrawn: WorkspaceTab? {
    worktreeIDWithTabsDrawn == nil ? nil : workspaceTabInView
  }

  /// `tabInView` where its tabs are drawn, as `workspaceTabDrawn` is.
  var tabDrawn: TerminalTab? {
    worktreeIDWithTabsDrawn == nil ? nil : tabInView
  }

  /// The app in front with its window shown: a minimized window is not
  /// looked at, though the app keeps the menu bar.
  var isWorkspaceWindowLookedAt: Bool {
    platform.isActive && platform.isWorkspaceWindowVisible
  }

  /// Its tabs drawn and looked at, which is when a banner about it is not
  /// needed. Gated as `isPaneInView` is.
  func isWorktreeOnScreen(_ id: Worktree.ID) -> Bool {
    worktreeIDWithTabsDrawn == id && isWorkspaceWindowLookedAt
  }

  /// The active tab's focused pane, with nothing covering it. One per window,
  /// not per group: a surface reports focus back, so two would trade it.
  public func isFocusedPane(_ id: TerminalSession.ID) -> Bool {
    tabInView?.focusedSessionID == id
  }

  /// The pane is in view: its worktree selected and its tab shown, asked
  /// of every group. What holds a banner back, saying nothing about focus.
  func isPaneInView(_ id: TerminalSession.ID) -> Bool {
    // A cover or an operation's pane fills the detail area, so no pane is in
    // view behind it, and a board card would reach Idle never having been Done.
    guard let worktree = worktreeIDWithTabsDrawn else { return false }
    return workspace.shownTabs(in: worktree).contains { $0.root.contains(id) }
  }

  /// Whether the detail area is this worktree's, which its sidebar row
  /// follows: selected, and not covered.
  public func isInView(_ worktree: Worktree) -> Bool {
    worktreeIDInView == worktree.id
  }

  /// A tab of any kind in front of its group, in the worktree in view: a file or
  /// All changes tab reads its rows only then.
  func isTabShown(_ id: WorkspaceTab.ID) -> Bool {
    guard let tab = workspace.workspaceTab(id), tab.worktreeID == worktreeIDInView else {
      return false
    }
    return workspace.group(tab.groupID)?.shownTabID == id
  }

  func isWorktreeInView(of tab: TerminalTab) -> Bool {
    worktreeIDInView == tab.worktreeID
  }
}
