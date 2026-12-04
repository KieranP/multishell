extension String {
  private static let breakAllowed: Character = "\u{200B}"
  private static let breakForbidden: Character = "\u{2060}"

  /// A branch named in wrapping text, kept on one line: text otherwise breaks
  /// after a slash or a hyphen, splitting `feature/sidebar-polish`.
  var unbrokenAtSlashesAndHyphens: String {
    inserting { character in
      character == "/" || character == "-" ? Self.breakForbidden : nil
    }
  }

  /// The words `unbrokenAtSlashesAndHyphens` joined, each wanting a line to itself.
  public var unbrokenNames: [String] {
    split(whereSeparator: \.isWhitespace)
      .filter { $0.contains(Self.breakForbidden) }
      .map(Self.init)
  }

  /// The breaks `unbrokenAtSlashesAndHyphens` held back allowed again, for a
  /// name wider than a line, which would otherwise break between two letters.
  public var allowingBreaksInNames: String {
    filter { $0 != Self.breakForbidden }
  }

  /// A caption with a path in it, made to wrap the path only between folders:
  /// a break allowed after each slash and held back after each hyphen.
  public var wrappingPathsAtSlashes: String {
    inserting { character in
      switch character {
      case "/": Self.breakAllowed
      case "-": Self.breakForbidden
      default: nil
      }
    }
  }

  private func inserting(after mark: (Character) -> Character?) -> String {
    var marked = ""
    for character in self {
      marked.append(character)
      if let inserted = mark(character) { marked.append(inserted) }
    }
    return marked
  }
}
