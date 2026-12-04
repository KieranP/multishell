import MultishellCore

/// One line that matched, cut to at most `TextSearchHit.shownLimit` UTF-16
/// units around its first match so a minified file's line stays small.
public struct TextSearchHit: Hashable, Sendable {
  /// The panel shows less; the rest is dropped once the line is parsed.
  static let shownLimit = 1_000
  /// Kept before the first match where a line is cut, so it reads in context.
  static let leadBeforeMatch = 100

  /// From 1, as git counts.
  public let line: Int
  public let text: String
  /// Where `text` starts in the whole line, in UTF-16 units.
  public let textOffset: Int
  /// In UTF-16 units of `text`, in order; one running past the cut ends at it.
  public let matches: [Range<Int>]
  /// Every match on the whole line, those cut away included. A line git lists
  /// with none coloured, an expression matching empty text, counts as one.
  public let matchCount: Int
  public let isCutAtStart: Bool
  public let isCutAtEnd: Bool

  init(line: Int, text: String, matches: [Range<Int>]) {
    self.line = line
    matchCount = max(matches.count, 1)
    let length = text.utf16.count
    guard length > Self.shownLimit else {
      self.text = text
      self.matches = matches
      textOffset = 0
      isCutAtStart = false
      isCutAtEnd = false
      return
    }
    let wantedStart = max(0, (matches.first?.lowerBound ?? 0) - Self.leadBeforeMatch)
    let start = text.scalarBoundary(atOrAfterUTF16Offset: wantedStart)
    let limit = min(length, start + Self.shownLimit)
    // Back before a pair the limit splits, so the text never passes the limit.
    let end = text.scalarBoundary(atOrAfterUTF16Offset: limit) > limit ? limit - 1 : limit
    self.text = text.utf16Slice(start..<end)
    self.matches = matches.compactMap { match in
      let kept = match.clamped(to: start..<end)
      return kept.isEmpty ? nil : (kept.lowerBound - start)..<(kept.upperBound - start)
    }
    textOffset = start
    isCutAtStart = start > 0
    isCutAtEnd = end < length
  }
}
