/// A file's matching lines, in line order.
public struct TextSearchFileHits: Hashable, Sendable {
  /// Relative to the worktree.
  public let path: String
  public internal(set) var hits: [TextSearchHit]

  public var matchCount: Int { hits.reduce(0) { $0 + $1.matchCount } }

  /// The lines whose matches fit within `limit`, a line never split.
  public func cut(toMatches limit: Int) -> Self {
    var kept = 0
    let hits = hits.prefix { hit in
      kept += hit.matchCount
      return kept <= limit
    }
    return Self(path: path, hits: Array(hits))
  }

  /// With a later piece of the same file's lines, as the parser hands a long one back.
  public func appending(_ piece: Self) -> Self {
    Self(path: path, hits: hits + piece.hits)
  }
}
