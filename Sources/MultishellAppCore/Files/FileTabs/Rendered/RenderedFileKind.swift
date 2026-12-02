import MultishellCore

/// A file a tab can draw as GitHub does beside its source; see
/// Docs/design/files/rendered-tabs.md.
public enum RenderedFileKind: String, Sendable {
  case markdown
  case svg

  /// By extension in any case, as GitHub picks its Preview.
  init?(path: String) {
    let name = path.lastSlashSeparatedPart
    guard let dot = name.lastIndex(of: "."), dot != name.startIndex else { return nil }
    switch name[name.index(after: dot)...].lowercased() {
    case "markdown", "md": self = .markdown
    case "svg": self = .svg
    default: return nil
    }
  }
}
