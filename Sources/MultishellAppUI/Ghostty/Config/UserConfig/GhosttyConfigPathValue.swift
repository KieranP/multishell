import Foundation
import MultishellCore

/// A path a line sets, read as Ghostty's path parser reads it.
struct GhosttyConfigPathValue {
  /// A `?` quiets a missing file.
  let isOptional: Bool
  let path: String

  /// Whether Ghostty reads it against the directory of the file naming it.
  var isRelative: Bool {
    !path.hasPrefix("~/") && path.utf8.first != UInt8(ascii: "/")
  }

  /// A `?` and quotes either side of it: Ghostty unquotes the line before its
  /// path parser reads the `?` and unquotes again, so `"?x"` and `?"x"` name x.
  init?(of line: Substring) {
    guard let value = GhosttyConfigLine.setting(of: line)?.value else { return nil }
    let afterMark = value.removingPrefix("?")
    path = GhosttyConfigLine.unquoted(afterMark ?? value)
    isOptional = afterMark != nil
    guard !path.isEmpty else { return nil }
  }

  func url(from directory: URL, home: URL) -> URL {
    if let inHome = path.removingPrefix("~/") { return home.appendingPathComponent(inHome) }
    if !isRelative { return URL(fileURLWithPath: path) }
    return directory.appendingPathComponent(path)
  }
}
