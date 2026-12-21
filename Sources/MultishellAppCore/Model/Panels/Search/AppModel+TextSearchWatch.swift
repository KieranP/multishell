import Foundation
import MultishellCore
import MultishellGitKit

/// The Search page searched again as its worktree's files change; see
/// Docs/design/files/project-search.md.
extension AppModel {
  private static func isInGitDirectory(_ path: String) -> Bool {
    path.split(separator: "/").contains(".git")
  }

  /// A search on screen runs again; any other is marked stale, run again once shown.
  /// A build writing what git ignores searches nothing again.
  func noteTextSearchChanges(_ targets: FileChangeTargets) async {
    for (id, state) in textSearchStates where !state.query.isEmpty {
      guard let worktree = workspace.worktree(id),
        isTextSearchOnScreen(id) || !staleTextSearches.contains(id)
      else { continue }
      // git's own files, a nested repository's too, hold nothing searched: a
      // prompt's `git status` writes them on every command.
      let changed = (targets.fileChangesByWorktree[id] ?? []).filter { !Self.isInGitDirectory($0) }
      // git may read a listed file's folder as ignored once the file has left the index.
      if let results = state.results, changed.contains(where: results.listsFile(atOrUnder:)) {
        rerunTextSearchOrMarkItStale(of: id)
        continue
      }
      let changes = TextSearchChanges(
        paths: Set(changed),
        hasGitMoved: targets.projectsWithGitChanges.contains(worktree.projectID),
        begunSearch: textSearchesBegun[id],
      )
      await searchAgainUnlessIgnored(changes, in: worktree)
    }
  }

  /// One check a worktree at a time, as the status read's; see
  /// Docs/design/worktrees/watching-and-status-reads.md.
  private func searchAgainUnlessIgnored(
    _ changes: TextSearchChanges,
    in worktree: Worktree,
  ) async {
    let id = worktree.id
    guard textSearchChangesAwaitingCheck[id] == nil else {
      textSearchChangesAwaitingCheck[id]?.add(changes)
      return
    }
    var changes = changes
    while !changes.paths.isEmpty || changes.hasGitMoved {
      let begun = changes.begunSearch
      textSearchChangesAwaitingCheck[id] = TextSearchChanges(begunSearch: begun)
      await weigh(changes, in: worktree)
      let waiting = textSearchChangesAwaitingCheck[id] ?? TextSearchChanges()
      guard waiting.begunSearch == textSearchesBegun[id],
        isTextSearchOnScreen(id) || !staleTextSearches.contains(id)
      else { break }
      changes = waiting
    }
    textSearchChangesAwaitingCheck[id] = nil
  }

  private func weigh(_ changes: TextSearchChanges, in worktree: Worktree) async {
    let id = worktree.id
    let changed = Array(changes.paths)
    let searched =
      changed.isEmpty ? [] : await changesOutsideNestedRepositories(changed, in: worktree)
    let ignoredBefore = changes.hasGitMoved ? await pruneKeptIgnoredChanges(in: worktree) : []
    guard !searched.isEmpty || !ignoredBefore.isEmpty else { return }
    // A file forced in under an ignored folder reads as not ignored: the
    // verdicts were dropped when git moved, and check-ignore skips tracked files.
    let isAllIgnored = await !hasChangesGitDoesNotIgnore(searched + ignoredBefore, in: worktree)
    guard workspace.worktree(id) != nil, textSearchesBegun[id] == changes.begunSearch
    else { return }
    if isAllIgnored {
      keepIgnoredChanges(searched, of: id)
    } else {
      rerunTextSearchOrMarkItStale(of: id)
    }
  }

  /// None in a submodule, `submodule.recurse` off, nor in a nested repository, which
  /// `--untracked` skips. Submodules from `.gitmodules`, as the index takes a git run.
  private func changesOutsideNestedRepositories(
    _ changed: [String],
    in worktree: Worktree,
  ) async -> [String] {
    let root = worktree.folder
    return await runOnDispatch {
      let modules = try? String(contentsOf: root.appending(path: ".gitmodules"), encoding: .utf8)
      let submodules = modules.map(GitModulesParser.submodulePaths(in:)) ?? []
      var nested = NestedRepositoryFolders(in: root)
      return changed.filter { path in
        !submodules.contains { path == $0 || path.isPath(under: $0) }
          && !nested.isInNestedRepository(path)
      }
    }
  }

  /// Run again where the page shows it, else left to run once it does.
  func rerunTextSearchOrMarkItStale(of id: Worktree.ID) {
    guard workspace.worktree(id) != nil else { return }
    if isTextSearchOnScreen(id) {
      rerunTextSearch(of: id)
    } else {
      staleTextSearches.insert(id)
    }
  }

  /// The page coming on screen: a search marked stale while it was away runs again.
  func rerunTextSearchIfStale(of id: Worktree.ID) {
    guard shownFilesPanelMode == .search, platform.isWorkspaceWindowVisible,
      staleTextSearches.remove(id) != nil
    else { return }
    rerunTextSearch(of: id)
  }

  /// Each by the top folder git ignores it under, which `check-ignore` reads as
  /// not ignored once the index holds a file in it: one path for a whole install.
  private func keepIgnoredChanges(_ changed: [String], of id: Worktree.ID) {
    let verdicts = ignoreVerdicts[id]
    let folders = changed.map { verdicts?.shallowestIgnoredPath(leadingTo: $0) ?? $0 }
    ignoredChangesSinceTextSearch[id, default: []].formUnion(folders)
  }

  /// Drops the kept changes gone from disk and returns the rest: a deleted folder holds
  /// nothing to search, and git no longer matches a pattern such as `built/` against it.
  private func pruneKeptIgnoredChanges(in worktree: Worktree) async -> [String] {
    guard let kept = ignoredChangesSinceTextSearch[worktree.id], !kept.isEmpty else { return [] }
    let root = worktree.folder
    let gone = await runOnDispatch {
      kept.filter { !FileManager.default.fileExists(atPath: root.appending(path: $0).path) }
    }
    // A search begun during the await cleared the set; it is not brought back.
    ignoredChangesSinceTextSearch[worktree.id]?.subtract(gone)
    return Array(kept.subtracting(gone))
  }

  private func isTextSearchOnScreen(_ id: Worktree.ID) -> Bool {
    isFilesPanelOnScreen && shownFilesPanelMode == .search && filesPanelWorktree?.id == id
      && platform.isWorkspaceWindowVisible
  }
}
