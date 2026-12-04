/// How a Markdown or SVG tab draws its file: as text with its changes, or as GitHub
/// draws it; one saved choice for every such tab, so raw values never change.
public enum FileTabRendering: String, Codable, Hashable, Sendable {
  case rendered
  case source

  static let `default` = Self.source
}
