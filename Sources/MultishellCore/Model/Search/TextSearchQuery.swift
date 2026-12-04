/// What the panel's Search page looks for in a worktree, the field's text with its
/// toggles and paths; see Docs/design/files/project-search.md.
public struct TextSearchQuery: Codable, Hashable, Sendable {
  public var text = ""
  public var matchesCase = false
  public var matchesWholeWord = false
  public var isRegularExpression = false
  /// Git pathspecs split at spaces, one starting `!` leaving its paths out.
  public var paths = ""

  /// Nothing to look for: no search runs.
  public var isEmpty: Bool { text.isEmpty }

  /// The paths field's words, `!` turned into git's exclude magic.
  public var pathspecs: [String] {
    paths.split(whereSeparator: \.isWhitespace).compactMap { word in
      guard word.hasPrefix("!") else { return String(word) }
      let excluded = word.dropFirst()
      return excluded.isEmpty ? nil : ":(exclude)" + excluded
    }
  }

  public init(
    text: String = "",
    matchesCase: Bool = false,
    matchesWholeWord: Bool = false,
    isRegularExpression: Bool = false,
    paths: String = "",
  ) {
    self.text = text
    self.matchesCase = matchesCase
    self.matchesWholeWord = matchesWholeWord
    self.isRegularExpression = isRegularExpression
    self.paths = paths
  }

  /// Each field on its own, so one a later build writes oddly costs that field alone.
  public init(from decoder: any Decoder) throws {
    let container = try decoder.container(keyedBy: CodingKeys.self)
    text = container.decodeTolerantly(String.self, forKey: .text, or: "")
    matchesCase = container.decodeTolerantly(Bool.self, forKey: .matchesCase, or: false)
    matchesWholeWord = container.decodeTolerantly(Bool.self, forKey: .matchesWholeWord, or: false)
    isRegularExpression = container.decodeTolerantly(
      Bool.self,
      forKey: .isRegularExpression,
      or: false,
    )
    paths = container.decodeTolerantly(String.self, forKey: .paths, or: "")
  }
}
