import MultishellCore
import MultishellGitKit

/// A matching line on the Search page, its start cut so the first match shows
/// in a narrow panel.
public struct TextSearchHitRow: Equatable, Sendable {
  /// How far into the line its first match may start before the row cuts the
  /// start away, in UTF-16 units.
  private static let matchReach = 16
  /// Kept before the first match where the start is cut.
  private static let leadBeforeMatch = 10

  public let id: TextSearchHitID
  let text: String
  /// In UTF-16 units of `text`.
  let matches: [Range<Int>]
  let isCutAtStart: Bool
  private let isCutAtEnd: Bool
  public let isSelected: Bool

  /// The text in stretches, an ellipsis where it is cut. Worked out as a row is
  /// drawn, not built, as every state write builds all the rows.
  public var runs: [TextSearchHitRun] {
    var runs: [TextSearchHitRun] = []
    func append(_ text: String, isMatch: Bool) {
      if !text.isEmpty { runs.append(TextSearchHitRun(text: text, isMatch: isMatch)) }
    }
    if isCutAtStart { append("…", isMatch: false) }
    var offset = 0
    for match in matches where match.lowerBound >= offset {
      append(text.utf16Slice(offset..<match.lowerBound), isMatch: false)
      append(text.utf16Slice(match), isMatch: true)
      offset = match.upperBound
    }
    append(text.utf16Slice(offset..<text.utf16.count), isMatch: false)
    if isCutAtEnd { append("…", isMatch: false) }
    return runs
  }

  init(_ hit: TextSearchHit, in path: String, isSelected: Bool) {
    id = TextSearchHitID(path: path, line: hit.line)
    self.isSelected = isSelected
    isCutAtEnd = hit.isCutAtEnd
    let units = hit.text.utf16
    let indent = units.prefix { $0 == 0x20 || $0 == 0x09 }.count
    let firstMatch = hit.matches.first?.lowerBound ?? indent
    var start = min(indent, firstMatch)
    if firstMatch - start > Self.matchReach { start = firstMatch - Self.leadBeforeMatch }
    start = hit.text.scalarBoundary(atOrAfterUTF16Offset: start)
    text = hit.text.utf16Slice(start..<units.count)
    matches = hit.matches.map { ($0.lowerBound - start)..<($0.upperBound - start) }
    isCutAtStart = hit.isCutAtStart || start > indent
  }
}
