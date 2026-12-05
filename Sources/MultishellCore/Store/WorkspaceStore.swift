import Foundation

// Extensions group concerns in the one file every writer must share.
// swiftlint:disable file_length no_grouping_extension
/// The single place workspace state changes; see Docs/design/state-and-store.md.
/// One file, not an extension per collection: `private` reaches no further.
@Observable
@MainActor
public final class WorkspaceStore {
  public private(set) var workspace: Workspace

  @ObservationIgnored private let file: StateFile
  /// Rows kept for a removal after git dropped their record. One git lists again
  /// was re-added outside the app, and takes a block the removal's hook is not using.
  @ObservationIgnored private var keptPastTheirRecord: Set<Worktree.ID> = []
  /// The block each re-added row's removal hook still runs with, free in
  /// `portBlocks` but given to no one until that removal ends.
  @ObservationIgnored private var removalHookBlocks: [Worktree.ID: Int] = [:]

  /// Set where unread state is still on disk: saving the empty workspace over
  /// it deletes the user's sidebar. See Docs/design/state-and-store.md.
  @ObservationIgnored private(set) var refusesToSave = false

  init(workspace: Workspace = Workspace(), file: StateFile = StateFile()) {
    self.workspace = workspace
    self.file = file
  }

  /// Loads saved state. `loadError` is set, not thrown, so the app still
  /// starts and can tell the user what happened.
  public static func restored() -> (store: WorkspaceStore, loadError: (any Error)?) {
    Paths.carryOverStateFileFromBeforeTheHash()
    return restored(from: StateFile())
  }

  static func restored(from file: StateFile) -> (store: WorkspaceStore, loadError: (any Error)?) {
    do {
      var workspace = try file.load()
      workspace.repair()
      workspace.forgetRetiredAgents()
      return (WorkspaceStore(workspace: workspace, file: file), nil)
    } catch {
      let store = WorkspaceStore(workspace: Workspace(), file: file)
      // A linked file set aside is still at the path, copied rather than moved.
      let isSetAside = error is UnreadableStateFile
      store.refusesToSave = !isSetAside && (file.mayBeOnDisk || file.danglingLink != nil)
      return (store, error)
    }
  }

  /// A file the user moved away is no longer in the way, so saving resumes, as
  /// it does for a link removed; a target come back still waits for relaunch.
  private func stillRefusesToSave() -> Bool {
    if refusesToSave, !file.mayBeOnDisk, file.danglingLink == nil { refusesToSave = false }
    return refusesToSave
  }

  /// Silent where it refuses: the failed load has already told the user their
  /// state could not be read, and every change would otherwise raise it again.
  public func save() throws {
    guard !stillRefusesToSave() else { return }
    try file.save(workspace)
  }

  /// A save to run off the main actor, `nil` where saving is refused. The
  /// synchronous `save` stays for quit, when there is no later to wait for.
  public func prepareSave() -> WorkspaceSave? {
    guard !stillRefusesToSave() else { return nil }
    return WorkspaceSave(workspace: workspace, file: file, ticket: file.issueTicket())
  }
}

extension WorkspaceStore {
  @discardableResult
  public func addProject(at path: URL) -> Project {
    let project = Project(folder: path)
    if let existing = workspace.project(project.id) { return existing }
    workspace.projects.append(project)
    return project
  }

  /// Returns the worktrees that went with it, for the model's runtime state.
  @discardableResult
  public func removeProject(_ id: Project.ID) -> [Worktree.ID] {
    workspace.projects.removeAll { $0.id == id }
    let discarded = workspace.worktrees(of: id).map(\.id).filter { discardWorktree($0, of: id) }
    keptPastTheirRecord.subtract(discarded)
    for id in discarded { removalHookBlocks[id] = nil }
    workspace.settlePortBlocks(avoiding: Set(removalHookBlocks.values))
    return discarded
  }

  /// `destination` is a place in the list as it stands, the way SwiftUI's
  /// `move(fromOffsets:toOffset:)` counts it. Out of range moves nothing.
  public func moveProject(at from: Int, to destination: Int) {
    guard workspace.projects.indices.contains(from),
      (0...workspace.projects.count).contains(destination)
    else { return }
    let project = workspace.projects.remove(at: from)
    workspace.projects.insert(project, at: destination > from ? destination - 1 : destination)
  }

  public func setExpanded(_ expanded: Bool, forProject id: Project.ID) {
    update(project: id) { $0.isExpanded = expanded }
  }

  public func setSettings(_ settings: ProjectSettings, forProject id: Project.ID) {
    update(project: id) { $0.settings = settings }
  }

  /// This run's read of a project's `.multishell.json`. A read saying what the
  /// last one did touches nothing: a mutation here is a whole-workspace save.
  public func setSharedSettingsSnapshot(
    _ snapshot: SharedSettingsSnapshot,
    forProject id: Project.ID,
  ) {
    guard let index = workspace.projectIndex(id),
      workspace.projects[index].sharedSettingsSnapshot != snapshot
    else { return }
    workspace.projects[index].sharedSettingsSnapshot = snapshot
  }

  private func update(project id: Project.ID, _ change: (inout Project) -> Void) {
    guard let index = workspace.projectIndex(id) else { return }
    change(&workspace.projects[index])
  }
}

extension WorkspaceStore {
  /// Replaces a project's worktrees with what git just reported, returning the ones that went.
  /// A refresh landing after a removal resurrects nothing; `kept` stay listed till theirs ends.
  @discardableResult
  public func replaceWorktrees(
    _ discovered: [Worktree],
    forProject id: Project.ID,
    keeping kept: Set<Worktree.ID> = [],
  )
    -> [Worktree.ID]
  {
    guard workspace.project(id) != nil else { return [] }
    let listed = Set(discovered.map(\.id))
    let stillRemoving = workspace.worktrees(of: id).filter { worktree in
      kept.contains(worktree.id) && !listed.contains(worktree.id)
    }
    let readded = keptPastTheirRecord.intersection(listed)
    let ours = Set(workspace.worktrees(of: id).map(\.id))
    keptPastTheirRecord = keptPastTheirRecord.subtracting(ours).union(stillRemoving.map(\.id))
    removalHookBlocks = removalHookBlocks.filter { kept.contains($0.key) }
    if !readded.isEmpty {
      for id in readded {
        removalHookBlocks[id] = workspace.portBlocks[id]
        workspace.portBlocks[id] = nil
      }
      workspace.settlePortBlocks(avoiding: Set(removalHookBlocks.values))
    }
    let fresh = (discovered + stillRemoving).map(keepingKnownCreationDate)
    guard workspace.worktrees(of: id) != fresh else { return [] }
    let survivors = Set(fresh.map(\.id))
    let discarded = workspace.worktrees(of: id).map(\.id).filter { worktreeID in
      !survivors.contains(worktreeID) && discardWorktree(worktreeID, of: id)
    }
    workspace.worktrees.removeAll { $0.projectID == id }
    workspace.worktrees.append(contentsOf: fresh)
    workspace.settlePortBlocks(avoiding: Set(removalHookBlocks.values))
    return discarded
  }

  /// A date once read survives a stat that could not answer, or a blinking
  /// volume moves the row to the end of the created order and back.
  private func keepingKnownCreationDate(_ worktree: Worktree) -> Worktree {
    guard worktree.createdAt == nil, let known = workspace.worktree(worktree.id)?.createdAt
    else { return worktree }
    var kept = worktree
    kept.createdAt = known
    return kept
  }

  /// A row's worktree can be stale by the time the click lands, if a refresh
  /// dropped it in between; selecting nothing beats selecting a ghost.
  public func selectWorktree(_ id: Worktree.ID?) {
    guard let id else {
      workspace.selectedWorktreeID = nil
      return
    }
    guard workspace.worktree(id) != nil else { return }
    workspace.selectedWorktreeID = id
  }

  /// The user's own name for a worktree, kept to one line as an agent's command can
  /// read it. Empty or whitespace clears it, so the branch takes over again.
  public func setCustomName(_ name: String?, forWorktree id: Worktree.ID) {
    guard workspace.worktree(id) != nil else { return }
    workspace.customWorktreeNames[id] = name?.joinedOntoOneLine.trimmedOfAllWhitespaceOrNil
  }

  /// Moves a worktree into its project's Hidden section or back out. The main
  /// worktree stays out, so every project keeps a row.
  public func setHidden(_ hidden: Bool, forWorktree id: Worktree.ID) {
    guard let worktree = workspace.worktree(id), worktree.isHideable else { return }
    if hidden {
      workspace.hiddenWorktreeIDs.insert(id)
    } else {
      workspace.hiddenWorktreeIDs.remove(id)
    }
  }

  /// Forgets a project's row of a worktree, and what hangs off it unless another project
  /// lists that path too; `true` where all of it went. The directory is git's job.
  private func discardWorktree(_ id: Worktree.ID, of projectID: Project.ID) -> Bool {
    workspace.worktrees.removeAll { $0.id == id && $0.projectID == projectID }
    // Paths are ids, and a repository copied with `cp -R` lists its original's worktrees.
    guard !workspace.worktrees.contains(where: { $0.id == id }) else { return false }
    workspace.customWorktreeNames[id] = nil
    workspace.hiddenWorktreeIDs.remove(id)
    workspace.portBlocks[id] = nil
    workspace.tabs.removeAll { $0.worktreeID == id }
    workspace.fileTabs.removeAll { $0.worktreeID == id }
    workspace.allChangesTabs.removeAll { $0.worktreeID == id }
    workspace.tabGroups.removeAll { $0.worktreeID == id }
    workspace.sessions.removeAll { $0.worktreeID == id }
    workspace.focusedGroupByWorktree[id] = nil
    if workspace.selectedWorktreeID == id {
      workspace.selectedWorktreeID = nil
    }
    return true
  }
}

extension WorkspaceStore {
  /// Opens a tab in one group: the one named, else the worktree's focused
  /// group, else a first group made for it. It lands last in that strip.
  @discardableResult
  public func openTab(
    in worktreeID: Worktree.ID,
    group: TabGroup.ID? = nil,
    title: String? = nil,
    command: [String]? = nil,
    agentID: String? = nil,
    actionName: String? = nil,
  ) -> TerminalTab? {
    guard
      let session = makeSession(
        in: worktreeID,
        title: title,
        command: command,
        agentID: agentID,
        actionName: actionName,
      ),
      let groupID = findOrMakeGroup(group, in: worktreeID)
    else { return nil }
    workspace.sessions.append(session)
    let tab = TerminalTab(worktreeID: worktreeID, groupID: groupID, session: session.id)
    workspace.tabs.append(tab)
    showNewTab(tab.id, inGroup: groupID, of: worktreeID)
    return tab
  }

  /// Opens a file of the worktree in a tab last in its focused group, or turns
  /// to the tab already showing it. No session: a file tab runs nothing.
  @discardableResult
  public func openFileTab(path: String, in worktreeID: Worktree.ID) -> FileTab? {
    guard FileTab.isContained(path) else { return nil }
    if let open = workspace.fileTab(showing: path, in: worktreeID) {
      activateTab(open.id)
      return open
    }
    guard let groupID = findOrMakeGroup(nil, in: worktreeID) else { return nil }
    let tab = FileTab(worktreeID: worktreeID, groupID: groupID, path: path)
    workspace.fileTabs.append(tab)
    showNewTab(tab.id, inGroup: groupID, of: worktreeID)
    return tab
  }

  /// Opens the worktree's All changes tab last in its focused group, or turns
  /// to the one it has: there is at most one a worktree.
  @discardableResult
  public func openAllChangesTab(in worktreeID: Worktree.ID) -> AllChangesTab? {
    if let open = workspace.allChangesTab(in: worktreeID) {
      activateTab(open.id)
      return open
    }
    guard let groupID = findOrMakeGroup(nil, in: worktreeID) else { return nil }
    let tab = AllChangesTab(worktreeID: worktreeID, groupID: groupID)
    workspace.allChangesTabs.append(tab)
    showNewTab(tab.id, inGroup: groupID, of: worktreeID)
    return tab
  }

  /// A tab of any kind, its group settling on a neighbour.
  public func closeTab(_ id: WorkspaceTab.ID) {
    switch workspace.workspaceTab(id) {
    case .terminal: workspace.tabIndex(id).map(removeTab(at:))

    case .file(let tab):
      let vacated = slot(of: id)
      workspace.fileTabs.removeAll { $0.id == id }
      vacate(id, ofGroup: tab.groupID, slot: vacated)

    case .allChanges(let tab):
      let vacated = slot(of: id)
      workspace.allChangesTabs.removeAll { $0.id == id }
      vacate(id, ofGroup: tab.groupID, slot: vacated)

    case nil: break
    }
  }

  /// Moves a tab of any kind beside `anchor`, possibly in another group of
  /// the same worktree; see Docs/design/tabs-and-groups/groups-and-dragging.md.
  @discardableResult
  public func moveTab(
    _ id: WorkspaceTab.ID,
    _ placement: WorkspaceTab.Placement,
    anchor: WorkspaceTab.ID,
  ) -> Bool {
    guard
      let moving = workspace.workspaceTab(id),
      let anchorTab = workspace.workspaceTab(anchor),
      moving.worktreeID == anchorTab.worktreeID,
      id != anchor,
      let movingSlot = slot(of: id),
      let anchorSlot = slot(of: anchor)
    else { return false }

    // Taking the tab out shifts the anchor down by one where it sat after it.
    let landing =
      moving.groupID == anchorTab.groupID && anchorSlot > movingSlot ? anchorSlot - 1 : anchorSlot
    relocate(id, into: anchorTab.groupID, at: placement == .before ? landing : landing + 1)
    return true
  }

  /// A tab dropped on a strip past its last tab, or on its New Tab button:
  /// it lands last there. A drop on a tab answers with a placement instead.
  @discardableResult
  public func moveTab(_ id: WorkspaceTab.ID, toEndOf groupID: TabGroup.ID) -> Bool {
    guard
      let moving = workspace.workspaceTab(id),
      let destination = workspace.group(groupID),
      moving.worktreeID == destination.worktreeID,
      moving.groupID != groupID
    else { return false }
    relocate(id, into: groupID)
    return true
  }

  /// Moves a terminal tab, panes and all, to another worktree, refusing a file
  /// or All changes tab; see Docs/design/tabs-and-groups/groups-and-dragging.md.
  @discardableResult
  public func moveTab(_ id: TerminalTab.ID, toWorktree worktreeID: Worktree.ID) -> Bool {
    guard
      let index = workspace.tabIndex(id),
      let destination = workspace.worktree(worktreeID),
      workspace.tabs[index].worktreeID != worktreeID,
      let groupID = findOrMakeGroup(nil, in: worktreeID)
    else { return false }
    let moving = Set(workspace.tabs[index].sessionIDs)
    relocate(id, into: groupID)
    for index in workspace.sessions.indices where moving.contains(workspace.sessions[index].id) {
      workspace.sessions[index].worktreeID = worktreeID
      workspace.sessions[index].workingDirectory = destination.folder
      // Its run serves the worktree it left, on that worktree's port.
      workspace.sessions[index].actionName = nil
    }
    return true
  }

  /// What the three moves share: the tab retagged for `groupID` and put back
  /// at `position`, else last; a tab leaving its group settles it and is shown.
  private func relocate(
    _ id: WorkspaceTab.ID,
    into groupID: TabGroup.ID,
    at position: Int? = nil,
  ) {
    guard let moving = workspace.workspaceTab(id),
      let destination = workspace.group(groupID)
    else { return }
    let vacated = slot(of: id)
    let source = moving.groupID
    removeFromOrder(id, ofGroup: source)
    retag(id, intoGroup: groupID, of: destination.worktreeID)
    place(id, inGroup: groupID, at: position)
    guard source != groupID else { return }
    settle(group: source, vacating: vacated)
    activateTab(id)
  }

  /// A file or All changes tab keeps its worktree, the only moves offered it
  /// staying inside.
  private func retag(
    _ id: WorkspaceTab.ID,
    intoGroup groupID: TabGroup.ID,
    of worktreeID: Worktree.ID,
  ) {
    switch workspace.workspaceTab(id) {
    case .terminal:
      guard let index = workspace.tabIndex(id) else { return }
      workspace.tabs[index].worktreeID = worktreeID
      workspace.tabs[index].groupID = groupID

    case .file:
      guard let index = workspace.fileTabIndex(id) else { return }
      workspace.fileTabs[index].groupID = groupID

    case .allChanges:
      guard let index = workspace.allChangesTabIndex(id) else { return }
      workspace.allChangesTabs[index].groupID = groupID

    case nil: return
    }
  }

  /// Empty or whitespace clears the custom title, so the shell's takes over
  /// again.
  public func setCustomTitle(_ title: String?, forTab id: TerminalTab.ID) {
    guard let index = workspace.tabIndex(id) else { return }
    workspace.tabs[index].customTitle = title?.trimmedOfAllWhitespaceOrNil
  }

  /// Shows a tab of any kind in its own group and hands that group the
  /// focus: the tab the user just clicked is the one they are working in.
  public func activateTab(_ id: WorkspaceTab.ID) {
    guard let tab = workspace.workspaceTab(id) else { return }
    setShownTab(id, ofGroup: tab.groupID)
    if workspace.focusedGroupByWorktree[tab.worktreeID] != tab.groupID {
      workspace.focusedGroupByWorktree[tab.worktreeID] = tab.groupID
    }
  }

  private func removeTab(at index: Int) {
    let tab = workspace.tabs[index]
    let vacated = slot(of: tab.id)
    let closing = Set(tab.sessionIDs)
    workspace.sessions.removeAll { closing.contains($0.id) }
    workspace.tabs.remove(at: index)
    vacate(tab.id, ofGroup: tab.groupID, slot: vacated)
  }

  /// Each open file tab's scroll as the views last left it.
  public func setFileTabScrolls(_ scrolls: [FileTab.ID: FileTabScroll]) {
    for index in workspace.fileTabs.indices {
      let tab = workspace.fileTabs[index]
      guard let scroll = scrolls[tab.id], tab.scroll != scroll else { continue }
      workspace.fileTabs[index].scroll = scroll
    }
  }

  /// Each open All changes tab's scroll as its view last left it.
  public func setAllChangesScrolls(_ scrolls: [AllChangesTab.ID: AllChangesScroll]) {
    for index in workspace.allChangesTabs.indices {
      let tab = workspace.allChangesTabs[index]
      guard let scroll = scrolls[tab.id], tab.scroll != scroll else { continue }
      workspace.allChangesTabs[index].scroll = scroll
    }
  }

  /// A tab just taken out of its array leaves its group's order, the group
  /// settling on a neighbour from the `slot` read before it went.
  private func vacate(_ id: WorkspaceTab.ID, ofGroup groupID: TabGroup.ID, slot: Int?) {
    removeFromOrder(id, ofGroup: groupID)
    settle(group: groupID, vacating: slot)
  }
}

extension WorkspaceStore {
  /// Moves a tab of any kind into a group of its own beside `neighbour`, which
  /// gives up half its width; `nil` when nothing moved.
  @discardableResult
  public func moveTab(
    _ id: WorkspaceTab.ID,
    _ placement: WorkspaceTab.Placement,
    toNewGroupOf neighbour: TabGroup.ID,
  ) -> TabGroup? {
    guard
      let moving = workspace.workspaceTab(id),
      let groupIndex = workspace.groupIndex(neighbour),
      workspace.tabGroups[groupIndex].worktreeID == moving.worktreeID,
      moving.groupID != neighbour || workspace.workspaceTabs(inGroup: neighbour).count > 1
    else { return nil }

    let source = moving.groupID
    let vacated = slot(of: id)
    let worktreeID = workspace.tabGroups[groupIndex].worktreeID
    let share = LayoutWeight.usable(workspace.tabGroups[groupIndex].weight / 2)
    workspace.tabGroups[groupIndex].weight = share
    var group = TabGroup(worktreeID: worktreeID, weight: share, shownTabID: id)
    group.tabOrder = [id]
    // Beside the neighbour in the flat array, which is what puts it beside
    // it on screen; a group of another worktree in between changes nothing.
    workspace.tabGroups.insert(group, at: placement == .before ? groupIndex : groupIndex + 1)
    removeFromOrder(id, ofGroup: source)
    retag(id, intoGroup: group.id, of: worktreeID)
    settle(group: source, vacating: vacated)
    workspace.focusedGroupByWorktree[worktreeID] = group.id
    return group
  }

  /// Written back when the divider between two groups is dragged, so a
  /// layout survives relaunch. Relative shares, like a split's weights.
  public func setGroupWeights(_ weights: [Double], in worktreeID: Worktree.ID) {
    let groups = workspace.groups(in: worktreeID)
    guard weights.count == groups.count, LayoutWeight.allUsable(weights) else {
      return
    }
    let indices = workspace.tabGroups.indices.filter { index in
      workspace.tabGroups[index].worktreeID == worktreeID
    }
    for (index, weight) in zip(indices, weights) { workspace.tabGroups[index].weight = weight }
  }

  /// Which group the worktree's keystrokes go to. A click in a pane does
  /// this through `focusSession`; the menu items name a group outright.
  public func focusGroup(_ id: TabGroup.ID) {
    guard let group = workspace.group(id) else { return }
    workspace.focusedGroupByWorktree[group.worktreeID] = id
  }

  /// The group an operation acts on: the one named, the worktree's focused
  /// one, or a first group made for it.
  private func findOrMakeGroup(_ id: TabGroup.ID?, in worktreeID: Worktree.ID) -> TabGroup.ID? {
    guard workspace.worktree(worktreeID) != nil else { return nil }
    if let id {
      return workspace.group(id)?.worktreeID == worktreeID ? id : nil
    }
    if let focused = workspace.focusedGroup(in: worktreeID) { return focused.id }
    let group = TabGroup(worktreeID: worktreeID)
    workspace.tabGroups.append(group)
    workspace.focusedGroupByWorktree[worktreeID] = group.id
    return group.id
  }

  /// A tab just added, last in its group and shown there, the group focused.
  private func showNewTab(
    _ id: WorkspaceTab.ID,
    inGroup groupID: TabGroup.ID,
    of worktreeID: Worktree.ID,
  ) {
    place(id, inGroup: groupID)
    setShownTab(id, ofGroup: groupID)
    workspace.focusedGroupByWorktree[worktreeID] = groupID
  }

  private func setShownTab(_ id: WorkspaceTab.ID, ofGroup groupID: TabGroup.ID) {
    guard let index = workspace.groupIndex(groupID),
      workspace.tabGroups[index].shownTabID != id
    else { return }
    workspace.tabGroups[index].shownTabID = id
  }

  /// Puts a tab into its group's order at `position`, else last, and keeps
  /// `Workspace.tabs` in step for an older build.
  private func place(_ id: WorkspaceTab.ID, inGroup groupID: TabGroup.ID, at position: Int? = nil) {
    guard let index = workspace.groupIndex(groupID) else { return }
    let order = workspace.tabGroups[index].tabOrder
    workspace.tabGroups[index].tabOrder.insert(
      id,
      at: min(position ?? order.endIndex, order.endIndex),
    )
    workspace.alignTabsToGroupOrder()
  }

  private func removeFromOrder(_ id: WorkspaceTab.ID, ofGroup groupID: TabGroup.ID) {
    guard let index = workspace.groupIndex(groupID) else { return }
    workspace.tabGroups[index].tabOrder.removeAll { $0 == id }
  }

  /// Where in its group a tab sits, read before it is taken out so `settle`
  /// knows which tab slid into its place.
  private func slot(of id: WorkspaceTab.ID) -> Int? {
    guard let tab = workspace.workspaceTab(id) else { return nil }
    return workspace.group(tab.groupID)?.tabOrder.firstIndex(of: id)
  }

  /// A group after a tab left it: another showing, or the group gone, with `vacating` the place it
  /// held, read first. See Docs/design/tabs-and-groups/groups-and-dragging.md.
  private func settle(group groupID: TabGroup.ID, vacating slot: Int?) {
    guard let index = workspace.groupIndex(groupID) else { return }
    let remaining = workspace.workspaceTabs(inGroup: groupID).map(\.id)
    if remaining.isEmpty {
      removeEmptiedGroup(at: index)
    } else {
      reselectShownTab(ofGroupAt: index, among: remaining, vacating: slot)
    }
  }

  private func reselectShownTab(
    ofGroupAt index: Int,
    among remaining: [WorkspaceTab.ID],
    vacating slot: Int?,
  ) {
    if let shown = workspace.tabGroups[index].shownTabID, remaining.contains(shown) { return }
    // The tab that slid into the vacated place, which is the one to its
    // right; the last where the tab that left was itself last.
    workspace.tabGroups[index].shownTabID =
      remaining[min(slot ?? remaining.count - 1, remaining.count - 1)]
  }

  private func removeEmptiedGroup(at index: Int) {
    let groupID = workspace.tabGroups[index].id
    let worktreeID = workspace.tabGroups[index].worktreeID
    let groupSlot = workspace.groups(in: worktreeID).firstIndex { $0.id == groupID } ?? 0
    workspace.tabGroups.remove(at: index)
    guard workspace.focusedGroupByWorktree[worktreeID] == groupID else { return }
    let survivors = workspace.groups(in: worktreeID)
    workspace.focusedGroupByWorktree[worktreeID] =
      survivors.isEmpty ? nil : survivors[min(groupSlot, survivors.count - 1)].id
  }
}

extension WorkspaceStore {
  /// Closes one terminal. If it was the tab's only pane the tab goes with it;
  /// otherwise the pane tree collapses around it.
  public func closeSession(_ id: TerminalSession.ID) {
    guard let index = workspace.tabIndex(owning: id) else { return }
    workspace.sessions.removeAll { $0.id == id }

    let neighbour = workspace.tabs[index].root.neighbour(of: id)
    guard let remaining = workspace.tabs[index].root.removing(id) else {
      removeTab(at: index)
      return
    }
    workspace.tabs[index].root = remaining
    if workspace.tabs[index].focusedSessionID == id {
      workspace.tabs[index].focusedSessionID = neighbour ?? remaining.sessionIDs[0]
    }
  }

  /// The conversation a tab's own agent reports, kept for a relaunch to resume.
  /// Guarded: every report repeats it, and each write re-arms autosave.
  public func setAgentConversation(_ conversationID: String, of id: TerminalSession.ID) {
    guard let index = workspace.sessions.firstIndex(where: { $0.id == id }),
      workspace.sessions[index].agentConversationID != conversationID
    else { return }
    workspace.sessions[index].agentConversationID = conversationID
  }

  /// A click in a pane, reported back by the engine: the pane takes the
  /// focus, and its tab and group take it with it.
  public func focusSession(_ id: TerminalSession.ID) {
    guard let index = workspace.tabIndex(owning: id) else { return }
    // Guarded, here and below: the engine reports focus on every click and
    // every showing, and each write re-runs the views and re-arms autosave.
    if workspace.tabs[index].focusedSessionID != id { workspace.tabs[index].focusedSessionID = id }
    activateTab(workspace.tabs[index].id)
  }

  /// Splits the focused pane of a tab, the new pane taking the focus.
  @discardableResult
  public func splitFocusedPane(of tabID: TerminalTab.ID, axis: SplitAxis) -> TerminalSession? {
    guard let tab = workspace.tab(tabID) else { return nil }
    return splitPane(tab.focusedSessionID, axis: axis)
  }

  /// Splits a pane, the new pane taking its tab's focus unless told not to.
  @discardableResult
  public func splitPane(
    _ id: TerminalSession.ID,
    axis: SplitAxis,
    title: String? = nil,
    command: [String]? = nil,
    agentID: String? = nil,
    takingFocus: Bool = true,
  ) -> TerminalSession? {
    guard let index = workspace.tabIndex(owning: id) else { return nil }
    let tab = workspace.tabs[index]
    guard
      let session = makeSession(
        in: tab.worktreeID,
        title: title,
        command: command,
        agentID: agentID,
      )
    else { return nil }

    workspace.sessions.append(session)
    workspace.tabs[index].root = tab.root.splitting(id, with: session.id, axis: axis)
    if takingFocus { workspace.tabs[index].focusedSessionID = session.id }
    return session
  }

  /// A new session in place of `id`, in the same pane of the same tab, which is
  /// shown: an action run again. The old one's shell ends as a closed one's does.
  @discardableResult
  public func replaceSession(_ id: TerminalSession.ID) -> TerminalSession? {
    guard let tabIndex = workspace.tabIndex(owning: id),
      let index = workspace.sessions.firstIndex(where: { $0.id == id })
    else { return nil }
    let old = workspace.sessions[index]
    let session = TerminalSession(
      worktreeID: old.worktreeID,
      workingDirectory: old.workingDirectory,
      title: old.title,
      actionName: old.actionName,
    )
    workspace.sessions[index] = session
    workspace.tabs[tabIndex].root = workspace.tabs[tabIndex].root.replacing(id, with: session.id)
    if workspace.tabs[tabIndex].focusedSessionID == id {
      workspace.tabs[tabIndex].focusedSessionID = session.id
    }
    activateTab(workspace.tabs[tabIndex].id)
    return session
  }

  /// An action renamed, its tabs in `worktreeIDs` following; where a worktree
  /// has a tab of the new name already, its tab is no action's, one name one tab.
  public func renameActionSessions(
    from old: String,
    to new: String,
    in worktreeIDs: Set<Worktree.ID>,
  ) {
    let holdingNew = Set(workspace.sessions.filter { $0.actionName == new }.map(\.worktreeID))
    for index in workspace.sessions.indices
    where workspace.sessions[index].actionName == old
      && worktreeIDs.contains(workspace.sessions[index].worktreeID)
    {
      guard !holdingNew.contains(workspace.sessions[index].worktreeID) else {
        workspace.sessions[index].actionName = nil
        continue
      }
      workspace.sessions[index].actionName = new
      workspace.sessions[index].title = new
    }
  }

  /// An action removed: its tabs in `worktreeIDs` are no action's, or the next
  /// action given its name would take them over.
  public func forgetActionSessions(named name: String, in worktreeIDs: Set<Worktree.ID>) {
    for index in workspace.sessions.indices
    where workspace.sessions[index].actionName == name
      && worktreeIDs.contains(workspace.sessions[index].worktreeID)
    {
      workspace.sessions[index].actionName = nil
    }
  }

  /// Written back when a divider is dragged, so a layout survives relaunch.
  public func setSplitWeights(_ weights: [Double], at path: [Int], ofTab tabID: TerminalTab.ID) {
    guard LayoutWeight.allUsable(weights),
      let index = workspace.tabIndex(tabID)
    else { return }
    workspace.tabs[index].root = workspace.tabs[index].root.settingWeights(weights, at: path)
  }

  private func makeSession(
    in worktreeID: Worktree.ID,
    title: String?,
    command: [String]?,
    agentID: String? = nil,
    actionName: String? = nil,
  ) -> TerminalSession? {
    guard let worktree = workspace.worktree(worktreeID) else { return nil }
    return TerminalSession(
      worktreeID: worktreeID,
      workingDirectory: worktree.folder,
      title: title ?? defaultTitle(for: command),
      command: command,
      agentID: agentID,
      actionName: actionName,
    )
  }

  private func defaultTitle(for command: [String]?) -> String {
    guard let executable = command?.first else { return "" }
    return executable.executableName
  }
}

extension WorkspaceStore {
  public func setTheme(_ id: Theme.ID) {
    workspace.appearance.themeID = id
  }

  public func setTerminalFont(name: String?, size: Double) {
    workspace.appearance.terminalFontName = name
    workspace.appearance.terminalFontSize = size
  }

  public func setUIFontSize(_ size: Double) {
    workspace.appearance.uiFontSize = size
  }

  public func setUIFontName(_ name: String?) {
    workspace.appearance.uiFontName = name
  }

  public func setFileFont(name: String?, size: Double) {
    workspace.appearance.fileFontName = name
    workspace.appearance.fileFontSize = size
  }

  public func setWorktreeDefaults(_ defaults: WorktreeSettings) {
    workspace.worktreeDefaults = defaults
  }

  public func setNotificationPreference(_ preference: NotificationPreference) {
    workspace.notificationPreference = preference
  }
}

extension WorkspaceStore {
  public func setPreferredAgent(_ id: String?) {
    workspace.preferredAgentID = id
  }

  public func setCustomAgentCommand(_ command: String) {
    workspace.customAgentCommand = command
  }

  /// An empty line removes the entry. Emptiness, not blankness: this is
  /// written per keystroke, and trimming eats the space between two flags.
  public func setAgentFlags(_ flags: String, for id: String) {
    workspace.agentFlags[id] = flags.nonEmpty
  }

  /// A model or effort is one of an agent's, so another agent starts at its
  /// own defaults.
  public func setRenameAgent(_ id: String?) {
    guard workspace.renameAgentID != id else { return }
    workspace.renameAgentID = id
    workspace.renameModel = nil
    workspace.renameEffort = nil
  }

  /// An effort the new model does not take is dropped, so none reaches its CLI.
  public func setRenameModel(_ model: String?) {
    workspace.renameModel = model
    if let effort = workspace.renameEffort,
      workspace.renameOneShot?.offers(effort: effort, withModel: model) != true
    {
      workspace.renameEffort = nil
    }
  }

  public func setRenameEffort(_ effort: String?) {
    workspace.renameEffort = effort
  }

  public func setAutoStartsAgent(_ enabled: Bool) {
    workspace.autoStartsAgent = enabled
  }

  public func setAutoStartsAgentOnCreate(_ enabled: Bool) {
    workspace.autoStartsAgentOnCreate = enabled
  }
}

extension WorkspaceStore {
  public func setPreferredShell(_ id: String?) {
    workspace.preferredShellID = id
  }

  public func setCustomShellPath(_ path: String) {
    workspace.customShellPath = path
  }

  public func setPreferredEditor(_ id: String?) {
    workspace.preferredEditorID = id
  }

  public func setCustomEditorCommand(_ command: String) {
    workspace.customEditorCommand = command
  }

  public func setOpensTerminalOnSelect(_ enabled: Bool) {
    workspace.opensTerminalOnSelect = enabled
  }

  public func setOpensTerminalOnCreate(_ enabled: Bool) {
    workspace.opensTerminalOnCreate = enabled
  }
}

extension WorkspaceStore {
  public func setWorktreeSortOrder(_ order: WorktreeSortOrder) {
    workspace.worktreeSortOrder = order
  }

  public func setShowsActiveWorktreesFirst(_ enabled: Bool) {
    workspace.showsActiveWorktreesFirst = enabled
  }
}

extension WorkspaceStore {
  public func setConfirmsWorktreeRemoval(_ enabled: Bool) {
    workspace.confirmsWorktreeRemoval = enabled
  }

  public func setDeletesBranchWithWorktree(_ enabled: Bool) {
    workspace.deletesBranchWithWorktree = enabled
  }

  public func setTrashesRemovedWorktrees(_ enabled: Bool) {
    workspace.trashesRemovedWorktrees = enabled
  }

  public func setSendsConflictsToPreferredAgent(_ enabled: Bool) {
    workspace.sendsConflictsToPreferredAgent = enabled
  }

  public func setPortBlockStart(_ port: Int) {
    workspace.portBlockStart = port.clamped(to: PortBlock.starts)
    workspace.settlePortBlocks(avoiding: Set(removalHookBlocks.values))
  }

  public func setPortBlockSize(_ size: Int) {
    workspace.portBlockSize = size.clamped(to: PortBlock.sizes)
    workspace.settlePortBlocks(avoiding: Set(removalHookBlocks.values))
  }

  /// Negative reads as no limit, like zero.
  public func setProjectHookTimeoutSeconds(_ seconds: Int) {
    workspace.projectHookTimeoutSeconds = max(0, seconds)
  }

  public func setGitStatusIndicator(_ indicator: GitStatusIndicator) {
    workspace.gitStatusIndicator = indicator
  }

  public func setDiffAlgorithm(_ algorithm: DiffAlgorithm) {
    workspace.diffAlgorithm = algorithm
  }

  public func setFileTabLayout(_ layout: FileTabLayout) {
    workspace.fileTabLayout = layout
  }

  public func setFileTabRendering(_ rendering: FileTabRendering) {
    workspace.fileTabRendering = rendering
  }

  public func setFilesPanelMode(_ mode: FilesPanelMode) {
    workspace.filesPanelMode = mode
  }

  public func setChangeScope(_ scope: ChangeScope) {
    workspace.changeScope = scope
  }

  public func setShowsFilesPanel(_ shows: Bool) {
    workspace.showsFilesPanel = shows
  }

  public func setShowsIgnoredFiles(_ shows: Bool) {
    workspace.showsIgnoredFiles = shows
  }

  public func setShowsAllTerminals(_ shows: Bool) {
    workspace.showsAllTerminals = shows
  }

  public func setShortcutOverrides(_ overrides: ShortcutOverrides) {
    workspace.shortcutOverrides = overrides
  }
}
// swiftlint:enable no_grouping_extension
