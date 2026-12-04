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
    // By scalar: a name starting with a combining mark joins the slash before it.
    let scalars = path.unicodeScalars
    let slash = scalars.lastIndex(of: "/")
    name = slash.map { String(Substring(scalars[scalars.index(after: $0)...])) } ?? path
    folder = slash.map { String(Substring(scalars[...$0])) }
    self.matchCount = matchCount
    self.isCollapsed = isCollapsed
  }
}
