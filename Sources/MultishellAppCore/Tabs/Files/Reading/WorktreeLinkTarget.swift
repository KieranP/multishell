import Foundation
import MultishellCore

/// Where a path in a worktree leads once its links are followed: git diffs a
/// link as the path it holds, so a tab shows the file it points at instead.
enum WorktreeLinkTarget {
  /// `nil` where a link anywhere along the path leads out of the worktree or to
  /// nothing; a path with no link along it is itself. Git reads no path past a link.
  static func path(of path: String, in worktree: URL) -> String? {
    guard let inside = worktree.appending(path: path).resolvedComponents(strictlyUnder: worktree)
    else { return nil }
    return hasLink(along: path, in: worktree) ? inside.joined(separator: "/") : path
  }

  private static func hasLink(along path: String, in worktree: URL) -> Bool {
    var url = worktree
    for part in path.split(separator: "/") {
      url.append(path: String(part))
      if (try? url.resourceValues(forKeys: [.isSymbolicLinkKey]))?.isSymbolicLink == true {
        return true
      }
    }
    return false
  }
}
