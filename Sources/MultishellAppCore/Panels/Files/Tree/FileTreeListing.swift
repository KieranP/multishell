import Foundation
import MultishellGitKit

/// A worktree's paths as a tree, the costly half of `FileTree`: built again
/// only when a listing moved or a path was added or deleted, not for an edit.
struct FileTreeListing: Sendable {
  /// What a listing is built from; a status whose counts alone moved keeps it.
  struct Key: Equatable, Sendable {
    private let tracked: TrackedFiles
    fileprivate let untrackedPaths: [String]
    private let submodules: [String: TrackedFiles]
    private let submoduleUntrackedPaths: [String: [String]]
    private let ignoredEntries: [String]
    private let ignoredFolderEntries: [String: [IgnoredFolderEntry]]
    /// A deleted file is listed by its change once the index no longer has it;
    /// a modified one is in the tracked list unless past its cap.
    fileprivate let changedPathsTrackedMayLack: Set<String>
    /// Those of them no other list holds: an added path is tracked or untracked.
    private let changedPathCountBeyondTheLists: Int

    /// Every path a listing builds from, what its build costs.
    var pathCount: Int {
      tracked.paths.count + untrackedPaths.count + ignoredEntries.count
        + submodules.values.reduce(0) { $0 + $1.paths.count }
        + submoduleUntrackedPaths.values.reduce(0) { $0 + $1.count }
        + ignoredFolderEntries.values.reduce(0) { $0 + $1.count }
        + changedPathCountBeyondTheLists
    }

    init(_ sources: FileTreeSources) {
      tracked = sources.tracked
      untrackedPaths = sources.status?.untrackedPaths ?? []
      submodules = sources.submodules.mapValues(\.tracked)
      submoduleUntrackedPaths = sources.submodules.mapValues { $0.status?.untrackedPaths ?? [] }
      ignoredEntries = sources.ignoredEntries
      ignoredFolderEntries = sources.ignoredFolderEntries
      let isCapped = sources.tracked.isCapped
      let lacked = FileTree.statusChanges(in: sources).filter { isCapped || $0.kind != .modified }
      changedPathsTrackedMayLack = Set(lacked.map(\.path))
      changedPathCountBeyondTheLists = lacked.count { $0.kind != .added }
    }
  }

  /// What a panel draws while its first large listing is built.
  static let empty = Self(FileTreeSources(), key: Key(FileTreeSources()))

  let key: Key
  /// What building it took off the main actor, which paces the reads that move it.
  var buildCost = Duration.zero
  let roots: [FileTree.Node]
  let filePaths: [String]
  /// `filePaths` folded once, so a filter folds only its own text.
  let foldedFilePaths: [String]
  let ignoredFiles: Set<String>
  let notCheckedOutFiles: Set<String>
  let repositories: Set<String>
  /// The submodules and ignored folders read from disk, listed only open.
  let readFolders: Set<String>

  init(_ sources: FileTreeSources, key: Key) {
    self.key = key
    let tracked = sources.tracked
    var files = Set(tracked.paths)
    files.formUnion(key.untrackedPaths)
    files.formUnion(key.changedPathsTrackedMayLack)
    for (folder, submodule) in sources.submodules {
      let inside = submodule.tracked.paths + (submodule.status?.untrackedPaths ?? [])
      files.formUnion(inside.map { folder + "/" + $0 })
    }
    var notCheckedOut = tracked.notCheckedOutPaths
    // An opened submodule's own submodules open in turn, as the worktree's do.
    var submodulePaths = tracked.submodulePaths
    for (folder, submodule) in sources.submodules {
      notCheckedOut.formUnion(submodule.tracked.notCheckedOutPaths.map { folder + "/" + $0 })
      submodulePaths.formUnion(submodule.tracked.submodulePaths.map { folder + "/" + $0 })
    }
    notCheckedOutFiles = notCheckedOut
    readFolders = Set(sources.submodules.keys).union(sources.ignoredFolderEntries.keys)
    repositories = submodulePaths.union(
      files.filter { $0.hasSuffix("/") }.map { String($0.dropLast()) }
    )
    let ignored = Self.ignoredFilesAndFolders(sources)
    let listedByGit = files.map { $0.hasSuffix("/") ? String($0.dropLast()) : $0 }
    // A file untracked into an ignored folder is both a change and on disk there.
    let paths = Array(Set(listedByGit).union(ignored.files))
    filePaths = paths.sorted()
    foldedFilePaths = filePaths.map(\.foldedForMatching)
    ignoredFiles = Set(ignored.files)
    roots = FileTree.build(
      paths + ignored.folders,
      folders: repositories.union(ignored.folders),
      repositories: repositories,
      ignored: Set(ignored.files + ignored.folders),
    )
  }

  /// Ignored files, and folders whose entries are not listed until opened.
  private static func ignoredFilesAndFolders(
    _ sources: FileTreeSources
  ) -> (files: [String], folders: [String]) {
    var files: [String] = []
    var folders: [String] = []
    for entry in sources.ignoredEntries {
      if entry.hasSuffix("/") {
        folders.append(String(entry.dropLast()))
      } else {
        files.append(entry)
      }
    }
    for (folder, entries) in sources.ignoredFolderEntries {
      for entry in entries {
        let path = folder + "/" + entry.name
        if entry.isFolder { folders.append(path) } else { files.append(path) }
      }
    }
    return (files, folders)
  }
}
