/// A Svelte file as its grammar is given it, each `>` and bare `&` in text content a space.
/// The grammar's text refuses both, and past a few lines its recovery leaves the rest one error.
enum SvelteGrammarInput {
  private struct TemplatesNestTooDeep: Error {}

  private static let lessThan = UInt16(UInt8(ascii: "<"))
  private static let openBrace = UInt16(UInt8(ascii: "{"))
  private static let closeBrace = UInt16(UInt8(ascii: "}"))
  private static let dollar = UInt16(UInt8(ascii: "$"))
  private static let backtick = UInt16(UInt8(ascii: "`"))
  private static let quotes = Set("\"'".utf16)
  private static let commentOpening = Array("<!--".utf16)
  private static let commentClosing = Array("-->".utf16)
  private static let rawTextTags = [Array("script".utf16), Array("style".utf16)]
  /// Templates nested deeper are not read as templates at all: the grammar's scanner
  /// recurses per level, as this does, and 2,000 overflowed a worker thread's stack.
  private static let deepestTemplateNesting = 256

  /// The same length in UTF-16, so every node's range is the source's.
  static func text(from source: String) -> String {
    do {
      return try blanking(Array(source.utf16)) ?? source
    } catch {
      let backticksBlanked = source.utf16.map { $0 == backtick ? ASCIIUnits.space : $0 }
      let blanked = try? blanking(backticksBlanked)
      return blanked ?? String(decoding: backticksBlanked, as: UTF16.self)
    }
  }

  /// `nil` where nothing needed blanking.
  private static func blanking(_ source: [UInt16]) throws(TemplatesNestTooDeep) -> String? {
    var units = source
    var blanksAny = false
    var index = 0
    while index < units.count {
      switch units[index] {
      case lessThan:
        index = try markupEnd(from: index, in: units)

      case openBrace:
        index = try expressionEnd(from: index, in: units)

      case ASCIIUnits.greaterThan,
        ASCIIUnits.ampersand where !startsCharacterReference(at: index, in: units):
        units[index] = ASCIIUnits.space
        blanksAny = true
        index += 1

      default:
        index += 1
      }
    }
    return blanksAny ? String(decoding: units, as: UTF16.self) : nil
  }

  /// Past a comment, a doctype or an end tag, or a start tag and, for `script` or `style`
  /// in lowercase, its body; a `<` before no tag name is text, as the grammar reads it.
  private static func markupEnd(
    from start: Int,
    in units: [UInt16],
  ) throws(TemplatesNestTooDeep) -> Int {
    if units[start...].starts(with: commentOpening) {
      return units.index(past: commentClosing, from: start + commentOpening.count)
    }
    let next = start + 1
    guard next < units.count else { return next }
    if units[next] == ASCIIUnits.slash || units[next] == ASCIIUnits.bang {
      return units.index(past: [ASCIIUnits.greaterThan], from: next)
    }
    guard ASCIIUnits.isLetter(units[next]) else { return next }
    let tagEnd = try startTagEnd(from: next, in: units)
    let nameEnd =
      units[next..<tagEnd].firstIndex { unit in
        ASCIIUnits.whitespace.contains(unit) || unit == ASCIIUnits.slash
          || unit == ASCIIUnits.greaterThan
      } ?? tagEnd
    guard
      let rawTextTag = rawTextTags.first(where: { units[next..<nameEnd].elementsEqual($0) }),
      units[tagEnd - 1] == ASCIIUnits.greaterThan, units[tagEnd - 2] != ASCIIUnits.slash
    else { return tagEnd }
    return rawTextEnd(named: rawTextTag, from: tagEnd, in: units)
  }

  private static func startTagEnd(
    from start: Int,
    in units: [UInt16],
  ) throws(TemplatesNestTooDeep) -> Int {
    var index = start
    while index < units.count {
      let unit = units[index]
      if unit == ASCIIUnits.greaterThan { return index + 1 }
      if unit == openBrace {
        index = try expressionEnd(from: index, in: units)
      } else if quotes.contains(unit) {
        index = try quotedValueEnd(from: index, in: units)
      } else {
        index += 1
      }
    }
    return index
  }

  private static func quotedValueEnd(
    from start: Int,
    in units: [UInt16],
  ) throws(TemplatesNestTooDeep) -> Int {
    var index = start + 1
    while index < units.count {
      if units[index] == units[start] { return index + 1 }
      index = units[index] == openBrace ? try expressionEnd(from: index, in: units) : index + 1
    }
    return index
  }

  /// At the `<` of the closing tag, matched in any case as the grammar's scanner matches it.
  private static func rawTextEnd(
    named name: [UInt16],
    from start: Int,
    in units: [UInt16],
  ) -> Int {
    var index = start
    while let opening = units[index...].firstIndex(of: lessThan) {
      let nameStart = opening + 2
      if nameStart + name.count <= units.count, units[opening + 1] == ASCIIUnits.slash,
        matchesIgnoringCase(units[nameStart..<(nameStart + name.count)], name)
      {
        return opening
      }
      index = opening + 1
    }
    return units.count
  }

  /// Past the `}` closing the `{` at `start`, skipping JavaScript's strings and comments
  /// as the grammar's scanner does; its `\` escapes nothing, so `{/\}/}` ends at the first `}`.
  private static func expressionEnd(
    from start: Int,
    in units: [UInt16],
  ) throws(TemplatesNestTooDeep) -> Int {
    var depth = 0
    var index = start + 1
    while index < units.count {
      let unit = units[index]
      switch unit {
      case closeBrace:
        if depth == 0 { return index + 1 }
        depth -= 1
        index += 1

      case openBrace:
        depth += 1
        index += 1

      case backtick:
        index = try templateEnd(from: index, in: units, nesting: 1)

      case ASCIIUnits.slash where index + 1 < units.count && units[index + 1] == ASCIIUnits.star:
        index = units.index(past: ASCIIUnits.blockCommentClosing, from: index + 2)

      case ASCIIUnits.slash where index + 1 < units.count && units[index + 1] == ASCIIUnits.slash:
        index =
          (units[index...].firstIndex { ASCIIUnits.lineBreaks.contains($0) } ?? units.count) + 1

      default:
        index = quotes.contains(unit) ? stringEnd(from: index, in: units) : index + 1
      }
    }
    return units.count
  }

  private static func stringEnd(from start: Int, in units: [UInt16]) -> Int {
    var index = start + 1
    while index < units.count {
      if units[index] == units[start] { return index + 1 }
      index += units[index] == ASCIIUnits.backslash ? 2 : 1
    }
    return units.count
  }

  private static func templateEnd(
    from start: Int,
    in units: [UInt16],
    nesting: Int,
  ) throws(TemplatesNestTooDeep) -> Int {
    guard nesting <= deepestTemplateNesting else { throw TemplatesNestTooDeep() }
    var index = start + 1
    while index < units.count {
      switch units[index] {
      case backtick:
        return index + 1

      case ASCIIUnits.backslash:
        index += 2

      case dollar where index + 1 < units.count && units[index + 1] == openBrace:
        index = try substitutionEnd(from: index + 1, in: units, nesting: nesting)

      default:
        index += 1
      }
    }
    return units.count
  }

  /// Past the `}` closing a template's `${`, read as the grammar's scanner reads it:
  /// a `\` escapes the unit after it, and a comment hides no brace.
  private static func substitutionEnd(
    from start: Int,
    in units: [UInt16],
    nesting: Int,
  ) throws(TemplatesNestTooDeep) -> Int {
    var depth = 0
    var index = start + 1
    while index < units.count {
      let unit = units[index]
      switch unit {
      case closeBrace:
        if depth == 0 { return index + 1 }
        depth -= 1
        index += 1

      case openBrace:
        depth += 1
        index += 1

      case ASCIIUnits.backslash:
        index += 2

      case backtick:
        index = try templateEnd(from: index, in: units, nesting: nesting + 1)

      default:
        index = quotes.contains(unit) ? stringEnd(from: index, in: units) : index + 1
      }
    }
    return units.count
  }

  /// `&` and a letter, `&#` and a digit or `&#x` and a hex digit, as the grammar's entity begins.
  private static func startsCharacterReference(at index: Int, in units: [UInt16]) -> Bool {
    guard index + 1 < units.count else { return false }
    let next = units[index + 1]
    if ASCIIUnits.isLetter(next) { return true }
    guard next == ASCIIUnits.hash, index + 2 < units.count else { return false }
    let afterHash = units[index + 2]
    if ASCIIUnits.isDigit(afterHash) { return true }
    guard afterHash | ASCIIUnits.lowercaseBit == ASCIIUnits.lowercaseX, index + 3 < units.count
    else {
      return false
    }
    return ASCIIUnits.isHexDigit(units[index + 3])
  }

  private static func matchesIgnoringCase(
    _ name: ArraySlice<UInt16>,
    _ lowercased: [UInt16],
  )
    -> Bool
  {
    name.count == lowercased.count
      && zip(name, lowercased).allSatisfy { $0 | ASCIIUnits.lowercaseBit == $1 }
  }
}
