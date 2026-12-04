import MultishellCore

/// A worktree's search on the panel's Search page. Runtime state, forgotten
/// with the worktree; see Docs/design/files/project-search.md.
public struct TextSearchState: Equatable, Sendable {
  public internal(set) var query = TextSearchQuery()
  /// `nil` until the first search of a query with text finds a file or ends.
  /// Kept while a search of the next query or of changed files runs.
  var results: TextSearchResults?
  /// From a keystroke until git has answered, its wait included.
  public internal(set) var isSearching = false
  var collapsedPaths: Set<String> = []
  /// The line Up, Down and Return act on.
  public internal(set) var selectedHit: TextSearchHitID?
}
