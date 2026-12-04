import Foundation
import MultishellCore

/// Which of a worktree's folders hold a repository of their own, a `.git` at
/// their top, each folder asked of the disk once. Blocking: run it through `runOnDispatch`.
struct NestedRepositoryFolders {
  private let worktree: URL
  private var holdsRepositoryByFolder: [String: Bool] = [:]

  init(in worktree: URL) {
    self.worktree = worktree
  }

  /// Whether `path` or a folder above it, the worktree's own top left out, holds one.
  mutating func isInNestedRepository(_ path: String) -> Bool {
    var folder = ""
    for part in path.slashSeparatedParts {
      folder = folder.isEmpty ? String(part) : folder + "/" + part
      if holdsRepository(folder) { return true }
    }
    return false
  }

  private mutating func holdsRepository(_ folder: String) -> Bool {
    if let known = holdsRepositoryByFolder[folder] { return known }
    let gitEntry = worktree.appending(path: folder).appending(path: ".git").path
    let holds = FileManager.default.fileExists(atPath: gitEntry)
    holdsRepositoryByFolder[folder] = holds
    return holds
  }
}
