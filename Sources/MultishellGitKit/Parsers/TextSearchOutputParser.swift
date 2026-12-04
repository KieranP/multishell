import Foundation

/// Parses `git grep --null -n --color=always` as it comes, a file handed back once
/// the next starts; the record's shape is in Docs/design/files/project-search.md.
struct TextSearchOutputParser {
  private static let escape: UInt8 = 0x1B
  /// `color.grep.match=reverse`, which the search sets.
  private static let matchStart = Data("\u{1B}[7m".utf8)
  private static let matchEnd = Data("\u{1B}[m".utf8)
  /// A file is handed back this many lines at a time too, so one huge file
  /// reaches the results' limit, which stops git, before git has read it all.
  static let hitsPerPiece = 1_000

  private let matchesWholeWord: Bool
  /// The bytes of a record not yet whole.
  private var pending = Data()
  private var current: TextSearchFileHits?

  init(matchesWholeWord: Bool = false) {
    self.matchesWholeWord = matchesWholeWord
  }

  /// The path ends at the first NUL, so a name holding a newline still parses;
  /// the text, which git never splits, at the newline after the second.
  private static func record(
    in data: Data,
    from start: Data.Index,
  ) -> (
    path: Range<Data.Index>, line: Range<Data.Index>, text: Range<Data.Index>, next: Data.Index
  )? {
    guard let pathEnd = data[start...].firstIndex(of: 0),
      let lineEnd = data[(pathEnd + 1)...].firstIndex(of: 0),
      let textEnd = data[(lineEnd + 1)...].firstIndex(of: UInt8(ascii: "\n"))
    else { return nil }
    return (start..<pathEnd, (pathEnd + 1)..<lineEnd, (lineEnd + 1)..<textEnd, textEnd + 1)
  }

  /// The text without git's colour, and each match in UTF-16 units of it. A
  /// CRLF file's carriage return is dropped, as a file tab drops it.
  static func lineText(_ bytes: Data) -> (String, [Range<Int>]) {
    var text = ""
    var length = 0
    var matches: [Range<Int>] = []
    var matchStartedAt: Int?
    var segmentStart = bytes.startIndex
    var index = bytes.startIndex
    func takeSegment(upTo end: Data.Index) {
      let piece = String(decoding: bytes[segmentStart..<end], as: UTF8.self)
      text += piece
      length += piece.utf16.count
    }
    while index < bytes.endIndex {
      guard bytes[index] == escape else {
        index += 1
        continue
      }
      let rest = bytes[index...]
      if matchStartedAt == nil, rest.starts(with: matchStart) {
        takeSegment(upTo: index)
        matchStartedAt = length
        index += matchStart.count
      } else if let started = matchStartedAt, rest.starts(with: matchEnd) {
        takeSegment(upTo: index)
        if length > started { matches.append(started..<length) }
        matchStartedAt = nil
        index += matchEnd.count
      } else {
        index += 1
        continue
      }
      segmentStart = index
    }
    takeSegment(upTo: bytes.endIndex)
    if let started = matchStartedAt, length > started { matches.append(started..<length) }
    guard text.hasSuffix("\r") else { return (text, matches) }
    text.removeLast()
    length -= 1
    return (text, matches.map { $0.clamped(to: 0..<length) }.filter { !$0.isEmpty })
  }

  /// A file tab drops a UTF-8 byte-order mark, which git keeps at line 1's start,
  /// so the columns match the tab's.
  private static func droppingByteOrderMark(
    _ text: String,
    _ matches: [Range<Int>],
  ) -> (String, [Range<Int>]) {
    guard text.unicodeScalars.first == "\u{FEFF}" else { return (text, matches) }
    let shifted = matches.map { max(0, $0.lowerBound - 1)..<($0.upperBound - 1) }
    return (String(text.unicodeScalars.dropFirst()), shifted.filter { !$0.isEmpty })
  }

  mutating func feed(_ chunk: Data) -> [TextSearchFileHits] {
    pending.append(chunk)
    // Every record ends at a newline, so a minified line is scanned once it
    // ends rather than once per chunk.
    guard chunk.contains(UInt8(ascii: "\n")) else { return [] }
    var finished: [TextSearchFileHits] = []
    var start = pending.startIndex
    while let record = Self.record(in: pending, from: start) {
      start = record.next
      let path = String(decoding: pending[record.path], as: UTF8.self)
      guard let line = Int(String(decoding: pending[record.line], as: UTF8.self)) else { continue }
      var (text, matches) = Self.lineText(pending[record.text])
      if line == 1 { (text, matches) = Self.droppingByteOrderMark(text, matches) }
      if matchesWholeWord, !matches.isEmpty {
        matches = matches.filter(text.isWholeWord(utf16Range:))
        if matches.isEmpty { continue }
      }
      let hit = TextSearchHit(line: line, text: text, matches: matches)
      if current?.path == path {
        current?.hits.append(hit)
      } else {
        if let current { finished.append(current) }
        current = TextSearchFileHits(path: path, hits: [hit])
      }
      if let piece = current, piece.hits.count == Self.hitsPerPiece {
        finished.append(piece)
        current = nil
      }
    }
    if start > pending.startIndex { pending = Data(pending[start...]) }
    return finished
  }

  /// The last file, a record cut off by a stop left out.
  mutating func finish() -> [TextSearchFileHits] {
    defer { current = nil }
    return current.map { [$0] } ?? []
  }
}
