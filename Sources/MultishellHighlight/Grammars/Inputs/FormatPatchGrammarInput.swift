/// A `git format-patch` email as its grammar is given it, each email's header, message and
/// signature blanked: the grammar reads a message's `- item` and the `-- ` as removed lines.
enum FormatPatchGrammarInput {
  /// The mbox line every format-patch email opens with; a hunk's lines never start with it.
  private static let emailOpening = Array("From ".utf16)
  private static let diffOpening = Array("diff --git ".utf16)
  /// The fixed date git's `From <sha>` line carries, which no real mailbox writes.
  private static let gitsMboxDate = Array(" Mon Sep 17 00:00:00 2001".utf16)
  private static let signatureSeparator = Array("-- ".utf16)
  private static let hunkLineMarks = Set(" +-\\@".utf16)
  /// `--attach` parts close on `--------------<version>--` and write no `-- ` signature.
  private static let mimeBoundaryOpening = Array(String(repeating: "-", count: 14).utf16)
  private static let dash = UInt16(UInt8(ascii: "-"))

  /// The same length in UTF-16, so every node's range is the source's.
  static func text(from source: String) -> String {
    guard source.utf16.starts(with: emailOpening) else { return source }
    var units = Array(source.utf16)
    // An mbox of plain diffs has no `diff --git` line to end the blanking at; a cover letter
    // has none either, and its git date marks it.
    guard holdsAGitDiffLine(units) || opensWithGitsMboxLine(units) else { return source }
    for line in linesOutsideTheDiff(units) {
      for index in line where !ASCIIUnits.lineBreaks.contains(units[index]) {
        units[index] = ASCIIUnits.space
      }
    }
    return String(decoding: units, as: UTF16.self)
  }

  /// Read in full before any is blanked: a write while a line's slice is alive copies the array.
  private static func linesOutsideTheDiff(_ units: [UInt16]) -> [Range<Int>] {
    var lines: [Range<Int>] = []
    var lineStart = 0
    var isOutsideTheDiff = false
    while lineStart < units.count {
      let lineEnd = units[lineStart...].firstIndex(of: ASCIIUnits.lineFeed) ?? units.count
      let line = units[lineStart..<lineEnd]
      if line.starts(with: emailOpening) || isSignatureSeparator(line, in: units)
        || isMIMEBoundary(line)
      {
        isOutsideTheDiff = true
      } else if line.starts(with: diffOpening) {
        isOutsideTheDiff = false
      }
      if isOutsideTheDiff { lines.append(lineStart..<lineEnd) }
      lineStart = lineEnd + 1
    }
    return lines
  }

  /// The whole shape, git's version between the dashes and a closing `--`, tells it from a
  /// removed line of dashes; Apple's git writes `2.54.0 (Apple Git-157)`.
  private static func isMIMEBoundary(_ line: ArraySlice<UInt16>) -> Bool {
    guard line.starts(with: mimeBoundaryOpening) else { return false }
    let closed = line.dropFirst(mimeBoundaryOpening.count).prefix { unit in
      !ASCIIUnits.lineBreaks.contains(unit)
    }
    guard closed.count > 2, closed.suffix(2).allSatisfy({ $0 == dash }) else {
      return false
    }
    return closed.first.map(ASCIIUnits.isDigit) == true
  }

  private static func opensWithGitsMboxLine(_ units: [UInt16]) -> Bool {
    let firstLine = units.prefix { $0 != ASCIIUnits.lineFeed }
    let dated =
      firstLine.last.map(ASCIIUnits.lineBreaks.contains) == true
      ? firstLine.dropLast() : firstLine
    return dated.reversed().starts(with: gitsMboxDate.reversed())
  }

  /// By units, as a `Character` search misses `\ndiff` after a `\r`.
  private static func holdsAGitDiffLine(_ units: [UInt16]) -> Bool {
    var lineStart = 0
    while lineStart < units.count {
      if units[lineStart...].starts(with: diffOpening) { return true }
      lineStart = (units[lineStart...].firstIndex(of: ASCIIUnits.lineFeed) ?? units.count) + 1
    }
    return false
  }

  /// git's `-- ` above its version, told from a removed `- ` line by text following it that no
  /// hunk or email starts with; an empty line may be a context line git wrote bare.
  private static func isSignatureSeparator(_ line: ArraySlice<UInt16>, in units: [UInt16]) -> Bool {
    guard line.starts(with: signatureSeparator),
      line.dropFirst(signatureSeparator.count).allSatisfy(ASCIIUnits.lineBreaks.contains)
    else { return false }
    let next = units[min(line.endIndex + 1, units.count)...]
    guard let first = next.first, !ASCIIUnits.lineBreaks.contains(first) else { return false }
    return !hunkLineMarks.contains(first) && !next.starts(with: diffOpening)
      && !next.starts(with: emailOpening)
  }
}
