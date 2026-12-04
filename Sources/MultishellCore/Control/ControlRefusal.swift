import Foundation

/// Why the app did not do what a request asked. Data, not words: the
/// helper says each in English, as its output stays (translation.md).
public enum ControlRefusal: Error, Codable, Equatable, Sendable {
  /// The worktree's project has no action of that name in force.
  case actionNotFound(name: String)
  /// The action is the repository's, which has not been trusted.
  case actionNotTrusted(name: String)
  /// Its tab still runs something, its last run or what came after; `--restart` ends it.
  case actionTabOccupied(name: String)
  /// Not on the login shell's PATH, so the tab would open as a plain shell.
  case agentNotInstalled(id: String)
  case agentWorking
  /// The app raised an alert instead; its words, in the app's language.
  case alert(title: String, message: String)
  /// Auto Rename is greyed out for the worktree.
  case autoRenameUnavailable(id: String)
  /// Detached, bare, on the default branch itself, or in a project
  /// with none resolved: its menu offers no Merge from Base.
  case baseUpdateUnavailable(id: String)
  /// A worktree's checks could not be read for a Send, in the tool's words.
  case checksNotRead(id: String, reason: String)
  /// A detached worktree's commits no branch holds, which its removal would
  /// lose; `nil` where git could not count them.
  case commitsOnNoBranch(id: String, count: Int?)
  case debugToolsOff
  /// Not a file the worktree holds that opens as text or an image, which a click beeps at.
  case fileNotOpenable(path: String)
  /// Shut, or showing Search, Review, a pull request's or CI's page, which lists no files.
  case filesPanelListsNoFiles
  /// A file or All changes tab still being read, so a step or find has nothing to act on.
  case fileTabNotRead(id: UUID)
  /// Drawn as an image, which has no lines for arrows or a find bar.
  case fileTabShowsImage(id: UUID)
  /// Drawn as a notice, too large, binary, missing or unreadable, with no arrows or find bar.
  case fileTabShowsNotice(id: UUID)
  /// Shown Rendered, a page that draws none of the file's changes.
  case fileTabShowsRenderedPage(id: UUID)
  /// No git on the login shell's PATH, which every git read needs.
  case gitNotFound
  /// A Send from the pull request page is still under way.
  case handoffUnderWay(id: String)
  case invalidBranchName(String)
  case invalidValue(key: String, value: String)
  /// Greyed out in the menu now, as a click would find it.
  case menuItemDisabled(path: String)
  /// No catalogue agent has the id.
  case noAgent(id: String)
  case noAgentChosen
  /// The file or All changes tab's view has no change that way, as its arrow is greyed.
  case noChangeThatWay(id: UUID)
  /// The Files panel lists no folder at that path.
  case noFilesFolder(path: String)
  /// A find step asked of a pane, file or All changes tab whose bar is down.
  case noFindBar(id: UUID)
  /// A find with nothing to find: a pane's engine takes empty text as the end.
  case noFindText(id: UUID)
  /// A worktree with no tabs, so no groups to size.
  case noGroups(id: String)
  /// No Hidden row under the project, as none of its worktrees is hidden.
  case noHiddenWorktrees(id: String)
  /// A key the helper would have refused, from a client that did not ask it.
  case noKey(name: String)
  case noMenuItem(path: String)
  case noPane(id: UUID)
  case noProject(id: String)
  /// Project settings asked for with no project named, shown or selected.
  case noProjectChosen
  /// The directory a request came from is in no project or worktree.
  case noProjectHolding(path: String)
  /// The worktree has no live pane with an agent, or not the one named.
  case noRecipient(id: String)
  /// `--removed` on lines that hold no removed line, which are the file on disk's.
  case noRemovedLines(path: String)
  /// The file's tab holds no such lines on that side.
  case noReviewLines(path: String)
  /// No file tab of the worktree shows the file.
  case noReviewTab(path: String)
  /// The worktree's row draws no glyph for the page, having nothing on it.
  case noServicePage(ServicePage, id: String)
  case noSetting(key: String)
  /// Not a page of the settings shown, whose own `pages` are named.
  case noSettingsPage(ControlSettingsPage, pages: [ControlSettingsPage])
  /// The tab's pane tree has no split at that path.
  case noSplit(id: UUID, path: [Int])
  /// The quick switcher lists no row to choose.
  case noSwitcherRow
  /// A scope the quick switcher has no button for, beside the words of those it has.
  case noSwitcherScope(name: String, scopes: [String])
  case noTab(id: UUID)
  /// No worktree's tabs are on screen: none selected, or a cover over them.
  case nothingInView
  /// No alert, dialog, sheet, quick switcher or name field is up to dismiss.
  case nothingPresented
  /// Nothing checked and unsent; the CI page reads its run's jobs only while shown.
  case nothingToHandoff(ServicePage, id: String)
  /// Review holds no comment waiting to be sent.
  case nothingToSend(id: String)
  /// The main window is closed, so there is nothing to size or draw.
  case noWindow
  case noWorktree(id: String)
  /// Move Tab to New Group on a group's only tab, which has no group to leave.
  case onlyTabInGroup(id: UUID)
  /// Its shell has not started: its worktree has never been shown.
  case paneNotLive(id: UUID)
  /// A cherry-pick, revert or `git am` stopped partway there, which no update starts over.
  case pickingCommits(id: String)
  /// A project moved beside itself, which moves nothing.
  case projectBesideItself(id: String)
  /// The project's folder is gone, so git listed nothing.
  case projectFolderMissing(id: String)
  /// New Project took the path but no project holds it, and raised no alert.
  case projectNotAdded(path: String)
  /// A project row chosen whose project has no worktree to show.
  case projectWithNoWorktree(id: String)
  /// The quick switcher went down while the request waited on it.
  case quickSwitcherClosed
  /// The pre-delete hook refused, in its own words; the worktree stays.
  case removalVetoed(id: String, message: String)
  /// The app did what was asked but could not write its answer down.
  case replyNotEncoded
  /// A rebase would rewrite commits the remote holds.
  case rewritesPushedBranch(id: String)
  /// Off screen, or not yet drawn, so there is nothing to capture.
  case screenshotFailed
  /// The Search page's text was cleared, or its worktree went, before git answered.
  case searchCancelled
  /// `debug services stand-in` was given JSON it cannot read: where, and why.
  case serviceStandInUnreadable(reason: String)
  /// A share leaving a pane or group narrower than a drag would, in points.
  case shareBelowMinimum(points: Double)
  /// A step asked while the tab's view has yet to take the one before it.
  case stepNotYetTaken(id: UUID)
  /// The row chosen leads to a worktree, tab or pane gone since it was listed.
  case switcherRowGone
  /// A tab moved onto the worktree it is already in.
  case tabAlreadyThere(id: UUID)
  /// A tab moves only beside another of its own worktree's.
  case tabInAnotherWorktree(id: UUID)
  /// The store refused the move with the tab and its group still there.
  case tabNotMoved(id: UUID)
  /// Not in front in its group, or its worktree out of view: what a file or All
  /// changes tab's bar does needs its view.
  case tabNotShown(id: UUID)
  /// A file tab, which keeps its file's name and has no panes.
  case tabShowsAFile(id: UUID)
  /// An All changes tab, which has no panes and no one file.
  case tabShowsAllChanges(id: UUID)
  /// A terminal tab, which has no file's bar to step or find in.
  case tabShowsNoFile(id: UUID)
  /// A worktree's review threads could not be read for a Send, in the tool's words.
  case threadsNotRead(id: String, reason: String)
  /// Never stashed, so a merge or rebase over them is refused; as status prints each.
  case uncommittedChanges(id: String, changes: [String])
  /// A merge or rebase is stopped partway there, the app's or anyone's.
  case unfinishedUpdate(id: String, method: UpdateMethod)
  /// The app is busy with the base there: its checks, the fetch, the update or an Abort.
  case updateUnderWay(id: String)
  /// A panel width a drag could not reach, in points.
  case widthOutOfRange(minimum: Double, maximum: Double)
  /// Open but behind another window or on another Space, where nothing reads a
  /// file or All changes tab, or the panel.
  case windowCovered
  /// Sized there, the window shrinks inside the full-screen space.
  case windowInFullScreen
  /// In the Dock: nothing reads a file or All changes tab, or the panel, and it takes no size.
  case windowMinimized
  /// The create ended with no worktree and no alert, as a Cancel does.
  case worktreeNotCreated
  /// The project's main checkout, which keeps the project a row.
  case worktreeNotHideable(id: String)
  /// The worktree is being created or removed, holds a failed stage until its
  /// Dismiss, or its directory is gone.
  case worktreeNotReady(id: String)
  /// The main checkout or a bare repository, which only removing the
  /// project takes away.
  case worktreeNotRemovable(id: String)
  /// The removal ended with the worktree still listed and no alert.
  case worktreeNotRemoved(id: String)
  /// A share count other than the split's or the worktree's groups'.
  case wrongShareCount(expected: Int)
}
