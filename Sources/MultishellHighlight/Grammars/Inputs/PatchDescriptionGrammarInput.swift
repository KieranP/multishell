/// A patch's description above its first file, as its grammar is given it: a line there
/// starting with a hunk's mark blanked, the grammar reading `- item` and `---` as removed lines.
enum PatchDescriptionGrammarInput {
  /// `diff --git`, `diff -u` and the like, told from a line of prose opening with the word.
  private static let diffCommandOpening = Array("diff -".utf16)
  private static let oldFileOpening = Array("--- ".utf16)
  private static let newFileOpening = Array("+++ ".utf16)
  private static let contextOldFileOpening = Array("*** ".utf16)
  private static let misreadLineMarks = Set("+-<>!".utf16)

  /// The same length in UTF-16, so every node's range is the source's; a diff with no file
  /// header is given unchanged, its lines all hunk lines.
  static func text(from source: String) -> String {
    var units = Array(source.utf16)
    guard let descriptionEnd = firstFileStart(in: units), descriptionEnd > 0 else { return source }
    var isBlanked = false
    var lineStart = 0
    while lineStart < descriptionEnd {
      let lineEnd =
        units[lineStart..<descriptionEnd].firstIndex(of: ASCIIUnits.lineFeed) ?? descriptionEnd
      if misreadLineMarks.contains(units[lineStart]) {
        for index in lineStart..<lineEnd where !ASCIIUnits.lineBreaks.contains(units[index]) {
          units[index] = ASCIIUnits.space
        }
        isBlanked = true
      }
      lineStart = lineEnd + 1
    }
    return isBlanked ? String(decoding: units, as: UTF16.self) : source
  }

  private static func firstFileStart(in units: [UInt16]) -> Int? {
    var lineStart = 0
    while lineStart < units.count {
      let lineEnd = units[lineStart...].firstIndex(of: ASCIIUnits.lineFeed) ?? units.count
      if opensAFile(at: lineStart, nextLineStart: lineEnd + 1, in: units) { return lineStart }
      lineStart = lineEnd + 1
    }
    return nil
  }

  /// A `diff` line, or a unified or context diff's pair of file lines.
  private static func opensAFile(at lineStart: Int, nextLineStart: Int, in units: [UInt16]) -> Bool
  {
    let line = units[lineStart...]
    let nextLine = units[min(nextLineStart, units.count)...]
    return line.starts(with: diffCommandOpening)
      || line.starts(with: oldFileOpening) && nextLine.starts(with: newFileOpening)
      || line.starts(with: contextOldFileOpening) && nextLine.starts(with: oldFileOpening)
  }
}
