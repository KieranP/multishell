import MultishellCore

extension AppModel {
  /// Cmd+T: the preferred agent where auto-start is on, else a plain shell, in
  /// the focused group.
  public func newTab() {
    guard let worktree = requireWorktreeForShell() else { return }
    addDefaultTab(in: worktree, for: .byUser)
    reconcileSessions(takingFocus: true)
  }

  /// New Shell Tab (Cmd+Shift+T by default): always a plain shell, so one stays
  /// reachable when every New Tab starts an agent. A strip's menu names its group.
  public func newShellTab(in group: TabGroup.ID? = nil) {
    guard let worktree = requireWorktreeForShell() else { return }
    store.openTab(in: worktree.id, group: group)
    reconcileSessions(takingFocus: true)
  }

  /// Cmd+Option+T: a tab running the preferred agent. The store records the
  /// agent id; the command line is built when the shell starts.
  public func newAgentTab() {
    guard let worktree = requireWorktreeForShell() else { return }
    guard let agentID = effectiveAgentID(for: worktree) else {
      presentedError = .noAgentChosen
      return
    }
    openAgentTab(agentID, in: worktree, group: nil)
  }

  /// A strip's New Tab menu, which names the agent, so what the project
  /// prefers does not come into it.
  public func newAgentTab(_ agentID: String, in group: TabGroup.ID? = nil) {
    guard let worktree = requireWorktreeForShell() else { return }
    openAgentTab(agentID, in: worktree, group: group)
  }

  private func openAgentTab(_ agentID: String, in worktree: Worktree, group: TabGroup.ID?) {
    addAgentTab(agentID, in: worktree, group: group)
    reconcileSessions(takingFocus: true)
  }

  /// The store's half alone, for a caller that reconciles later. The task
  /// waits for the tab's first launch.
  @discardableResult
  func addAgentTab(
    _ agentID: String,
    in worktree: Worktree,
    group: TabGroup.ID?,
    task: String = "",
  ) -> TerminalTab? {
    let tab = store.openTab(
      in: worktree.id,
      group: group,
      title: agentDisplayName(agentID),
      agentID: agentID,
    )
    if let tab { queueAgentTask(task, for: tab.focusedSessionID) }
    return tab
  }

  /// `""` is no task, as `nil` is: the one place either becomes an absent entry.
  func queueAgentTask(_ task: String?, for session: TerminalSession.ID) {
    guard let task, !task.isEmpty else { return }
    pendingAgentTasks[session] = task
  }

  /// What a new tab is by default here, and the first tab a worktree gets
  /// when selected or created.
  func addDefaultTab(in worktree: Worktree, for reason: TabOpeningReason) {
    if let agent = defaultAgent(in: worktree, for: reason) {
      addAgentTab(agent.id, in: worktree, group: nil, task: agent.task)
    } else {
      store.openTab(in: worktree.id)
    }
  }

  /// The agent that tab runs and its task, `nil` for a shell. The sheet's
  /// answer for a worktree it created stands over the settings.
  private func defaultAgent(
    in worktree: Worktree,
    for reason: TabOpeningReason,
  ) -> (id: String, task: String)? {
    if reason == .onCreate, let firstTab = newWorktreeFirstTabs[worktree.id] {
      guard case .agent(let id, let task) = firstTab else { return nil }
      return (id, task)
    }
    guard let project = effectiveProject(of: worktree), autoStartsAgent(in: project, for: reason),
      let id = workspace.effectiveAgentID(for: project)
    else { return nil }
    return (id, "")
  }

  /// Nothing running there, no tab of any kind yet, and the setting for
  /// this reason says open one: a worktree holding only file tabs gets no shell.
  func wantsFirstTab(in worktree: Worktree, for reason: TabOpeningReason) -> Bool {
    !isBusy(worktree.id) && workspace.workspaceTabCount(in: worktree.id) == 0
      && opensTab(in: worktree, for: reason)
  }

  /// Whether a worktree with no tabs gets one for this reason; with its project
  /// gone, the global says. An agent the sheet asked for opens regardless.
  private func opensTab(in worktree: Worktree, for reason: TabOpeningReason) -> Bool {
    let project = effectiveProject(of: worktree)
    return switch reason {
    case .byUser: true

    case .onSelect:
      project.map(workspace.opensTerminalOnSelect(for:)) ?? workspace.opensTerminalOnSelect

    case .onCreate:
      newWorktreeFirstTabs[worktree.id]?.startsAgent == true
        || (project.map(workspace.opensTerminalOnCreate(for:)) ?? workspace.opensTerminalOnCreate)

    case .never: false
    }
  }

  /// Whether that tab runs the agent. Only a create asks the create setting;
  /// everything else follows auto-start on tab open.
  private func autoStartsAgent(in project: Project, for reason: TabOpeningReason) -> Bool {
    switch reason {
    case .onCreate: workspace.autoStartsAgentOnCreate(for: project)
    case .byUser, .onSelect, .never: workspace.autoStartsAgent(for: project)
    }
  }

  public func setOpensTerminalOnSelect(_ enabled: Bool) {
    store.setOpensTerminalOnSelect(enabled)
  }

  public func setOpensTerminalOnCreate(_ enabled: Bool) {
    store.setOpensTerminalOnCreate(enabled)
  }

  /// A worktree menu's New Shell Tab, opened there once the select succeeds and
  /// has probed the directory.
  public func newShellTab(selecting worktree: Worktree) {
    select(worktree, openingFirstTab: .never) {
      if isShellReadyBesidesDirectory(worktree) { store.openTab(in: worktree.id) }
    }
  }

  /// The same for New Agent Tab, starting the agent the project prefers.
  public func newAgentTab(selecting worktree: Worktree) {
    let agentID = effectiveAgentID(for: worktree)
    var lacksAgent = false
    select(worktree, openingFirstTab: .never) {
      guard isShellReadyBesidesDirectory(worktree) else { return }
      if let agentID { addAgentTab(agentID, in: worktree, group: nil) } else { lacksAgent = true }
    }
    // After the select's reconcile, which logs any launch failure the alert replaces.
    if lacksAgent { presentedError = .noAgentChosen }
  }
}
