import Foundation
import MultishellCore
import MultishellGitKit

extension AppModel {
  /// How long a burst of changes is given to settle before git reads it: one
  /// checkout or save writes several files.
  static var changeSettleDelay: Duration { .milliseconds(250) }

  /// A watcher tick. git's records are compared frontmost or not, as a new
  /// worktree is a row; badges are read frontmost only, as the poll's are.
  func noteFileChanges(_ changed: [URL]) async {
    let (projects, worktrees, gitDirectories) =
      (workspace.projects, workspace.worktrees, commonGitDirectories)
    var targets = fileChangeTargets(changed)
    if targets.hasThemeChanges { await reloadThemes() }
    noteFileTabChanges(targets)
    noteAllChangesTabChanges(targets)
    noteFilesPanelChanges(targets)
    await refreshProjectsIfChanged(withGitDirectoryChanges: targets.projectsWithGitDirectoryChanges)
    // Again only where the awaits changed what a change is matched against;
    // see worktrees/watching-and-status-reads.md for its cost.
    if workspace.projects != projects || workspace.worktrees != worktrees
      || commonGitDirectories != gitDirectories
    {
      targets = fileChangeTargets(changed)
    }
    forgetIgnoreVerdicts(changedBy: targets)
    if platform.isActive { await readFrontmostGitChanges(targets) }
    // Last, so no badge waits on its ignore check.
    await noteTextSearchChanges(targets)
  }

  /// Statuses, branches and shared settings, read only while the app is in front.
  private func readFrontmostGitChanges(_ targets: FileChangeTargets) async {
    let onSidebar = sidebarRowIDs()
    for worktree in workspace.worktrees
    where targets.mayHaveChangedStatus(of: worktree)
      && isStatusWanted(worktree, onSidebar: onSidebar)
    {
      if targets.projectsWithGitChanges.contains(worktree.projectID) {
        scheduleStatusRefresh(of: worktree.id)
      } else {
        let changes = targets.fileChangesByWorktree[worktree.id] ?? []
        await scheduleStatusRefreshUnlessIgnored(changes, in: worktree)
      }
    }
    for id in targets.projectsWithGitChanges { scheduleBranchScan(of: id) }
    for project in workspace.projects
    where targets.projectsWithSharedSettingsChanges.contains(project.id) {
      await refreshSharedSettingsIfChanged(project)
    }
  }

  /// One git a worktree at a time, what changes meanwhile pooled for the next: a tree being
  /// deleted ran the app out of descriptors; see worktrees/watching-and-status-reads.md.
  private func scheduleStatusRefreshUnlessIgnored(
    _ paths: [String],
    in worktree: Worktree,
  ) async {
    guard changesAwaitingIgnoreCheck[worktree.id] == nil else {
      changesAwaitingIgnoreCheck[worktree.id]?.formUnion(paths)
      return
    }
    var paths = paths
    while !paths.isEmpty {
      changesAwaitingIgnoreCheck[worktree.id] = []
      if isBeingWritten(worktree.id) {
        // Unasked, so what git said of the files being replaced may no longer hold.
        forgetIgnoreVerdicts(of: [worktree.id])
        scheduleStatusRefresh(of: worktree.id)
      } else if await hasChangesGitDoesNotIgnore(paths, in: worktree) {
        scheduleStatusRefresh(of: worktree.id)
      }
      paths = Array(changesAwaitingIgnoreCheck[worktree.id] ?? [])
    }
    changesAwaitingIgnoreCheck[worktree.id] = nil
  }

  func fileChangeTargets(_ changed: [URL]) -> FileChangeTargets {
    FileChangeTargets(
      changed: changed,
      projects: workspace.projects,
      gitDirectories: commonGitDirectories,
      worktrees: workspace.worktrees,
      themesDirectory: themesDirectory,
    )
  }

  /// Whether any change lies outside what git ignores, so `npm install` filling
  /// `node_modules` reads no status. git is asked once per directory.
  func hasChangesGitDoesNotIgnore(_ paths: [String], in worktree: Worktree) async -> Bool {
    guard let coordinator else { return true }
    guard !paths.contains(FileChangeTargets.wholeWorktree) else { return true }
    var verdicts = ignoreVerdicts[worktree.id] ?? IgnoreVerdicts()
    while true {
      let notIgnored = paths.filter { verdicts.isIgnored($0) == false }
      if !notIgnored.isEmpty {
        // A directory swapped in arrives as its parent alone, with no word of
        // the `.gitignore` it brought, so what lies under it is asked afresh.
        ignoreVerdicts[worktree.id]?.forget(below: Set(notIgnored))
        return true
      }
      let unasked = verdicts.unasked(on: paths)
      guard !unasked.isEmpty else { return false }
      let rulesAsked = ignoreRuleChanges[worktree.id]
      guard let ignored = await coordinator.git.ignoredPaths(unasked, in: worktree.folder) else {
        return true
      }
      guard workspace.worktree(worktree.id) != nil else { return false }
      verdicts.record(asked: unasked, ignored: ignored)
      // A directory-only pattern matches nothing while the directory is gone,
      // either way: `node_modules/` reads not ignored, `!/gen/` ignored.
      let worktreePath = worktree.folder
      let present = await runOnDispatch {
        unasked.filter { path in
          FileManager.default.fileExists(atPath: worktreePath.appending(path: path).path)
        }
      }
      guard ignoreRuleChanges[worktree.id] == rulesAsked else { return true }
      ignoreVerdicts[worktree.id, default: IgnoreVerdicts()].record(
        asked: present,
        ignored: ignored,
      )
    }
  }

  /// A `.gitignore` changed, or the project's git state did: `info/exclude`,
  /// or the index taking a file forced in under an ignored directory.
  private func forgetIgnoreVerdicts(changedBy targets: FileChangeTargets) {
    forgetIgnoreVerdicts(
      of: workspace.worktrees.filter { worktree in
        targets.worktreesWithIgnoreRuleChanges.contains(worktree.id)
          || targets.projectsWithGitChanges.contains(worktree.projectID)
      }.map(\.id)
    )
  }

  /// Every worktree's, and any kept for one gone while git was being asked.
  func forgetEveryIgnoreVerdict() {
    forgetIgnoreVerdicts(of: workspace.worktrees.map(\.id))
    ignoreVerdicts = [:]
  }

  /// What git said these worktrees ignore, and any answer it is still giving.
  private func forgetIgnoreVerdicts(of ids: [Worktree.ID]) {
    for id in ids {
      ignoreVerdicts[id] = nil
      ignoreRuleChanges[id, default: 0] += 1
    }
  }
}
