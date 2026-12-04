import Foundation

/// Reads the `path = …` lines of a `.gitmodules` file, each submodule's folder.
public enum GitModulesParser {
  public static func submodulePaths(in text: String) -> Set<String> {
    Set(
      text.split(whereSeparator: \.isNewline).compactMap { line in
        let parts = line.split(separator: "=", maxSplits: 1)
        guard parts.count == 2,
          parts[0].trimmingCharacters(in: .whitespaces).lowercased() == "path"
        else { return nil }
        let path = configValue(parts[1])
        return path.isEmpty ? nil : path
      }
    )
  }

  /// git config's value syntax: quotes and backslash escapes, a `;` or `#`
  /// outside quotes starting a comment, and whitespace outside quotes trimmed.
  private static func configValue(_ raw: Substring) -> String {
    var value: [Character] = []
    var keptLength = 0
    var isQuoted = false
    var characters = raw.makeIterator()
    while let character = characters.next() {
      switch character {
      case "\"":
        isQuoted.toggle()
        keptLength = value.count

      case "\\":
        guard let escaped = characters.next() else { break }
        value.append(unescaped(escaped))
        keptLength = value.count

      case ";" where !isQuoted, "#" where !isQuoted:
        return String(value.prefix(keptLength))

      case _ where character.isWhitespace && !isQuoted:
        if !value.isEmpty { value.append(character) }

      default:
        value.append(character)
        keptLength = value.count
      }
    }
    return String(value.prefix(keptLength))
  }

  private static func unescaped(_ character: Character) -> Character {
    switch character {
    case "n": "\n"
    case "t": "\t"
    case "b": "\u{8}"
    default: character
    }
  }
}
