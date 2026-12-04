import Foundation

/// One request from the command line, answered on its own connection; a
/// project or worktree named by its `ControlID`. Cases are only ever added.
public enum ControlRequest: Codable, Equatable, Sendable {
  case addProject(path: String)
  /// A comment on lines of a file shown in one of the worktree's tabs, as its composer adds one.
  case addReviewComment(ReviewCommentOrder)
  /// Auto Rename, started; the row says when it is done.
  case autoRenameWorktree(id: String)
  /// Clear Status on one pane.
  case clearPaneState(id: UUID)
  /// Review's Clear sent, or every comment where `sentOnly` is false.
  case clearReviewComments(worktree: String?, sentOnly: Bool)
  case clearTabState(id: UUID)
  case clearWorktreeState(id: String)
  case closePane(id: UUID, force: Bool)
  case closeTab(id: UUID, force: Bool)
  /// The newest `last` git runs, each on its own.
  case debugGitRuns(last: Int)
  case debugMemory
  /// The banners posted and the Dock badge, as the app logged posting them.
  case debugNotifications
  case debugSamples(last: Int)
  /// The newest `last` samples summed up: each reading's least, mean and most.
  case debugSummary(last: Int)
  case describePane(id: UUID)
  /// The tab and its panes as laid out, each on-screen one's frame in points.
  case describeTab(id: UUID)
  /// The worktree with the git status its row shows and any stage under way.
  case describeWorktree(id: String)
  /// The alert, dialog, sheet or field on top, as its Cancel would.
  case dismissPresentation
  case fetchProject(id: String)
  /// The Files panel's filter field, on the worktree it lists.
  case filterFiles(text: String)
  case filterSidebar(text: String)
  /// The find bar over a file or All changes tab on screen.
  case findInFileTab(id: UUID, action: FindBarAction)
  case findInPane(id: UUID, action: FindBarAction)
  case hideView(ControlView)
  case info
  /// The worktree's actions as its play button lists them, those waiting on trust too.
  case listActions(worktree: String)
  /// The Agents board's columns and cards, as it would draw them now.
  case listBoard
  /// The Files panel's rows as drawn.
  case listFiles
  /// Every item of the menu bar, by its titles from the bar down.
  case listMenuItems
  case listProjects
  case listReviewComments(worktree: String?)
  /// The sidebar's rows as drawn: filtered, ordered, collapsed.
  case listSidebar
  /// `nil` lists every worktree's.
  case listTabs(worktree: String?)
  case listWorktrees(project: String?)
  /// A name put into the next debug sample and the signpost log.
  case markDebugSample(name: String)
  case moveProject(id: String, placement: ProjectPlacement, anchor: String)
  case moveTab(id: UUID, placement: WorkspaceTab.Placement, anchor: UUID)
  case moveTabToNewGroup(id: UUID)
  /// A terminal tab onto another worktree's row, shells and all.
  case moveTabToWorktree(id: UUID, worktree: String)
  case newTab(NewTabOrder)
  case newWorktree(NewWorktreeOrder)
  /// The worktree's All changes tab, as the Changes page's button opens it.
  case openAllChangesTab(worktree: String)
  /// A file of the worktree as a tab, as a click on its Files panel row.
  case openFileTab(worktree: String, path: String)
  /// Text put in as a paste, bracketed where the program asked.
  case pasteIntoPane(id: UUID, text: String)
  /// A menu item by its titles, as a click on it.
  case performMenuItem(path: [String])
  case pressKeys(id: UUID, keys: [ControlKey])
  case quickSwitcher(QuickSwitcherOrder)
  case quit(force: Bool)
  /// `nil` reads every key.
  case readGlobalSettings(key: String?)
  case readPane(id: UUID, includingScrollback: Bool)
  case readProjectSettings(project: String, key: String?)
  case refreshProject(id: String)
  case removeProject(id: String, force: Bool)
  case removeWorktree(WorktreeRemovalOrder)
  /// `nil` hands the title back to the shell.
  case renameTab(id: UUID, title: String?)
  /// `nil` hands the name back to the branch.
  case renameWorktree(id: String, name: String?)
  /// A state for the pane its session names, as a hook reporting it would.
  case reportPaneState(SessionStateReport)
  /// A worktree's groups' shares of the width, left to right.
  case resizeGroups(worktree: String, shares: [Double])
  /// The shares of the split at `path` down the tab's pane tree, `[]` its root.
  case resizeSplit(tab: UUID, path: [Int], shares: [Double])
  case resizeWindow(width: Double, height: Double)
  /// An action run in the worktree, as its play menu runs it; `restart` stops
  /// what still runs in its tab rather than asking, a working agent only `force`d.
  case runAction(worktree: String, name: String, restart: Bool, force: Bool)
  /// The main window as drawn, or one pane, as a PNG screenshot.
  case screenshot(pane: UUID?)
  /// The Search page's query on the worktree in view, answered once git has.
  case searchFiles(TextSearchQuery)
  case selectPane(id: UUID)
  case selectTab(id: UUID)
  case selectWorktree(id: String)
  /// The CI page's Send: the newest run's checked failures, to the agent pane
  /// named, else the one its picker shows.
  case sendCIFailures(worktree: String?, to: UUID?)
  /// The pull request page's Send: its checked checks and threads, or one kind alone.
  case sendPullRequestFeedback(
    worktree: String?,
    to: UUID?,
    includesChecks: Bool,
    includesThreads: Bool,
  )
  /// Review's Send: to the agent pane named, else the one its picker shows.
  case sendReview(worktree: String?, to: UUID?)
  case setDebugInfo(shown: Bool)
  case setDebugTools(enabled: Bool)
  /// A folder of the Files panel's list opened or shut, as its chevron does.
  case setFilesFolderExpanded(path: String, expanded: Bool)
  case setFullScreen(on: Bool)
  /// The Hidden row's chevron under the project.
  case setHiddenSectionExpanded(id: String, expanded: Bool)
  case setPanelWidth(ResizablePanel, width: Double)
  case setProjectExpanded(id: String, expanded: Bool)
  /// The settings window as drawn, its title bar included, as a PNG screenshot.
  case settingsScreenshot
  /// Hide Worktree or Show Worktree in its actions menu.
  case setWorktreeHidden(id: String, hidden: Bool)
  /// A row's pull request or CI glyph clicked; `nil` is the worktree in view's.
  case showServicePage(ServicePage, worktree: String?)
  /// The settings window turned to a page of All Projects or, `inProject`, of
  /// the project named, else the one shown, else the selection's.
  case showSettingsPage(ControlSettingsPage, inProject: Bool, project: String?)
  /// `project` names the one project settings shows.
  case showView(ControlView, project: String?)
  /// A split running a shell, an agent or a command, on a tab out of view where named.
  case splitPane(SplitPaneOrder)
  /// Pull requests and CI runs answered from this JSON in place of the
  /// tools, until a `nil` hands back to them.
  case standInServices(json: String?)
  /// A file or All changes tab's bar arrow, to the next or previous change.
  case stepToChange(tab: UUID, direction: CycleDirection)
  case typeIntoPane(id: UUID, text: String, pressingReturn: Bool)
  /// Merge from Base or Rebase onto Base, answered once it ends or stops on conflicts.
  case updateWorktree(WorktreeUpdateOrder)
  case writeGlobalSetting(key: String, value: String)
  case writeProjectSetting(project: String, key: String, value: String)

  /// The wire's one object a line: the version beside the request, which
  /// a report never holds, so neither parses as the other.
  private struct Envelope: Codable {
    enum CodingKeys: String, CodingKey {
      case request
      case version = "v"
    }

    let version: Int
    let request: ControlRequest
  }

  public static let protocolVersion = 1

  /// `nil` for anything else: a report, a stray line, or a request from a
  /// newer helper, whose cases may mean something else by now.
  public static func parse(_ line: String) -> Self? {
    guard let trimmed = line.trimmedOfAllWhitespaceOrNil,
      let envelope = try? JSONDecoder().decode(Envelope.self, from: Data(trimmed.utf8)),
      envelope.version <= protocolVersion
    else { return nil }
    return envelope.request
  }

  public func encodedLine() throws -> String {
    try JSONEncoder.socketLine(Envelope(version: Self.protocolVersion, request: self))
  }
}
