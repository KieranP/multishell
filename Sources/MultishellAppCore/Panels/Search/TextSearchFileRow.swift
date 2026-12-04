import MultishellCore

/// A file on the Search page, over its matching lines.
public struct TextSearchFileRow: Equatable, Sendable {
  public let path: String
  public let name: String
  /// Its folder with a trailing slash, drawn grey after the name; `nil` at the root.
  public let folder: String?
  public let matchCount: Int
  public let isCollapsed: Bool

  init(path: String, matchCount: Int, isCollapsed: Bool) {
    self.path = path
    let (prefix, leaf) = path.splitAtLastSlash
    name = leaf
    folder = prefix.isEmpty ? nil : prefix
    self.matchCount = matchCount
    self.isCollapsed = isCollapsed
  }
}
