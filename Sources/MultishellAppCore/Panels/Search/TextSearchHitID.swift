/// A matching line in a worktree's search, which its row and its selection name.
public struct TextSearchHitID: Hashable, Sendable {
  /// Relative to the worktree.
  let path: String
  /// From 1.
  public let line: Int
}
